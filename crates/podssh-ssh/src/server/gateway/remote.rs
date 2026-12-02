//! `ssh -R` through a gateway (T-1091): the forwards that the upstream
//! granted on the client's word, and each `forwarded-tcpip` channel that the
//! upstream opens on one of them, opened again to the client and carried
//! by `pump.rs`.
//!
//! The handler asks the upstream (`handler_forward.rs`); this module keeps
//! what was granted, shared with the upstream's own handler (`Pinned`),
//! which russh calls inside the upstream's loop while the client's handler
//! may be in the middle of a request. A channel of the upstream is opened to
//! the client only for a port that a forward of this connection holds, only
//! while the client's side is there, and only within the connection's
//! bound of open forwards; else it is refused, and the upstream closes its
//! end.

use std::sync::{Arc, Mutex};

use russh::client;
use russh::server::Handle;
use russh::{Channel, ChannelOpenFailure};

use super::handler::OPEN_LIMIT;
use super::pump;
use crate::server::audit::Marks;
use crate::server::direct::{self, Slots};
use crate::server::remote_forward::MAX_REMOTE_FORWARDS;

/// The longest address that a request of `-R` may name: a host name.
const MOST_ADDRESS: usize = 255;

/// The forwards of `-R` that one upstream connection holds for its client,
/// and the client's side, once a forward was granted.
#[derive(Default)]
pub struct Back {
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    /// None before the first grant, and after the client left: each
    /// channel is refused.
    down: Option<Down>,
    /// Each forward granted: the address that the client named, and the
    /// port that the upstream bound.
    live: Vec<(String, u32)>,
}

/// The client's side of a connection: what opens a channel there, who
/// logged in, the audit log's lines, and the bound of open forwards.
#[derive(Clone)]
pub(super) struct Down {
    pub(super) handle: Handle,
    pub(super) who: String,
    pub(super) marks: Marks,
    pub(super) slots: Slots,
}

/// A connection that came on a forward of the upstream, as it names it.
pub(super) struct Arrived {
    pub(super) address: String,
    pub(super) port: u32,
    pub(super) from: String,
    pub(super) from_port: u32,
}

impl Back {
    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// The forwards granted now.
    pub(super) fn count(&self) -> usize {
        self.state().live.len()
    }

    /// Whether `address` and `port` are a forward granted.
    pub(super) fn has(&self, address: &str, port: u32) -> bool {
        self.state().live.iter().any(|(a, p)| a == address && *p == port)
    }

    /// A forward that the upstream granted, and the client's side that its
    /// channels open on.
    pub(super) fn add(&self, address: &str, port: u32, down: Down) {
        let mut state = self.state();
        state.down = Some(down);
        state.live.push((address.to_string(), port));
    }

    /// A forward cancelled.
    pub(super) fn remove(&self, address: &str, port: u32) {
        self.state().live.retain(|(a, p)| !(a == address && *p == port));
    }

    /// The client left: each later channel is refused, and the handle of
    /// its connection is let go.
    pub(super) fn close(&self) {
        let mut state = self.state();
        state.down = None;
        state.live.clear();
    }

    /// A channel that the upstream opened on a forward: opened to the
    /// client with the client's own address of that forward, then carried;
    /// else refused with why. Never waits for the client: russh runs this
    /// inside the upstream's loop.
    pub(super) async fn carry(&self, up: Channel<client::Msg>, at: Arrived, reply: client::ChannelOpenHandle) {
        let admitted = {
            let state = self.state();
            let address = matched(&state.live, &at.address, at.port).map(str::to_string);
            (state.down.clone(), address)
        };
        let (down, address) = match admitted {
            (Some(down), Some(address)) => (down, address),
            (down, _) => {
                // The upstream opened a channel that no forward of the
                // client asked for, or the client is gone.
                if let Some(down) = down {
                    let why = format!("the upstream opened a channel on port {}, which no -R here asked for", at.port);
                    down.marks.remote_refused(&down.who, &at.address, at.port, &why);
                }
                reply.reject(ChannelOpenFailure::AdministrativelyProhibited).await;
                return;
            }
        };
        let Some(slot) = down.slots.take() else {
            down.marks.remote_refused(&down.who, &address, at.port, direct::FULL);
            reply.reject(ChannelOpenFailure::ResourceShortage).await;
            return;
        };
        let mut mark = down.marks.remote(&down.who, &address, at.port);
        tokio::spawn(async move {
            let _slot = slot;
            let opened = down.handle.channel_open_forwarded_tcpip(address.clone(), at.port, at.from, at.from_port);
            let why = match tokio::time::timeout(OPEN_LIMIT, opened).await {
                Ok(Ok(channel)) => {
                    reply.accept().await;
                    let tally = match mark.as_mut() {
                        Some(mark) => {
                            mark.opened();
                            mark.tally()
                        }
                        None => Arc::default(),
                    };
                    // The mark, and its end in the audit log, last as long
                    // as the forward does.
                    pump::forward(channel, up, down.handle.clone(), tally).await;
                    return;
                }
                Ok(Err(e)) => format!("the client did not open the channel of -R: {}", podssh_ws::text::said(&e)),
                Err(_) => format!("the client did not open the channel of -R within {} s", OPEN_LIMIT.as_secs()),
            };
            if let Some(mark) = mark.as_mut() {
                mark.refused(&why);
            }
            reply.reject(direct::connect_failed(&why)).await;
        });
    }
}

/// The address that the client named for the forward of `port`: the port
/// decides, and the address between two forwards on one port, as podssh's
/// own client finds its forward. The client's own words go back to it, as
/// OpenSSH's client matches a channel by the address that it sent.
fn matched<'a>(live: &'a [(String, u32)], address: &str, port: u32) -> Option<&'a str> {
    let mut on_port = live.iter().filter(|(_, p)| *p == port);
    let first = on_port.next()?;
    if on_port.next().is_none() {
        return Some(first.0.as_str());
    }
    live.iter().find(|(a, p)| *p == port && a == address).map(|(a, _)| a.as_str())
}

/// Why a request of `-R` is refused before the upstream hears of it:
/// forwarding turned off, a port that is no TCP port, an address that is no
/// host name or address, the connection's cap, or the same forward twice.
pub(super) fn refusal(no_forwarding: bool, address: &str, port: u32, back: &Back) -> Option<String> {
    if no_forwarding {
        return Some("--no-forwarding".into());
    }
    if port > u32::from(u16::MAX) {
        return Some(format!("port {port} is past 65535"));
    }
    if address.len() > MOST_ADDRESS || address.chars().any(char::is_control) {
        return Some("the address is no host name or address".into());
    }
    if back.count() >= MAX_REMOTE_FORWARDS {
        return Some(format!("{MAX_REMOTE_FORWARDS} forwards of -R are open on this connection already"));
    }
    if port != 0 && back.has(address, port) {
        return Some("that address and port are forwarded already on this connection".into());
    }
    None
}

/// The port that the client is told: the one it asked for, which the
/// upstream answers with no port (russh reads that as 0), or the one that
/// the upstream bound for a request of port 0. `Err` for an upstream that
/// bound none, or no TCP port.
pub(super) fn bound(asked: u32, given: u32) -> Result<u32, String> {
    match (asked, given) {
        (0, 0) => Err("the upstream granted port 0 and named no port that it bound".into()),
        (0, given) if given > u32::from(u16::MAX) => Err(format!("the upstream bound port {given}, past 65535")),
        (0, given) => Ok(given),
        (asked, 0) => Ok(asked),
        (asked, given) if given == asked => Ok(asked),
        (asked, given) => Err(format!("the upstream bound port {given} for a request of port {asked}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn live(pairs: &[(&str, u32)]) -> Vec<(String, u32)> {
        pairs.iter().map(|(a, p)| (a.to_string(), *p)).collect()
    }

    /// The port decides; the address only between two forwards on one
    /// port; the client's own address goes back; no forward, no channel.
    #[test]
    fn a_channel_of_the_upstream_finds_its_forward_by_port_then_address() {
        let one = live(&[("localhost", 8080), ("", 9090)]);
        let cases: [(&str, u32, Option<&str>); 4] = [
            ("localhost", 8080, Some("localhost")),
            // An upstream that names the address as it bound it.
            ("127.0.0.1", 8080, Some("localhost")),
            ("0.0.0.0", 9090, Some("")),
            ("localhost", 7070, None),
        ];
        for (address, port, want) in cases {
            assert_eq!(matched(&one, address, port), want, "{address}:{port}");
        }
        let two = live(&[("localhost", 8080), ("10.0.0.1", 8080)]);
        assert_eq!(matched(&two, "10.0.0.1", 8080), Some("10.0.0.1"));
        assert_eq!(matched(&two, "localhost", 8080), Some("localhost"));
        assert_eq!(matched(&two, "192.0.2.1", 8080), None, "two on one port and neither named");
        assert_eq!(matched(&[], "localhost", 8080), None);
    }

    /// The port that the client is told, for each answer of the upstream.
    #[test]
    fn the_client_is_told_the_port_that_the_upstream_bound() {
        let cases: &[(u32, u32, Result<u32, ()>)] = &[
            (18082, 0, Ok(18082)),
            (18082, 18082, Ok(18082)),
            (0, 40123, Ok(40123)),
            (0, 0, Err(())),
            (0, 70000, Err(())),
            (18082, 18083, Err(())),
        ];
        for (asked, given, want) in cases {
            assert_eq!(bound(*asked, *given).map_err(|_| ()), *want, "asked {asked}, given {given}");
        }
    }

    /// Each refusal before the upstream hears of a request, and the cap.
    #[test]
    fn a_request_of_r_is_refused_before_the_upstream_by_each_rule() {
        let back = Back::default();
        assert_eq!(refusal(false, "localhost", 18082, &back), None);
        assert_eq!(refusal(false, "", 0, &back), None, "port 0 and any address of the upstream");
        assert_eq!(refusal(true, "localhost", 18082, &back).as_deref(), Some("--no-forwarding"));
        assert!(refusal(false, "localhost", 70000, &back).is_some_and(|w| w.contains("past 65535")));
        assert!(refusal(false, "local\nhost", 1, &back).is_some_and(|w| w.contains("no host name")));
        assert!(refusal(false, &"a".repeat(256), 1, &back).is_some_and(|w| w.contains("no host name")));
    }

    /// The cap counts the forwards granted; the same one twice is refused,
    /// and a cancel frees its place.
    #[test]
    fn the_forwards_granted_are_capped_and_a_cancel_frees_one() {
        let back = Back::default();
        back.state().live = vec![("localhost".to_string(), 18082)];
        assert!(refusal(false, "localhost", 18082, &back).is_some_and(|w| w.contains("forwarded already")));
        assert_eq!(refusal(false, "localhost", 0, &back), None, "port 0 is never the same forward");
        assert!(back.has("localhost", 18082) && !back.has("", 18082));
        back.remove("localhost", 18082);
        assert_eq!(back.count(), 0);
        back.state().live = (0..MAX_REMOTE_FORWARDS as u32).map(|n| ("localhost".to_string(), 20000 + n)).collect();
        assert!(refusal(false, "localhost", 1, &back).is_some_and(|w| w.contains("open on this connection")));
        back.close();
        assert_eq!(back.count(), 0, "the client left");
    }
}
