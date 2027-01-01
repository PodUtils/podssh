//! A link of `podssh ssh node://NAME` on any of its roads (`super::roads`):
//! one type for the race and the resumable layer above it, whichever road
//! won; the words of a race's order and of its end; and what takes the
//! layered stream in the place of SSH, for a copy that races the same roads
//! (T-551). Apart from `roads.rs`, for the length of that file.

use std::pin::Pin;
use std::task::{Context, Poll};

use std::time::Duration;

use podssh_relay::session::client;
use podssh_relay::session::race::{WonAt, HEAD_START};
use podssh_ssh::Log;
use tokio::io::{AsyncRead, AsyncWrite, DuplexStream, ReadBuf};

use crate::layered::Shell;

// The far end's first words on a last fallback at a resume (T-1378).
#[path = "road_judged.rs"]
mod judged;

/// A link on any road.
pub enum Road {
    /// A resume fallback whose first bytes were read within its own bound.
    Greeted(Box<client::Rewound<Road>>),
    /// A last fallback at a resume, whose far end may not know the session.
    Fallback(Box<judged::Judged>),
    #[cfg(feature = "iroh")]
    Iroh(pod_iroh::Stream),
    Pair(DuplexStream),
    Derp(podssh_relay::derp::Link),
    ColdDerp {
        link: podssh_relay::derp::Link,
        _socket: super::derp_first::Close,
    },
    Transit(podssh_relay::transit::Link),
    Piping(podssh_relay::piping::Link),
    OpenTunnel(podssh_relay::opentunnel::client::Link),
    /// A link over a node's Pinggy tunnel (T-548).
    Pinggy(podssh_relay::pinggy::Link),
    /// A channel to a node's alias at Serveo (T-549).
    Serveo(podssh_relay::opentunnel::dial::BoxIo),
    /// A link through ssh-j.com, to a node's name there (T-570).
    SshJ(crate::sshj::client::Link),
    /// A WebSocket to a node's tunnel of HTTP made by `ssh -R` (T-565).
    SshHttp(DuplexStream),
    /// A WebSocket to a node's name at localtunnel's server (T-568).
    LocalTunnel(DuplexStream),
    /// A connection to a port of a node's key at bore.pub (T-569).
    Bore(podssh_relay::opentunnel::dial::BoxIo),
    /// A connection over the pair's ZeroTier network, through ZeroTier
    /// Inc.'s roots and TCP relay (T-733), which a build with the road makes.
    #[cfg_attr(not(all(feature = "zerotier", unix)), allow(dead_code))]
    ZeroTier(podssh_relay::opentunnel::dial::BoxIo),
    /// A routed connection of a Tox TCP relay (T-734), which a build with
    /// the road makes.
    #[cfg_attr(not(feature = "tox"), allow(dead_code))]
    Tox(podssh_relay::opentunnel::dial::BoxIo),
    /// A session of the pair through Yggdrasil's network (T-735), which a
    /// build with the road makes.
    #[cfg_attr(not(feature = "yggdrasil"), allow(dead_code))]
    Ygg(podssh_relay::opentunnel::dial::BoxIo),
    /// A session of the pair through HyperDHT where UDP passes (T-736),
    /// which a build with the road makes.
    #[cfg_attr(not(feature = "hyperdht"), allow(dead_code))]
    HyperDht(podssh_relay::opentunnel::dial::BoxIo),
    /// A session of the pair through a relay of Syncthing's (T-571), which a
    /// build with the road makes.
    #[cfg_attr(not(feature = "strelay"), allow(dead_code))]
    Syncthing(podssh_relay::opentunnel::dial::BoxIo),
    /// A stream to the node's onion service through the Tor network
    /// (T-578), which a build with the Tor road makes.
    #[cfg_attr(not(feature = "tor"), allow(dead_code))]
    Onion(podssh_relay::opentunnel::dial::BoxIo),
    /// A link of numbered POSTs and a stream of events each way through
    /// smee.io's server (T-741).
    Smee(podssh_relay::opentunnel::dial::BoxIo),
    /// A link of sealed uploads to public file hosts, their URLs as notes at
    /// a public MQTT broker (T-738), which a build with the road makes.
    FileHost(podssh_relay::opentunnel::dial::BoxIo),
    /// A tunnel of TLS with SRP through the relay of gsocket, to the node
    /// of the same secret (T-707), which a build with the road makes.
    #[cfg_attr(not(feature = "gsr"), allow(dead_code))]
    Gsr(podssh_relay::opentunnel::dial::BoxIo),
    /// A WebSocket to a node's tunnel of Cloudflare's: a quick tunnel of its
    /// record (T-445), which a build with the iroh road reads, or the named
    /// tunnel that the net names for the member (T-1113), in each build.
    Tunnel(DuplexStream),
}

impl AsyncRead for Road {
    fn poll_read(self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<std::io::Result<()>> {
        match self.get_mut() {
            #[cfg(feature = "iroh")]
            Road::Iroh(link) => Pin::new(link).poll_read(cx, buf),
            Road::Greeted(link) => Pin::new(link).poll_read(cx, buf),
            Road::Fallback(link) => Pin::new(link).poll_read(cx, buf),
            Road::Pair(link) => Pin::new(link).poll_read(cx, buf),
            Road::Derp(link) | Road::ColdDerp { link, .. } => Pin::new(link).poll_read(cx, buf),
            Road::Transit(link) => Pin::new(link).poll_read(cx, buf),
            Road::Piping(link) => Pin::new(link).poll_read(cx, buf),
            Road::OpenTunnel(link) => Pin::new(link).poll_read(cx, buf),
            Road::Pinggy(link) => Pin::new(link).poll_read(cx, buf),
            Road::Serveo(link) => Pin::new(link).poll_read(cx, buf),
            Road::SshJ(link) => Pin::new(link).poll_read(cx, buf),
            Road::SshHttp(link) => Pin::new(link).poll_read(cx, buf),
            Road::LocalTunnel(link) => Pin::new(link).poll_read(cx, buf),
            Road::Bore(link) => Pin::new(link).poll_read(cx, buf),
            Road::ZeroTier(link)
            | Road::Tox(link)
            | Road::Ygg(link)
            | Road::HyperDht(link)
            | Road::Syncthing(link)
            | Road::Onion(link)
            | Road::Smee(link)
            | Road::FileHost(link)
            | Road::Gsr(link) => Pin::new(link).poll_read(cx, buf),
            Road::Tunnel(link) => Pin::new(link).poll_read(cx, buf),
        }
    }
}

impl AsyncWrite for Road {
    fn poll_write(self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &[u8]) -> Poll<std::io::Result<usize>> {
        match self.get_mut() {
            #[cfg(feature = "iroh")]
            Road::Iroh(link) => Pin::new(link).poll_write(cx, buf),
            Road::Greeted(link) => Pin::new(link).poll_write(cx, buf),
            Road::Fallback(link) => Pin::new(link).poll_write(cx, buf),
            Road::Pair(link) => Pin::new(link).poll_write(cx, buf),
            Road::Derp(link) | Road::ColdDerp { link, .. } => Pin::new(link).poll_write(cx, buf),
            Road::Transit(link) => Pin::new(link).poll_write(cx, buf),
            Road::Piping(link) => Pin::new(link).poll_write(cx, buf),
            Road::OpenTunnel(link) => Pin::new(link).poll_write(cx, buf),
            Road::Pinggy(link) => Pin::new(link).poll_write(cx, buf),
            Road::Serveo(link) => Pin::new(link).poll_write(cx, buf),
            Road::SshJ(link) => Pin::new(link).poll_write(cx, buf),
            Road::SshHttp(link) => Pin::new(link).poll_write(cx, buf),
            Road::LocalTunnel(link) => Pin::new(link).poll_write(cx, buf),
            Road::Bore(link) => Pin::new(link).poll_write(cx, buf),
            Road::ZeroTier(link)
            | Road::Tox(link)
            | Road::Ygg(link)
            | Road::HyperDht(link)
            | Road::Syncthing(link)
            | Road::Onion(link)
            | Road::Smee(link)
            | Road::FileHost(link)
            | Road::Gsr(link) => Pin::new(link).poll_write(cx, buf),
            Road::Tunnel(link) => Pin::new(link).poll_write(cx, buf),
        }
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        match self.get_mut() {
            #[cfg(feature = "iroh")]
            Road::Iroh(link) => Pin::new(link).poll_flush(cx),
            Road::Greeted(link) => Pin::new(link).poll_flush(cx),
            Road::Fallback(link) => Pin::new(link).poll_flush(cx),
            Road::Pair(link) => Pin::new(link).poll_flush(cx),
            Road::Derp(link) | Road::ColdDerp { link, .. } => Pin::new(link).poll_flush(cx),
            Road::Transit(link) => Pin::new(link).poll_flush(cx),
            Road::Piping(link) => Pin::new(link).poll_flush(cx),
            Road::OpenTunnel(link) => Pin::new(link).poll_flush(cx),
            Road::Pinggy(link) => Pin::new(link).poll_flush(cx),
            Road::Serveo(link) => Pin::new(link).poll_flush(cx),
            Road::SshJ(link) => Pin::new(link).poll_flush(cx),
            Road::SshHttp(link) => Pin::new(link).poll_flush(cx),
            Road::LocalTunnel(link) => Pin::new(link).poll_flush(cx),
            Road::Bore(link) => Pin::new(link).poll_flush(cx),
            Road::ZeroTier(link)
            | Road::Tox(link)
            | Road::Ygg(link)
            | Road::HyperDht(link)
            | Road::Syncthing(link)
            | Road::Onion(link)
            | Road::Smee(link)
            | Road::FileHost(link)
            | Road::Gsr(link) => Pin::new(link).poll_flush(cx),
            Road::Tunnel(link) => Pin::new(link).poll_flush(cx),
        }
    }

    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        match self.get_mut() {
            #[cfg(feature = "iroh")]
            Road::Iroh(link) => Pin::new(link).poll_shutdown(cx),
            Road::Greeted(link) => Pin::new(link).poll_shutdown(cx),
            Road::Fallback(link) => Pin::new(link).poll_shutdown(cx),
            Road::Pair(link) => Pin::new(link).poll_shutdown(cx),
            Road::Derp(link) | Road::ColdDerp { link, .. } => Pin::new(link).poll_shutdown(cx),
            Road::Transit(link) => Pin::new(link).poll_shutdown(cx),
            Road::Piping(link) => Pin::new(link).poll_shutdown(cx),
            Road::OpenTunnel(link) => Pin::new(link).poll_shutdown(cx),
            Road::Pinggy(link) => Pin::new(link).poll_shutdown(cx),
            Road::Serveo(link) => Pin::new(link).poll_shutdown(cx),
            Road::SshJ(link) => Pin::new(link).poll_shutdown(cx),
            Road::SshHttp(link) => Pin::new(link).poll_shutdown(cx),
            Road::LocalTunnel(link) => Pin::new(link).poll_shutdown(cx),
            Road::Bore(link) => Pin::new(link).poll_shutdown(cx),
            Road::ZeroTier(link)
            | Road::Tox(link)
            | Road::Ygg(link)
            | Road::HyperDht(link)
            | Road::Syncthing(link)
            | Road::Onion(link)
            | Road::Smee(link)
            | Road::FileHost(link)
            | Road::Gsr(link) => Pin::new(link).poll_shutdown(cx),
            Road::Tunnel(link) => Pin::new(link).poll_shutdown(cx),
        }
    }
}

/// Which road a place of the race is.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Iroh,
    Pair,
    Derp,
    Transit,
    Piping,
    OpenTunnel,
    /// A node's Pinggy tunnel, a last fallback of Q78 (T-548).
    Pinggy,
    /// croc's relay, a last fallback of Q78 (T-694).
    Croc,
    /// The pair's ZeroTier network, a last fallback of Q78 (T-733).
    #[cfg_attr(not(all(feature = "zerotier", unix)), allow(dead_code))]
    ZeroTier,
    /// A Tox TCP relay, a last fallback of Q78 (T-734).
    #[cfg_attr(not(feature = "tox"), allow(dead_code))]
    Tox,
    /// Yggdrasil's network, a last fallback of Q78 (T-735).
    #[cfg_attr(not(feature = "yggdrasil"), allow(dead_code))]
    Ygg,
    /// HyperDHT where UDP passes (T-736, Q77, Q82).
    #[cfg_attr(not(feature = "hyperdht"), allow(dead_code))]
    HyperDht,
    /// A relay of Syncthing's pool, a last fallback of Q78 (T-571).
    #[cfg_attr(not(feature = "strelay"), allow(dead_code))]
    Syncthing,
    /// A node's onion service in the Tor network, a last fallback of Q78 (T-578).
    Onion,
    /// The pair's channels at smee.io's server, a last fallback of Q78 (T-741).
    Smee,
    /// Public file hosts and an MQTT broker, the last of the last fallbacks of
    /// Q78 (T-738).
    FileHost,
    /// A node's alias at Serveo, a last fallback of Q78 (T-549).
    Serveo,
    /// A node's name at ssh-j.com, a last fallback of Q78 (T-570).
    SshJ,
    /// A node's tunnel of HTTP made by `ssh -R`, the last of the fallbacks of
    /// Q78 (T-565), whether its name was given in this run, and the id of the
    /// word whose zone holds the name known before the race (Sandhole's,
    /// T-743; srv.us's, T-566; tunnl.gg's, T-567; else localhost.run's).
    SshHttp(bool, &'static str),
    /// The node's tunnel at srv.us, whose name its key gives (T-566).
    SrvUs,
    /// A node's name at localtunnel's server, the last of the fallbacks of Q78 (T-568).
    LocalTunnel,
    /// A port of a node's key at bore.pub, the last of the fallbacks of Q78 (T-569).
    Bore,
    /// The relay of gsocket, by a secret that both ends share (T-707).
    Gsr,
    /// The tunnel's name of `ssh -R` through a Bare node, the last of all (T-740).
    Bare,
    /// A road of the node's record, by its name.
    Record(&'static str),
    /// A leg at a member of the net with the relay role (T-434).
    Member,
    /// A visit to the node's STCP service at the user's frps (T-498).
    Frp,
    /// The tunnel of Cloudflare's that the net names for the member (T-1113).
    Tunnel,
}

/// The layer's settings for a race of `kinds`: no spare link where each
/// road is a third party's tunnel of HTTP. A spare goes through the same
/// third party, which can hold the far end's bytes for longer than a spare
/// waits (localhost.run, 13 s and more): the spare then takes the session,
/// the far end replays the same bytes into the same holding, and nothing
/// comes through. The heartbeat still finds a dead link, after 30 s.
pub(crate) fn spares(kinds: &[Kind], settings: podssh_relay::session::Settings) -> podssh_relay::session::Settings {
    let held = !kinds.is_empty() && kinds.iter().all(|kind| kind.a_tunnel_of_http());
    podssh_relay::session::Settings { spare_links: settings.spare_links && !held, ..settings }
}

impl Kind {
    /// Whether this road is a third party's tunnel of HTTP, which ends the
    /// visitor's HTTPS and may hold what it carries.
    fn a_tunnel_of_http(self) -> bool {
        use Kind::*;
        matches!(self, Pinggy | Serveo | SshHttp(..) | SrvUs | LocalTunnel | Bare)
    }

    /// Whether this is a road of the pair's secret that is a last fallback
    /// of Q78: croc's relay and the roads after it.
    pub(crate) fn of_the_pair_last(self) -> bool {
        use Kind::*;
        matches!(self, Croc | ZeroTier | Tox | Ygg | HyperDht | Syncthing | Onion | Smee | FileHost)
    }

    pub(crate) fn name(self) -> &'static str {
        match self {
            Kind::Record(name) => name,
            Kind::Iroh => "the iroh road",
            Kind::Pair => "the pair's road",
            Kind::Derp => "the DERP road",
            Kind::Transit => "the transit road",
            Kind::Piping => "the Piping Server road",
            Kind::OpenTunnel => "the OpenTunnel road",
            Kind::Pinggy => "the Pinggy road",
            Kind::Croc => "croc's relay road",
            Kind::ZeroTier => "ZeroTier's road",
            Kind::Tox => "the Tox road",
            Kind::Ygg => "Yggdrasil's road",
            Kind::HyperDht => "HyperDHT's road",
            Kind::Syncthing => "Syncthing's relay road",
            Kind::Onion => "the onion road",
            Kind::Smee => "the smee.io road",
            Kind::FileHost => "the file-host road",
            Kind::Serveo => "the Serveo road",
            Kind::SshJ => "the ssh-j road",
            Kind::SshHttp(_, "sandhole") => "the Sandhole road",
            Kind::SshHttp(_, "srv-us") | Kind::SrvUs => "the srv.us road",
            Kind::SshHttp(_, "tunnl-gg") => "the tunnl.gg road",
            Kind::SshHttp(_, _) => "the localhost.run road",
            Kind::LocalTunnel => "the localtunnel road",
            Kind::Bore => "the bore road",
            Kind::Gsr => "the GSRN road",
            Kind::Bare => "the Bare hop",
            Kind::Member => "a member's relay role",
            Kind::Frp => "the frp road",
            Kind::Tunnel => "the net's tunnel road",
        }
    }
}

/// The roads of a race that are fallbacks which nobody asked for, for the
/// words of its order.
#[derive(Clone, Copy)]
pub(super) struct Unasked {
    /// A DERP ticket kept, or of the net (Q50).
    pub derp: bool,
    /// An OpenTunnel name kept (Q76).
    pub opentunnel: bool,
    /// The Piping Server road that `PODSSH_PIPING` did not ask for (Q65).
    pub piping: bool,
    /// Where a Pinggy address that nobody gave comes from, the last
    /// fallback (Q78): the node's record, a kept name, or both.
    pub pinggy: Option<&'static str>,
}

/// The order of the roads, for `-v`.
pub(super) fn order(kinds: &[Kind], unasked: Unasked) -> String {
    let mut words = Vec::new();
    for (at, kind) in kinds.iter().enumerate() {
        let when = match (at, kind) {
            (0, _) => "first".to_string(),
            (_, Kind::Derp) if unasked.derp => "when each road before it failed (a kept ticket)".to_string(),
            (_, Kind::Transit) => "when each road before it failed".to_string(),
            (_, kind) if kind.of_the_pair_last() => "when each road before it failed (the last fallback)".to_string(),
            (_, Kind::OpenTunnel) if unasked.opentunnel => "when each road before it failed (a kept name)".to_string(),
            (_, Kind::Record(_)) if !matches!(kinds[at - 1], Kind::Record(_)) => {
                "when each road before it failed (the node's record of pkarr)".to_string()
            }
            (_, Kind::Member) => "when each road before it failed (a member of the net that relays)".to_string(),
            (_, Kind::Frp) => "when each road before it failed (the user's frps)".to_string(),
            (_, Kind::Gsr) => "when each road before it failed (the shared secret)".to_string(),
            (_, Kind::Pinggy) if unasked.pinggy.is_some() => {
                let from = unasked.pinggy.unwrap_or_default();
                format!("when each road before it failed ({from}, the last fallback)")
            }
            (_, Kind::Serveo) => {
                "when each road before it failed (the alias of the node's key, the last fallback)".to_string()
            }
            (_, Kind::SshJ | Kind::SrvUs | Kind::LocalTunnel | Kind::Bore) => {
                "when each road before it failed (the node's key, the last fallback)".to_string()
            }
            (_, Kind::Bare) => {
                "when each road before it failed (the tunnel's name through a Bare node, the last fallback)".to_string()
            }
            (_, Kind::SshHttp(false, _)) => {
                "when each road before it failed (a kept name or its record, the last fallback)".to_string()
            }
            (_, Kind::Piping) if unasked.piping => {
                "when each road before it failed and one found the WebSocket upgrade refused".to_string()
            }
            _ => format!("{} ms after", HEAD_START.as_millis()),
        };
        words.push(format!("{} {when}", kind.name()));
    }
    words.join(", ")
}

/// What a race serves beside its stream (T-551): the shell of `podssh ssh`,
/// whose far end may keep it and whose silence is a notice, and the signals
/// that it takes; a copy has neither, and reads those its command took.
#[derive(Clone, Copy)]
pub(super) struct Rider<'s> {
    pub wait: super::login_wait::LoginWait,
    pub shell: Option<Shell<'s>>,
    pub take: Option<crate::hangup::Which>,
}

/// The layered stream of a race, once a road answered and the layer is up.
pub(super) struct Handed {
    /// The bytes of SSH, under the end-to-end channel and the layer.
    pub stream: DuplexStream,
    /// Whether the end-to-end channel runs above the layer (T-588).
    pub channel: bool,
}

/// Each road's reason, in the order of the race.
pub(super) fn lost_words(kinds: &[Kind], lost: &[String]) -> String {
    let each: Vec<String> = kinds.iter().zip(lost).map(|(kind, why)| format!("{}: {why}", kind.name())).collect();
    each.join("; ")
}

/// The winner's link, with the bytes that the race read given back first,
/// and a line with `-v`; the road is kept as the one that last reached the
/// node.
pub(super) fn winner(
    won: WonAt<Road>,
    took: Duration,
    kinds: &[Kind],
    shown: &str,
    log: &Log,
) -> client::Rewound<Road> {
    let road = kinds.get(won.at).map_or("a road", |kind| kind.name());
    log.verbose(&format!("{shown}: {road} answered first, in {} ms", took.as_millis()));
    // The road that reached the node, for `podssh status --net` (T-435);
    // `shown` is `node://` and the label, as `super::roads::ride` makes it.
    if let Some(label) = shown.strip_prefix(super::node::SCHEME) {
        crate::net::reached::reached(label, road, took);
    }
    won.link.rewound()
}

#[cfg(test)]
mod tests {
    use super::*;
    use podssh_relay::session::Settings;

    fn on() -> Settings {
        Settings { spare_links: true, ..Settings::default() }
    }

    #[test]
    fn tunnels_of_http_alone_take_no_spare_link_and_any_other_road_keeps_them() {
        let lhr = Kind::SshHttp(false, "localhost.run");
        assert!(!spares(&[lhr, Kind::Bare], on()).spare_links, "localhost.run and its Bare hop alone");
        assert!(!spares(&[Kind::Pinggy, Kind::Serveo, Kind::SrvUs, Kind::LocalTunnel], on()).spare_links);
        assert!(spares(&[Kind::Pair, lhr], on()).spare_links, "the pair's road beside it");
        assert!(spares(&[Kind::Bore, lhr], on()).spare_links, "a port at bore.pub holds nothing");
        assert!(spares(&[], on()).spare_links, "no race: as asked");
        assert!(
            !spares(&[Kind::Pair], Settings { spare_links: false, ..on() }).spare_links,
            "PODSSH_SPARE_LINKS=no holds"
        );
    }
}
