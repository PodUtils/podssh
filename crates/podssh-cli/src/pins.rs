//! `--relay-addr HOST=IP` and `PODSSH_RELAY_ADDR`: addresses to use instead of
//! DNS, for hosts that have none. The flag's pins come first, then the
//! environment's, then the settings file's (T-048); TLS still checks the
//! host's name, so a wrong address fails the handshake rather than
//! connecting somewhere else. Each command that reaches the relay starts
//! here, so a settings file that cannot be read is refused here (78).

use std::path::PathBuf;
use std::sync::OnceLock;

use podssh_ws::ech::{Choice, Source};

use crate::relay_settings::Refusal;

/// Environment variable with pins, `HOST=IP[,HOST=IP...]`.
pub const PINS_ENV: &str = "PODSSH_RELAY_ADDR";

/// Parse the flag and the environment and install the pins for this process.
/// A bad flag is a usage error, a bad variable a configuration error.
pub fn apply(flag: Option<&str>) -> Result<(), Refusal> {
    let mut faults = Vec::new();
    install(flag, &mut faults)?;
    faults.into_iter().next().map_or(Ok(()), Err)
}

/// [`apply`] for `podssh status`, which reports and does not refuse: a bad
/// word of a road's variable (`PODSSH_ECH`, `PODSSH_HTTP_ROAD`,
/// `PODSSH_RELAY_LAYER`) comes back as a line, with the default in its
/// place, and the status goes on (T-1281). A fault of the flag or of the
/// settings file is still a refusal.
pub fn apply_for_status(flag: Option<&str>) -> Result<Vec<String>, Refusal> {
    let mut faults = Vec::new();
    install(flag, &mut faults)?;
    Ok(faults.into_iter().map(|refusal| refusal.message).collect())
}

/// What `apply` does; the faults of the words of the roads' variables are
/// collected, each with its default in force, so that the caller picks.
fn install(flag: Option<&str>, faults: &mut Vec<Refusal>) -> Result<(), Refusal> {
    let file = crate::settings::here();
    file.check()?;
    let mut pins = match flag {
        Some(text) => podssh_ws::resolve::parse_pins(text).map_err(|e| Refusal::usage(format!("--relay-addr: {e}")))?,
        None => Vec::new(),
    };
    if let Some(text) = std::env::var(PINS_ENV).ok().filter(|v| !v.trim().is_empty()) {
        pins.extend(podssh_ws::resolve::parse_pins(&text).map_err(|e| Refusal::config(format!("{PINS_ENV}: {e}")))?);
    }
    for value in &file.relay_addr {
        let more = podssh_ws::resolve::parse_pins(&value.text);
        pins.extend(more.map_err(|e| Refusal::config(format!("{}: RelayAddr {}: {e}", value.at, value.text)))?);
    }
    podssh_ws::resolve::set_pins(pins);
    // Encrypted Client Hello: the variable's or the file's word, else auto
    // (T-642, T-1173).
    let (choice, source) = ech_choice(file).unwrap_or_else(|refusal| {
        faults.push(refusal);
        (Choice::Auto, Source::Variable)
    });
    podssh_ws::ech::set_choice_from(choice, source);
    // The lists that it read, kept across runs in the cache (T-1266).
    podssh_ws::ech::keep_in(podssh_relay::cache::candidate_dirs());
    // The words of the roads' variables, read here and not where a road is
    // taken, so that a bad one is 78 before anything dials (T-1260).
    faults.extend(road_words());
    // The addresses that carried a session, which the dialer asks after the
    // system resolver fails (T-344), and the TLS groups that servers took.
    podssh_relay::addresses::install();
    podssh_relay::tls_groups::install();
    // The key that each host took last, for a login with no query (T-664).
    podssh_ssh::accepted::keep_in(Box::new(AcceptedInCache));
    // The first names of each host's last KEXINIT, for a guess (T-752).
    podssh_ssh::kex_first::keep_in(Box::new(KexFirstInCache));
    // The offsets of kept shells that this client has, for --attach (T-895).
    podssh_ssh::keep_record::keep_in(Box::new(OffsetsInCache));
    Ok(())
}

/// The choice of Encrypted Client Hello: `PODSSH_ECH`, else the settings
/// file's `ECH`, else `auto` (T-1173): sealed where the host publishes a
/// list, a plain hello where it has none. A word of either that is none of
/// its own is a configuration error, before anything connects.
/// The source goes beside it, so that a strict refusal names the way the
/// user asked (T-1284).
fn ech_choice(file: &crate::settings::Defaults) -> Result<(Choice, Source), Refusal> {
    if let Some(choice) = podssh_ws::ech::choice_from_env().map_err(Refusal::config)? {
        return Ok((choice, Source::Variable));
    }
    let Some(value) = &file.ech else { return Ok((Choice::Auto, Source::Variable)) };
    Choice::parse(Some(value.text.as_str()))
        .map(|choice| (choice.unwrap_or(Choice::Auto), Source::File(Some(value.at.clone()))))
        .map_err(|why| Refusal::config(format!("{}: ECH {:?}: {why}", value.at, value.text)))
}

/// The variables of the roads whose words are checked before any connection:
/// each one the manual gives a configuration error (78) for another word,
/// and that a road would otherwise read late, after the relay hosts failed.
fn road_words() -> Vec<Refusal> {
    let road = crate::http_road::asked(std::env::var(crate::http_road::ENV).ok().as_deref()).map_err(Refusal::config);
    [road.err(), crate::relay_layer::asked_here().err()].into_iter().flatten().collect()
}

/// Where this process keeps the two records of a login, in the place of the
/// cache: the installation of its muxes.
static LOGINS: OnceLock<PathBuf> = OnceLock::new();

/// Keep the records of each login in `dir`: which key the host took, and the
/// first names of its key exchange.
pub(crate) fn keep_logins_in(dir: PathBuf) {
    let _ = LOGINS.set(dir);
}

/// The directory of the records, unless `PODSSH_CACHE_DIR=none` keeps none.
fn logins() -> Option<&'static PathBuf> {
    LOGINS.get().filter(|_| !podssh_relay::cache::candidate_dirs().is_empty())
}

fn load_login(name: &str) -> Option<String> {
    match logins() {
        Some(dir) => podssh_relay::cache::load_file_from(std::slice::from_ref(dir), name),
        None => podssh_relay::cache::load_file(name),
    }
}

/// A record that cannot be kept costs the next login its round trips.
fn store_login(name: &str, text: &[u8]) {
    let _ = match logins() {
        Some(dir) => podssh_relay::cache::store_file_in_first(std::slice::from_ref(dir), name, text),
        None => podssh_relay::cache::store_file(name, text),
    };
}

/// The record of the keys that hosts took, a private file of the cache as
/// each of podssh's is: mode 0600, and one that others can read is not read.
struct AcceptedInCache;

impl podssh_ssh::accepted::KeptFile for AcceptedInCache {
    fn load(&self) -> Option<String> {
        load_login(podssh_ssh::accepted::FILE)
    }

    fn store(&self, text: &[u8]) {
        store_login(podssh_ssh::accepted::FILE, text);
    }
}

/// The first names of each host's last KEXINIT, a private file of the cache.
struct KexFirstInCache;

impl podssh_ssh::accepted::KeptFile for KexFirstInCache {
    fn load(&self) -> Option<String> {
        load_login(podssh_ssh::kex_first::FILE)
    }

    fn store(&self, text: &[u8]) {
        store_login(podssh_ssh::kex_first::FILE, text);
    }
}

/// The offsets of kept shells that this client has, a private file of the
/// cache (T-895).
struct OffsetsInCache;

impl podssh_ssh::accepted::KeptFile for OffsetsInCache {
    fn load(&self) -> Option<String> {
        podssh_relay::cache::load_file(podssh_ssh::keep_record::FILE)
    }

    fn store(&self, text: &[u8]) {
        // A record that cannot be kept costs the next attach its replay of
        // the output that this client missed.
        let _ = podssh_relay::cache::store_file(podssh_ssh::keep_record::FILE, text);
    }
}
