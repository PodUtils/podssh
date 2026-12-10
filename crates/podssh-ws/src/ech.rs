//! Encrypted Client Hello (T-642): `pod_tls::ech`, in the process's context
//! ([`crate::tls::context`]), over podssh's dial and its resolvers of DNS
//! over HTTPS. The name of a host that publishes a list in its HTTPS record
//! goes sealed inside the ClientHello, and the hello in the clear names the
//! list's public name (`cloudflare-ech.com` in Cloudflare's).
//!
//! **`auto` by default for the command line** (T-1173, GitHub #400): the
//! record is read before the session's connection, through the same proxy
//! ([`crate::resolve::doh_https`], pod-dns's reader), once for each name and
//! TTL. `auto` is pod-tls's `On` with podssh's bounds ([`Choice::Auto`]): a
//! read within [`AUTO_READ`], none for a reserved or a pinned name, and a
//! plain hello wherever no list was read. A library's caller gets off until
//! it sets a choice. The dial is podssh's ([`crate::dial::dialer`]).

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::{OnceLock, PoisonError, RwLock};
use std::time::Duration;

use pod_core::{BoxFuture, Target};
use tokio::time::Instant;

use crate::client::{ConnectError, RelayStream};
use crate::dial::ProxyChoice;
use crate::tls::{self, Trust};

use pod_tls::ech::cache::{kept_for, NO_TTL};
use pod_tls::ech::Store;
pub use pod_tls::ech::{Cache, Clock, Ech, Lookup, Mode, Outcome, Published, Why, READ_WITHIN, SEALED_WAIT};

#[path = "ech_store.rs"]
mod store;
/// The file of the cache of lists, in podssh's cache directory (T-1266).
pub use store::FILE as LISTS_FILE;

/// The directories of the file of lists, given once a run ([`keep_in`]).
static KEPT_IN: OnceLock<Vec<PathBuf>> = OnceLock::new();
/// The process's lists. pod-tls's own context has no way to take a store, so
/// the road of [`open`] holds its cache here, over the file when `keep_in`
/// came first (T-1266); the context's cache reaches the file through
/// [`KeptRecords`] (T-1273).
static LISTS: OnceLock<Cache> = OnceLock::new();

/// Keep the lists across runs in a private file of the first of `dirs` that
/// takes it, once a run, before any dial; `false` when a cache of lists is
/// made already or `dirs` is empty (`PODSSH_CACHE_DIR=none`), and the lists
/// stay in memory.
pub fn keep_in(dirs: Vec<PathBuf>) -> bool {
    !dirs.is_empty() && LISTS.get().is_none() && KEPT_IN.set(dirs).is_ok()
}

fn lists() -> &'static Cache {
    LISTS.get_or_init(|| match KEPT_IN.get() {
        Some(dirs) => Cache::new().with_store(Box::new(store::FileStore::new(dirs.clone()))),
        None => Cache::new(),
    })
}

/// The variable that asks for ECH.
pub const ECH_ENV: &str = "PODSSH_ECH";

/// Where the process's choice of ECH came from (T-1284): a line of a strict
/// refusal says how the user asked for strict, never a way they did not use.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Source {
    /// [`ECH_ENV`], or a library's caller that set the choice itself.
    #[default]
    Variable,
    /// The settings file's `ECH`, at `FILE:LINE` where the file is known.
    File(Option<String>),
}

impl Source {
    /// How the user asked for strict, in the words of a refusal.
    pub fn strict_words(&self) -> String {
        match self {
            Source::Variable => format!("{ECH_ENV}=strict"),
            Source::File(Some(at)) => format!("ECH strict ({at})"),
            Source::File(None) => "ECH strict (the settings file)".into(),
        }
    }
}

/// Where the choice that [`CHOICE`] holds came from.
static SOURCE: RwLock<Source> = RwLock::new(Source::Variable);

/// How the user asked for strict ECH in this process, in the words of a
/// refusal: `PODSSH_ECH=strict`, or `ECH strict (FILE:LINE)` where the
/// settings file chose it. Each line of a strict refusal takes it from here.
pub fn strict_words() -> String {
    SOURCE.read().unwrap_or_else(PoisonError::into_inner).strict_words()
}

/// The bound of the read of a name's record under [`Choice::Auto`]: a
/// resolver that does not answer costs a run this, not pod-tls's 4 s.
pub const AUTO_READ: Duration = Duration::from_millis(1500);

/// What the user chose, in podssh's words. `Auto` and `Yes` are pod-tls's
/// [`Mode::On`]; `Auto` adds podssh's bounds, as it is the default and no
/// one asked for it: a short read, no read for a reserved or a pinned name,
/// and VLESS's early data keeps its road.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    /// The default of the command line: sealed where a list was read.
    Auto,
    /// Asked: sealed where a list was read, with pod-tls's own bounds.
    Yes,
    /// Each hello names its host, and no record is read.
    No,
    /// As `Yes`, but no plain hello goes to a name that was to be sealed.
    Strict,
}

impl Choice {
    /// The choice of a word of [`ECH_ENV`] or of the settings file's `ECH`:
    /// `None` for none or an empty one; another word is refused, with the
    /// words that it takes.
    pub fn parse(value: Option<&str>) -> Result<Option<Choice>, String> {
        let word = value.map(|v| v.trim().to_ascii_lowercase());
        if word.as_deref() == Some("auto") {
            return Ok(Some(Choice::Auto));
        }
        match Mode::parse(word.as_deref()) {
            Ok(mode) => Ok(mode.map(Choice::of)),
            Err(_) => Err("give auto, yes, no or strict".into()),
        }
    }

    /// The choice that `mode` is, where nothing says `auto`.
    pub fn of(mode: Mode) -> Choice {
        match mode {
            Mode::Off => Choice::No,
            Mode::On => Choice::Yes,
            Mode::Strict => Choice::Strict,
        }
    }

    /// pod-tls's mode of the choice.
    pub fn mode(self) -> Mode {
        match self {
            Choice::Auto | Choice::Yes => Mode::On,
            Choice::No => Mode::Off,
            Choice::Strict => Mode::Strict,
        }
    }

    /// The word, as [`ECH_ENV`] takes it.
    pub fn word(self) -> &'static str {
        match self {
            Choice::Auto => "auto",
            Choice::Yes => "yes",
            Choice::No => "no",
            Choice::Strict => "strict",
        }
    }
}

/// The choice that a command set ([`set_choice`]).
static CHOICE: RwLock<Option<Choice>> = RwLock::new(None);

/// [`Choice::parse`] of this process's variable, its name in a refusal.
pub fn choice_from_env() -> Result<Option<Choice>, String> {
    Choice::parse(std::env::var(ECH_ENV).ok().as_deref()).map_err(|why| format!("{ECH_ENV}: {why}"))
}

/// [`choice_from_env`] as pod-tls's mode.
pub fn mode_from_env() -> Result<Option<Mode>, String> {
    choice_from_env().map(|choice| choice.map(Choice::mode))
}

/// Set the process's choice: a command does, from [`ECH_ENV`], then its
/// settings file, else [`Choice::Auto`].
pub fn set_choice(choice: Choice) {
    set_choice_from(choice, Source::Variable);
}

/// [`set_choice`], with where the choice came from, which a refusal says.
pub fn set_choice_from(choice: Choice, source: Source) {
    *SOURCE.write().unwrap_or_else(PoisonError::into_inner) = source;
    *CHOICE.write().unwrap_or_else(PoisonError::into_inner) = Some(choice);
    tls::context().ech().set_mode(choice.mode());
}

/// Set the process's mode, as a library's caller does: `On` is `yes`.
pub fn set_mode(mode: Mode) {
    set_choice(Choice::of(mode));
}

/// The process's mode: the one set, else the variable's, else off.
pub fn mode() -> Mode {
    tls::context().ech().mode()
}

/// The process's choice: the one set, while the context's mode is still
/// its own; else the choice that the context's mode is.
pub fn choice() -> Choice {
    choice_for(mode())
}

/// The choice that the context's `mode` is: the one set when it agrees.
pub fn choice_for(mode: Mode) -> Choice {
    match *CHOICE.read().unwrap_or_else(PoisonError::into_inner) {
        Some(choice) if choice.mode() == mode => choice,
        _ => Choice::of(mode),
    }
}

/// Why `auto` reads no record for `name`: a name of a reserved suffix
/// (RFC 2606, RFC 6761, RFC 8375 and the like), which no public zone holds,
/// or one whose address `--relay-addr` gave, as its DNS is not used.
pub fn not_read(name: &str) -> Option<&'static str> {
    if reserved(name) {
        return Some("no read under ECH auto: the name is of a reserved suffix");
    }
    if !crate::resolve::pinned(name).is_empty() {
        return Some("no read under ECH auto: --relay-addr or PODSSH_RELAY_ADDR gives its address");
    }
    None
}

/// The suffixes that no public zone holds a record of.
const RESERVED: [&str; 10] =
    ["test", "example", "invalid", "localhost", "local", "internal", "lan", "home.arpa", "onion", "alt"];
/// The names of RFC 2606 under public suffixes.
const EXAMPLES: [&str; 3] = ["example.com", "example.net", "example.org"];

/// Whether `name` is of a suffix in [`RESERVED`] or [`EXAMPLES`].
pub fn reserved(name: &str) -> bool {
    let name = name.trim_end_matches('.').to_ascii_lowercase();
    let under = |suffix: &str| name == suffix || name.ends_with(&format!(".{suffix}"));
    RESERVED.iter().chain(EXAMPLES.iter()).any(|suffix| under(suffix))
}

/// Whether a connection to `server_name` under `trust` is to be sealed in
/// this process.
pub fn wanted(server_name: &str, trust: &Trust) -> bool {
    tls::context().ech().wanted(server_name, trust)
}

/// Whether a road that has a hello of its own (VLESS's early data) gives
/// way to ECH: where the user asked for ECH, not under the default `auto`,
/// which leaves that road as it was before ECH.
pub fn asked_for(server_name: &str, trust: &Trust) -> bool {
    choice() != Choice::Auto && wanted(server_name, trust)
}

/// Whether strict holds back a hello to `server_name` under `trust` that
/// cannot be sealed: a name that was to be sealed, under strict alone. An
/// address, a name of one label and a caller's own roots are not held, as
/// strict holds a TCP road for those no more.
pub fn held(server_name: &str, trust: &Trust) -> bool {
    held_by(tls::context().ech(), server_name, trust)
}

/// [`held`] under the state `ech`, which a test makes for each mode.
pub fn held_by(ech: &Ech, server_name: &str, trust: &Trust) -> bool {
    ech.mode() == Mode::Strict && ech.wanted(server_name, trust)
}

/// Why a TLS over a stream that the caller opened (`podssh_ws::tls_over`:
/// an `ssh+tls://` hop, frp's server, Pinggy's leg, doctor's probes) sends
/// nothing in this process (T-1285): pod-tls seals a hello only where it
/// dials. `None` where its plain hello may go.
pub fn over_held(server_name: &str, trust: &Trust) -> Option<String> {
    held(server_name, trust).then(|| {
        format!(
            "{} sends no plain hello to {server_name}, and a TLS over a stream that is open already cannot be sealed",
            strict_words()
        )
    })
}

/// Why a road over QUIC to `server_name` under `trust` sends nothing in
/// this process (T-1262): QUIC's TLS is pod-quic's, which seals no hello,
/// so under strict a name that was to be sealed gets none. `None` where its
/// plain hello may go, as a TCP road's would: an address, a name of one
/// label, a TLS of a caller's own roots, or another choice.
pub fn quic_held(server_name: &str, trust: &Trust) -> Option<String> {
    quic_held_by(tls::context().ech(), server_name, trust)
}

/// [`quic_held`] under the state `ech`, which a test makes for each mode.
pub fn quic_held_by(ech: &Ech, server_name: &str, trust: &Trust) -> Option<String> {
    held_by(ech, server_name, trust).then(|| {
        format!(
            "QUIC's hello cannot be sealed and would name {server_name} in the clear, and {} sends no \
             plain hello",
            strict_words()
        )
    })
}

/// Why a TLS over a stream that is open already (`chat --irc`'s, inside a
/// relay session) sends nothing in this process (T-1282): pod-tls seals a
/// hello only where it dials, so under strict a name that was to be sealed
/// gets none. `None` elsewhere, where the plain hello goes as it always
/// did, as pod-tls has no sealed open over a stream.
pub fn stream_held(server_name: &str, trust: &Trust) -> Option<String> {
    stream_held_by(tls::context().ech(), server_name, trust)
}

/// [`stream_held`] under the state `ech`, which a test makes for each mode.
pub fn stream_held_by(ech: &Ech, server_name: &str, trust: &Trust) -> Option<String> {
    held_by(ech, server_name, trust).then(|| {
        format!(
            "a TLS inside a relay stream cannot be sealed and its hello would name {server_name} in the clear, and \
             {} sends no plain hello",
            strict_words()
        )
    })
}

/// What ECH did for `name`'s last connection in this process.
pub fn outcome(name: &str) -> Option<Outcome> {
    tls::context().ech().outcome(name)
}

/// TCP to `host:port` through `proxy`, then TLS for `server_name` with the
/// roots of `trust`, offering `alpn`: sealed where the process asks for it
/// and the name publishes a list, else a plain hello as always; and the
/// address that the TCP reached.
pub async fn open(
    host: &str,
    port: u16,
    server_name: &str,
    trust: &Trust,
    proxy: &ProxyChoice,
    limit: Duration,
    alpn: &[&[u8]],
) -> Result<(RelayStream, Option<SocketAddr>), ConnectError> {
    let target = Target::new(host, port);
    // The dial's error goes as the cause, so that the road gives it back as
    // it was ([`tls::connect_error`]).
    let dial = crate::dial::dialer(proxy, false);
    let records = Records(proxy.clone());
    let route =
        pod_tls::ech::Route { target: &target, server_name, trust, dial: &dial, records: &records, limit, alpn };
    pod_tls::ech::open_with(tls::context(), lists(), mode(), &route)
        .await
        .map_err(|e| tls::connect_error_for(e, limit, trust))
}

/// The read of a name's HTTPS record through podssh's way out: the
/// resolvers of DNS over HTTPS, through the proxy of the road. [`open`]'s
/// cache keeps what it reads in the file itself; the other roads take
/// [`KeptRecords`].
#[derive(Debug, Clone)]
pub struct Records(pub ProxyChoice);

impl pod_tls::ech::Records for Records {
    fn ech_list<'a>(&'a self, name: &'a str, deadline: Instant) -> BoxFuture<'a, Result<Option<Published>, String>> {
        let auto = choice() == Choice::Auto;
        Box::pin(read_within(auto, name, deadline, move |deadline| crate::resolve::doh_https(name, &self.0, deadline)))
    }
}

/// [`Records`] behind the file of lists (T-1273), for the roads that read
/// the TLS context's own cache: pod-ws's (each relay road of pod-relay, the
/// mint) and pod-proxy's GET. pod-tls's context takes no store at
/// `v0.93.0`, so the file is read here before the resolvers, and what they
/// said is written to it after.
#[derive(Debug, Clone)]
pub struct KeptRecords(pub ProxyChoice);

impl pod_tls::ech::Records for KeptRecords {
    fn ech_list<'a>(&'a self, name: &'a str, deadline: Instant) -> BoxFuture<'a, Result<Option<Published>, String>> {
        let auto = choice() == Choice::Auto;
        Box::pin(async move {
            let kept = KEPT_IN.get().map(|dirs| store::FileStore::new(dirs.clone()));
            let store = kept.as_ref().map(|s| s as &dyn Store);
            let read = |deadline| through(store, name, move || crate::resolve::doh_https(name, &self.0, deadline));
            read_within(auto, name, deadline, read).await
        })
    }
}

/// What `store` keeps for `name`, else `read`'s answer, which `store` then
/// keeps as pod-tls's cache keeps it: a list for its TTL ([`kept_for`]), a
/// name with no list for [`NO_TTL`] at least; a failed read not at all. No
/// store: `read` alone.
async fn through<F, Fut>(store: Option<&dyn Store>, name: &str, read: F) -> Result<Option<Published>, String>
where
    F: FnOnce() -> Fut,
    Fut: std::future::Future<Output = Result<Option<Published>, String>>,
{
    let Some(store) = store else { return read().await };
    // The key of the cache: lower case, with no final dot.
    let key = name.trim_end_matches('.').to_ascii_lowercase();
    match store.load(&key) {
        Some((Lookup::List(list), left)) => {
            let ttl = u32::try_from(left.as_secs()).unwrap_or(u32::MAX);
            return Ok(Some(Published { list, ttl: Some(ttl) }));
        }
        Some((Lookup::None(Why::NotPublished), _)) => return Ok(None),
        _ => {}
    }
    let answer = read().await;
    match &answer {
        Ok(Some(published)) => store.save(&key, &Lookup::List(published.list.clone()), kept_for(published.ttl)),
        Ok(None) => store.save(&key, &Lookup::None(Why::NotPublished), NO_TTL),
        Err(_) => {}
    }
    answer
}

/// The read of `name`'s list by `read`, before `deadline`; under `auto`,
/// none for a name of [`not_read`], and before [`AUTO_READ`] from now.
/// The reader takes the deadline too; the bound here holds where it would
/// not, so that no read delays a connection past it.
async fn read_within<F, Fut>(auto: bool, name: &str, deadline: Instant, read: F) -> Result<Option<Published>, String>
where
    F: FnOnce(Instant) -> Fut,
    Fut: std::future::Future<Output = Result<Option<Published>, String>>,
{
    let deadline = match auto {
        true => {
            if let Some(why) = not_read(name) {
                return Err(why.to_string());
            }
            deadline.min(Instant::now() + AUTO_READ)
        }
        false => deadline,
    };
    match tokio::time::timeout_at(deadline, read(deadline)).await {
        Ok(read) => read,
        Err(_) => Err("no resolver answered in time".to_string()),
    }
}

#[cfg(test)]
#[path = "ech_tests.rs"]
mod tests;
