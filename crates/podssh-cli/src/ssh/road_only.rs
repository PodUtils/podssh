//! One road of a node's race at a time, for `podssh verify-access` (T-1077):
//! each race of the process keeps the road chosen here alone, so that the
//! layer, the channel and SSH above it run on that road and on no other; and
//! the roads of the last race made with none chosen, each with its id and
//! whether it is a fallback, are kept for the command's list. A process runs
//! one command, and `verify-access` checks its roads one after the other, so
//! one choice at a time, as `crate::connect_bound` keeps one watch.

use std::sync::Mutex;
use std::time::Duration;

use podssh_relay::session::race::Start;

use super::road_link::Kind;

/// The road that each race keeps alone, by its id; `None`: each road.
static ONLY: Mutex<Option<String>> = Mutex::new(None);

/// The roads of the last race made with no road chosen, in its order.
static SEEN: Mutex<Vec<Seen>> = Mutex::new(Vec::new());

/// A road of a race, as the command's list names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Seen {
    /// The word of `--road`: `pair`, `iroh`, `record-derp`.
    pub id: String,
    /// The words of the race: `the pair's road`.
    pub name: &'static str,
    /// It starts only once each road before it failed. The first road of a
    /// race starts at once, whatever its start says.
    pub fallback: bool,
}

/// The ids of each road that a race can hold, and of each road of a host
/// (`crate::verify_access`): a word of `--road` that is none of these is
/// refused before anything connects.
pub(crate) const KNOWN: &[&str] = &[
    "relay",
    "direct",
    "carrier",
    "iroh",
    "derp",
    "cloudflare",
    "cloud",
    "forwarder",
    "shadowsocks",
    "via",
    "vless",
    "wstunnel",
    "chisel",
    "trojan",
    "tuic",
    "hysteria",
    "turn",
    "pair",
    "transit",
    "piping",
    "opentunnel",
    "pinggy",
    "croc",
    "zerotier",
    "tox",
    "yggdrasil",
    "hyperdht",
    "syncthing",
    "onion",
    "smee",
    "filehost",
    "serveo",
    "sshj",
    "sandhole",
    "srv-us",
    "tunnl-gg",
    "localhost-run",
    "localtunnel",
    "bore",
    "gsr",
    "bare",
    "member",
    "frp",
    "tunnel",
    "record-iroh",
    "record-derp",
    "record-quick",
    "record-opentunnel",
];

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Each race from now on keeps the road `id` alone; `None`: each road.
pub(crate) fn only(id: Option<&str>) {
    *lock(&ONLY) = id.map(str::to_string);
}

/// The road that each race keeps alone, when one is chosen.
pub(crate) fn chosen() -> Option<String> {
    lock(&ONLY).clone()
}

/// The roads of the last race made with no road chosen.
pub(crate) fn seen() -> Vec<Seen> {
    lock(&SEEN).clone()
}

/// The attempts of a race, and which road each is: each road with none
/// chosen, and the roads seen kept; else the chosen road alone, at once, as
/// a race starts its first road whatever its start.
pub(crate) fn keep<T>(list: Vec<(Start, T)>, kinds: Vec<Kind>) -> (Vec<(Start, T)>, Vec<Kind>) {
    let (list, kinds, seen) = kept(chosen().as_deref(), list, kinds);
    if let Some(seen) = seen {
        *lock(&SEEN) = seen;
    }
    (list, kinds)
}

/// What [`kept`] gives: the attempts, their roads, and the list seen.
type Kept<T> = (Vec<(Start, T)>, Vec<Kind>, Option<Vec<Seen>>);

/// [`keep`] for the road `id`, with the list of the roads when none is
/// chosen; apart from the process's choice, for the tests.
fn kept<T>(id: Option<&str>, list: Vec<(Start, T)>, kinds: Vec<Kind>) -> Kept<T> {
    let Some(id) = id else {
        let seen = list.iter().zip(&kinds).enumerate().map(|(at, ((start, _), kind))| Seen {
            id: kind.id(),
            name: kind.name(),
            fallback: at > 0 && matches!(start, Start::WhenAllFailed),
        });
        let seen = seen.collect();
        return (list, kinds, Some(seen));
    };
    let (mut kept, mut which) = (Vec::new(), Vec::new());
    for ((_, going), kind) in list.into_iter().zip(kinds) {
        if kind.id() == id {
            kept.push((Start::After(Duration::ZERO), going));
            which.push(kind);
        }
    }
    (kept, which, None)
}

impl Kind {
    /// The word of `--road` for this road: one of [`KNOWN`].
    pub(crate) fn id(self) -> String {
        let id = match self {
            // `the iroh road of its record` is `record-iroh`.
            Kind::Record(name) => {
                let word = name.trim_start_matches("the ").split(' ').next().unwrap_or_default();
                return format!("record-{}", word.to_ascii_lowercase());
            }
            Kind::Iroh => "iroh",
            Kind::Pair => "pair",
            Kind::Derp => "derp",
            Kind::Transit => "transit",
            Kind::Piping => "piping",
            Kind::OpenTunnel => "opentunnel",
            Kind::Pinggy => "pinggy",
            Kind::Croc => "croc",
            Kind::ZeroTier => "zerotier",
            Kind::Tox => "tox",
            Kind::Ygg => "yggdrasil",
            Kind::HyperDht => "hyperdht",
            Kind::Syncthing => "syncthing",
            Kind::Onion => "onion",
            Kind::Smee => "smee",
            Kind::FileHost => "filehost",
            Kind::Serveo => "serveo",
            Kind::SshJ => "sshj",
            Kind::SshHttp(_, "sandhole") => "sandhole",
            Kind::SshHttp(_, "srv-us") | Kind::SrvUs => "srv-us",
            Kind::SshHttp(_, "tunnl-gg") => "tunnl-gg",
            Kind::SshHttp(_, _) => "localhost-run",
            Kind::LocalTunnel => "localtunnel",
            Kind::Bore => "bore",
            Kind::Gsr => "gsr",
            Kind::Bare => "bare",
            Kind::Member => "member",
            Kind::Frp => "frp",
            Kind::Tunnel => "tunnel",
        };
        id.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each road that a race can hold, once.
    fn each_kind() -> Vec<Kind> {
        let mut kinds = vec![
            Kind::Iroh,
            Kind::Pair,
            Kind::Derp,
            Kind::Transit,
            Kind::Piping,
            Kind::OpenTunnel,
            Kind::Pinggy,
            Kind::Croc,
            Kind::ZeroTier,
            Kind::Tox,
            Kind::Ygg,
            Kind::HyperDht,
            Kind::Syncthing,
            Kind::Onion,
            Kind::Smee,
            Kind::FileHost,
            Kind::Serveo,
            Kind::SshJ,
            Kind::SrvUs,
            Kind::LocalTunnel,
            Kind::Bore,
            Kind::Gsr,
            Kind::Bare,
            Kind::Member,
            Kind::Frp,
            Kind::Tunnel,
        ];
        for zone in ["sandhole", "srv-us", "tunnl-gg", "localhost-run"] {
            kinds.push(Kind::SshHttp(false, zone));
        }
        for name in [
            "the iroh road of its record",
            "the DERP road of its record",
            "the quick tunnel of its record",
            "the OpenTunnel road of its record",
        ] {
            kinds.push(Kind::Record(name));
        }
        kinds
    }

    /// Each road's id is a word that `--road` takes, so that no road of a
    /// race is one that the command cannot name.
    #[test]
    fn each_road_has_a_known_id() {
        for kind in each_kind() {
            assert!(KNOWN.contains(&kind.id().as_str()), "{}: {}", kind.name(), kind.id());
        }
        assert_eq!(Kind::Record("the quick tunnel of its record").id(), "record-quick");
        assert_eq!(Kind::SshHttp(true, "localhost.run").id(), "localhost-run");
    }

    /// With none chosen, a race keeps each road and its list is seen, the
    /// first never a fallback; with one chosen, that road alone, at once,
    /// and no list.
    #[test]
    fn a_chosen_road_races_alone_and_at_once() {
        let starts =
            vec![(Start::WhenAllFailed, 1), (Start::After(Duration::from_millis(250)), 2), (Start::WhenAllFailed, 3)];
        let kinds = vec![Kind::Iroh, Kind::Pair, Kind::Transit];
        let (list, which, seen) = kept(None, starts.clone(), kinds.clone());
        assert_eq!(list.len(), 3);
        assert!(which == kinds);
        let ids: Vec<(String, bool)> = seen.unwrap_or_default().into_iter().map(|s| (s.id, s.fallback)).collect();
        let want = [("iroh", false), ("pair", false), ("transit", true)].map(|(id, f)| (id.to_string(), f));
        assert_eq!(ids, want);
        let (list, which, seen) = kept(Some("transit"), starts, kinds);
        assert_eq!(list.len(), 1);
        assert!(matches!(list[0], (Start::After(wait), 3) if wait == Duration::ZERO));
        assert!(which == [Kind::Transit]);
        assert!(seen.is_none(), "a race with a road chosen leaves the list as it was");
    }
}
