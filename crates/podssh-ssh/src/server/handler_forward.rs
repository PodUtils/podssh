//! The handler's answer to a direct-tcpip channel (T-109), and to a
//! `tcpip-forward` (T-123, whose table is `remote_forward.rs`), apart from
//! `handler.rs` so that each file stays short. Each direct-tcpip open,
//! refusal and end is said in the audit log (T-116); a guest's vsock is
//! `direct_guest.rs` (T-1085).

use russh::server::{ChannelOpenHandle, Msg, Session};
use russh::{Channel, ChannelOpenFailure};

use super::super::{direct, direct_guest};
use super::Served;

impl Served {
    /// A TCP connection from this host: checked here, dialed on a task of
    /// its own, so the answer to the open comes with the dial's.
    pub(super) async fn direct_tcpip(
        &mut self,
        channel: Channel<Msg>,
        host: &str,
        port: u32,
        reply: ChannelOpenHandle,
        session: &mut Session,
    ) -> Result<(), russh::Error> {
        let port = match direct::check(self.settings.no_forwarding, host, port) {
            Ok(port) => port,
            Err(refusal) => {
                self.trail.forward_refused(&self.who, host, port, refusal.description());
                reply.reject(refusal).await;
                return Ok(());
            }
        };
        // The key's own limits (no-port-forwarding, permitopen=).
        let refused = match self.rules() {
            Ok(rules) => rules.forward_refusal(host, port),
            Err(why) => Some(why),
        };
        if let Some(why) = refused {
            self.settings.say(&format!("key {}: refused: {why}", self.who));
            self.trail.forward_refused(&self.who, host, port.into(), &why);
            reply.reject(direct::prohibited(&why)).await;
            return Ok(());
        }
        // A guest of this host (T-1085): its vsock, where serve allows it.
        let guest = match direct_guest::gate(self.settings.allow_vsock, host) {
            None => None,
            Some(Ok(cid)) => Some(cid),
            Some(Err(refusal)) => {
                self.trail.forward_refused(&self.who, host, port.into(), refusal.description());
                reply.reject(refusal).await;
                return Ok(());
            }
        };
        let Some(slot) = self.forwards.take() else {
            self.trail.forward_refused(&self.who, host, port.into(), direct::FULL);
            reply.reject(ChannelOpenFailure::ResourceShortage).await;
            return Ok(());
        };
        let mark = self.trail.forward(&self.who, host, port.into());
        match guest {
            Some(cid) => direct_guest::open(channel, host.to_string(), cid, port, reply, slot, session.handle(), mark),
            None => direct::open(channel, host.to_string(), port, reply, slot, session.handle(), mark),
        }
        Ok(())
    }

    /// A stock `ssh -R` (T-123): published with no bind where the settings
    /// give a way, else refused. The client hears its name at once by
    /// `SSH_MSG_DEBUG`, and on the stderr of its next session.
    pub(super) async fn remote_forward(
        &mut self,
        address: &str,
        port: &mut u32,
        session: &mut Session,
    ) -> Result<bool, russh::Error> {
        let rules = self.rules();
        let told = self.remote.ask(&self.settings, rules, &self.who, address, port, session.handle()).await;
        let Some(line) = told else { return Ok(false) };
        // OpenSSH shows it at -v alone, as "Remote: ...": the session's
        // stderr is the line that a user sees.
        session.debug(true, line.trim_end(), "")?;
        Ok(true)
    }
}
