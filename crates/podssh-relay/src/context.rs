//! podssh's context of the relay client (`pod-relay` of PodUtils/podcrates,
//! T-684): each call that reaches a relay takes a `pod_relay::Context`, and
//! podssh makes it here from its own parts. The way out is podssh-ws's for a
//! [`ProxyChoice`]; the places of the cache are podssh's (`PODSSH_CACHE_DIR`);
//! the settings are the `PODSSH_*` variables, read at each call as podssh read
//! them, with what the settings file and the net gave the process; the
//! resolver is the process's. The state that the sessions of the process share
//! (the gates of each origin, the limits in use, the races of the rank, the
//! pool of HTTP/2, what the QUIC road learned) is one for the process: each
//! context is a clone of one base.

use std::sync::{Arc, OnceLock, PoisonError, RwLock};

use pod_identity::KeyName;
use pod_relay::cache::Cache;
use pod_relay::context::ProxyOf;
use pod_relay::gate::Gates;
use pod_relay::pool::members::Member;
pub use pod_relay::{Context, Names, Settings};
use podssh_ws::ProxyChoice;

/// What the settings file and the net gave the process: no variable holds it.
struct Given {
    /// The text of the lease file that the user named (a credential: never
    /// shown, and the context's `Debug` hides it too).
    lease: Option<String>,
    keys: Vec<(KeyName, String)>,
    members: Vec<Member>,
    rank: bool,
    rank_auto: bool,
}

static GIVEN: RwLock<Given> =
    RwLock::new(Given { lease: None, keys: Vec::new(), members: Vec::new(), rank: true, rank_auto: false });

/// The base of each context: it holds the shared state of the process.
static BASE: OnceLock<Context> = OnceLock::new();

fn base() -> &'static Context {
    BASE.get_or_init(|| Context::new(podssh_ws::client::way(&ProxyChoice::FromEnvironment), cache()))
}

/// Tell podssh-ws the idle limit of the relay that this run's sessions use,
/// as its `/relays.json` gave it, for the words of an idle cut (T-814).
pub fn tell_idle() {
    podssh_ws::session::relay_idle_ms(base().in_use().idle_timeout_ms);
}

/// The context of the process, through the proxy that the environment names.
pub fn process() -> Context {
    of(&ProxyChoice::FromEnvironment)
}

/// The context of the process, through `proxy`: the settings and the cache
/// as the environment gives them now, and the resolver that the dialer takes
/// now (`--relay-addr` makes it again).
pub fn of(proxy: &ProxyChoice) -> Context {
    let mut ctx = base()
        .clone()
        .with_way(podssh_ws::client::way(proxy))
        .with_proxy_of(proxy_of(proxy))
        .with_resolver(podssh_ws::resolve::resolver())
        .with_settings(settings());
    ctx.cache = cache();
    ctx
}

/// The gates of each relay origin, which the sessions of the process share.
pub fn gates() -> &'static Gates {
    base().gates()
}

/// The proxy that the dialer of `proxy` takes for a host.
fn proxy_of(proxy: &ProxyChoice) -> ProxyOf {
    match proxy.clone() {
        ProxyChoice::FromEnvironment => Arc::new(|host| podssh_ws::dial::proxy_from_env(host).ok().flatten()),
        ProxyChoice::Direct => Arc::new(|_| None),
        ProxyChoice::Via(via) => Arc::new(move |_| Some(via.clone())),
    }
}

/// podssh's places of the cache, as `PODSSH_CACHE_DIR` says now.
pub fn cache() -> Cache {
    let var = |name: &str| std::env::var_os(name);
    Cache::new(crate::cache::pod_places(), pod_core::files::chosen_from(&crate::cache::POD_APP, &var))
}

/// The settings of the relay client: each variable as the environment holds
/// it now, and what the settings file and the net gave the process.
pub fn settings() -> Settings {
    let var = |name: &str| std::env::var(name).ok();
    let given = GIVEN.read().unwrap_or_else(PoisonError::into_inner);
    Settings {
        token: var(crate::token::TOKEN_ENV),
        lease: given.lease.clone(),
        offline: crate::open::offline(),
        keys: var(crate::pool::signed::KEYS_ENV),
        keys_by_settings: given.keys.clone(),
        members: given.members.clone(),
        rank: var(crate::rank_list::ENV),
        rank_by_file: given.rank,
        rank_auto_by_file: given.rank_auto,
        rank_pace: var(crate::rank_auto::PACE_ENV),
        h2: var(crate::h2_road::H2_ENV),
        // The shape that `--h2-shape` or its variable chose for podssh's own
        // HTTP/2 road, for pod-relay's too: one shape for each connection.
        h2_shape: podssh_ws::h2_road::shape_from_env().ok(),
        // Strict ECH races no QUIC, whose hello cannot be sealed (T-1259).
        quic: crate::quic_road::setting(var(crate::quic_road::QUIC_ENV), podssh_ws::ech::choice()),
        // Strict ECH takes no cleartext road (T-1275).
        cleartext: crate::cleartext::setting(var(crate::cleartext::CLEARTEXT_ENV), podssh_ws::ech::choice()),
        session_budget: budget_of(var(crate::relay::SESSION_BUDGET_ENV).as_deref()),
        // A session opens no connection for a document that nobody asked for
        // (rule 2 of `AGENTS.md`), but the one of the pool after a mint.
        reads: pod_relay::settings::Reads::AfterMint,
        names: Names::podssh(),
        ..Settings::default()
    }
}

/// The user's session budget as pod-relay reads it, from the text of
/// `PODSSH_SESSION_BUDGET`: a size of 1 MiB or more, else none, so that a
/// bad value leaves the relay's own budget (the variable's rule since T-137).
fn budget_of(text: Option<&str>) -> Option<u64> {
    text.and_then(Settings::session_budget_from)
}

/// The lease that `--lease-file` or `PODSSH_LEASE_FILE` gave, its text as
/// the file held it, or none: the relay client then sends it in the place of
/// each token, to its own relay host alone.
pub fn give_lease(text: Option<String>) {
    GIVEN.write().unwrap_or_else(PoisonError::into_inner).lease = text;
}

/// Whether a lease was given to the process.
pub fn lease_given() -> bool {
    GIVEN.read().unwrap_or_else(PoisonError::into_inner).lease.is_some()
}

/// The keys of the settings file and of the net's relay members.
pub(crate) fn give_keys(keys: Vec<(KeyName, String)>) {
    GIVEN.write().unwrap_or_else(PoisonError::into_inner).keys = keys;
}

/// The relay members of the net that this host holds.
pub(crate) fn give_members(members: Vec<Member>) {
    GIVEN.write().unwrap_or_else(PoisonError::into_inner).members = members;
}

/// The settings file's `RelayRank no` (`false`).
pub(crate) fn give_rank(on: bool) {
    GIVEN.write().unwrap_or_else(PoisonError::into_inner).rank = on;
}

/// The settings file's `RelayRank auto`.
pub(crate) fn give_rank_auto(auto: bool) {
    GIVEN.write().unwrap_or_else(PoisonError::into_inner).rank_auto = auto;
}

/// The members that the net gave the process.
pub(crate) fn members() -> Vec<Member> {
    GIVEN.read().unwrap_or_else(PoisonError::into_inner).members.clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each context of the process shares one state, and speaks with
    /// podssh's names and user agent, whatever its proxy.
    #[test]
    fn each_context_of_the_process_shares_its_state_and_names_podssh() {
        let (here, direct) = (process(), of(&ProxyChoice::Direct));
        assert!(std::ptr::eq(here.gates(), direct.gates()), "one gate of each origin for the process");
        assert!(std::ptr::eq(here.gates(), gates()));
        assert!(Arc::ptr_eq(here.races(), direct.races()), "one count of the races");
        assert_eq!(direct.settings.names, Names::podssh());
        assert_eq!(direct.way.user_agent, podssh_ws::dial::user_agent());
        assert!((direct.proxy_of)("relay.example").is_none(), "a direct context names no proxy");
    }

    /// The lease and the session budget reach pod-relay's settings, and the
    /// settings' `Debug` shows neither the lease nor its text.
    #[test]
    fn the_lease_and_the_session_budget_reach_the_settings() {
        // One test holds the global, so no other test sees a lease.
        let text = ["pod-lease/1", "-never-", "shown"].concat();
        assert!(settings().lease.is_none() && !lease_given());
        give_lease(Some(text.clone()));
        assert!(lease_given());
        let (ctx, settings) = (of(&ProxyChoice::Direct), settings());
        assert_eq!(settings.lease.as_deref(), Some(text.as_str()));
        assert_eq!(ctx.settings.lease.as_deref(), Some(text.as_str()), "a context takes it");
        assert!(settings.token_given(), "a lease is for one deployment, so no pool is asked");
        assert!(!format!("{settings:?}").contains("-never-"), "Debug hides the lease");
        give_lease(None);
        assert!(settings.lease.is_some() && !lease_given());
        for (text, want) in [
            (None, None),
            (Some("1048576"), Some(1 << 20)),
            (Some(" 64MiB "), Some(64 << 20)),
            (Some("1g"), Some(1 << 30)),
            (Some("1048575"), None),
            (Some("lots"), None),
            (Some(""), None),
        ] {
            assert_eq!(budget_of(text), want, "{text:?}");
        }
    }

    /// pod-relay's road takes podssh's shape of HTTP/2: `browser` when the
    /// run names none, as podssh's own road (T-1173).
    #[test]
    fn a_run_that_names_no_shape_gives_pod_relay_the_browser_shape() {
        if std::env::var_os(podssh_ws::h2_road::SHAPE_ENV).is_some() {
            return;
        }
        assert_eq!(settings().h2_shape.map(|s| s.name()), Some("browser"));
    }
}
