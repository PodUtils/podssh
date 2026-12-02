//! The forwards of a gateway's client, a part of [`Gateway`]: each
//! `direct-tcpip` (`-L`, `-D`, `-W`) opened by the upstream from its own
//! host (T-836), and each `tcpip-forward` (`-R`) asked of the upstream with
//! the same address and port, its channels carried back by `remote.rs`
//! (T-1091).
//!
//! A request of `-R` waits for the upstream's answer inside the client's
//! loop, as a session's request does, within [`REPLY_LIMIT`]: russh answers
//! a global request with the handler's return alone.

use std::sync::Arc;

use russh::server::{ChannelOpenHandle, Msg, Session};
use russh::{Channel, ChannelOpenFailure};

use super::{printable, Gateway, Up, OPEN_LIMIT};
use crate::server::direct;
use crate::server::gateway::pump::{self, REPLY_LIMIT};
use crate::server::gateway::remote::{self, Down};

impl Gateway {
    /// A forward, opened by the upstream from its own host: the route's
    /// host is the one that the client reaches the private side through.
    #[allow(clippy::too_many_arguments)]
    pub(super) async fn direct(
        &mut self,
        channel: Channel<Msg>,
        host: &str,
        port: u32,
        from: &str,
        from_port: u32,
        reply: ChannelOpenHandle,
        session: &mut Session,
    ) {
        self.settle();
        let Some(up) = self.open() else {
            // A login that waits for its operator is told where to go.
            reply.reject(self.waiting_refusal().unwrap_or(ChannelOpenFailure::AdministrativelyProhibited)).await;
            return;
        };
        let port = match direct::check(self.settings.no_forwarding, host, port) {
            Ok(port) => port,
            Err(refusal) => {
                self.trail.forward_refused(&self.who, host, port, refusal.description());
                reply.reject(refusal).await;
                return;
            }
        };
        let Some(slot) = self.forwards.take() else {
            self.trail.forward_refused(&self.who, host, port.into(), direct::FULL);
            reply.reject(ChannelOpenFailure::ResourceShortage).await;
            return;
        };
        let mut mark = self.trail.forward(&self.who, host, port.into());
        let (handle, down) = (up.handle.clone(), session.handle());
        let (host, from) = (host.to_string(), from.to_string());
        let at = format!("{}:{}", up.route.host, up.route.port);
        tokio::spawn(async move {
            let _slot = slot;
            let opened = handle.channel_open_direct_tcpip(host.as_str(), port.into(), from, from_port);
            let why = match tokio::time::timeout(OPEN_LIMIT, opened).await {
                Ok(Ok(twin)) => {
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
                    pump::forward(channel, twin, down, tally).await;
                    return;
                }
                Ok(Err(e)) => format!("the upstream {at} did not open {host}:{port}: {}", podssh_ws::text::said(&e)),
                Err(_) => format!("the upstream {at} did not open {host}:{port} within {} s", OPEN_LIMIT.as_secs()),
            };
            if let Some(mark) = mark.as_mut() {
                mark.refused(&why);
            }
            reply.reject(direct::connect_failed(&why)).await;
        });
    }

    /// A `tcpip-forward` of the client: asked of the upstream with the same
    /// address and port. True, with `port` set to the port that the
    /// upstream bound, once the upstream granted it; false for a refusal
    /// here or there, which the client reads as "remote port forwarding
    /// failed".
    pub(super) async fn remote_forward(&mut self, address: &str, port: &mut u32, session: &mut Session) -> bool {
        self.settle();
        let asked = *port;
        let Some(up) = self.open().cloned() else {
            // No upstream yet: a login that waits cannot hold the request,
            // as russh answers it before the session that would wait.
            let why = match self.waiting_words() {
                Some(words) => format!("{words}; run the same command again once approved"),
                None => "this connection has no upstream".to_string(),
            };
            return self.refuse_remote(address, asked, &why, session);
        };
        if let Some(why) = remote::refusal(self.settings.no_forwarding, address, asked, &up.back) {
            return self.refuse_remote(address, asked, &why, session);
        }
        let down = Down {
            handle: session.handle(),
            who: self.who.clone(),
            marks: self.trail.marks(),
            slots: self.forwards.clone(),
        };
        // A port that the client named is held here before the upstream
        // binds it: a connection that comes there at once finds its forward.
        if asked != 0 {
            up.back.add(address, asked, down.clone());
        }
        let at = format!("{}:{}", up.route.host, up.route.port);
        match ask_upstream(&up, address, asked, &at).await {
            Ok(bound) => {
                if asked == 0 {
                    up.back.add(address, bound, down);
                }
                let shown = printable(address);
                self.settings.say(&format!("key {}: -R {shown}:{bound} bound at the upstream {at}", self.who));
                *port = bound;
                true
            }
            Err(why) => {
                if asked != 0 {
                    up.back.remove(address, asked);
                }
                self.refuse_remote(address, asked, &why, session)
            }
        }
    }

    /// A `cancel-tcpip-forward` of the client: sent to the upstream for a
    /// forward that it granted here, and none other. A forward whose
    /// cancel the upstream refused or did not answer stays counted.
    pub(super) async fn remote_cancel(&mut self, address: &str, port: u32) -> bool {
        self.settle();
        let Some(up) = self.open().cloned().filter(|up| up.back.has(address, port)) else {
            let shown = printable(address);
            self.settings.say(&format!("key {}: cancel of -R {shown}:{port} refused: no such forward here", self.who));
            return false;
        };
        let at = format!("{}:{}", up.route.host, up.route.port);
        let why = match tokio::time::timeout(REPLY_LIMIT, up.handle.cancel_tcpip_forward(address, port)).await {
            Ok(Ok(())) => {
                up.back.remove(address, port);
                self.settings.say(&format!("key {}: -R {}:{port} cancelled at {at}", self.who, printable(address)));
                return true;
            }
            Ok(Err(e)) => format!("the upstream {at} refused it: {}", podssh_ws::text::said(&e)),
            Err(_) => format!("the upstream {at} did not answer it within {} s", REPLY_LIMIT.as_secs()),
        };
        self.settings.say(&format!("key {}: cancel of -R {}:{port} failed: {why}", self.who, printable(address)));
        false
    }

    /// Refuse a request of `-R`: one line on serve's stderr, the audit
    /// log's refusal, and the same words to the client at `-v`.
    fn refuse_remote(&self, address: &str, port: u32, why: &str, session: &mut Session) -> bool {
        let shown = format!("-R {}:{port}", printable(address));
        self.settings.say(&format!("key {}: {shown} refused: {why}", self.who));
        self.trail.marks().remote_refused(&self.who, address, port, why);
        let _ = session.debug(true, &format!("podssh serve: {shown} refused: {why}"), "");
        false
    }
}

/// Ask `up` for the forward of `address` and `asked`: the port that it
/// bound, which the client may be told; else why not. A port bound that
/// the client cannot be told is let go there at once.
async fn ask_upstream(up: &Up, address: &str, asked: u32, at: &str) -> Result<u32, String> {
    let given = match tokio::time::timeout(REPLY_LIMIT, up.handle.tcpip_forward(address, asked)).await {
        Ok(Ok(given)) => given,
        Ok(Err(russh::Error::RequestDenied)) => {
            return Err(format!("the upstream {at} refused it (its AllowTcpForwarding or PermitListen)"));
        }
        Ok(Err(e)) => return Err(format!("the upstream {at} did not answer it: {}", podssh_ws::text::said(&e))),
        Err(_) => return Err(format!("the upstream {at} did not answer it within {} s", REPLY_LIMIT.as_secs())),
    };
    let fault = match remote::bound(asked, given) {
        // A port of a request of port 0 that a forward here holds already:
        // its channels could not be told apart.
        Ok(bound) if asked == 0 && up.back.has(address, bound) => {
            format!("the upstream bound port {bound}, which a forward here holds already")
        }
        Ok(bound) => return Ok(bound),
        Err(why) => why,
    };
    if given != 0 {
        // Its answer is no matter here, so it goes on a task.
        let (handle, address) = (up.handle.clone(), address.to_string());
        tokio::spawn(async move {
            let _ = tokio::time::timeout(REPLY_LIMIT, handle.cancel_tcpip_forward(address, given)).await;
        });
    }
    Err(fault)
}
