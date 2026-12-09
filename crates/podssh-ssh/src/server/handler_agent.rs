//! `auth-agent-req@openssh.com` on a session channel (T-1166): a client that
//! asks for agent forwarding gets, for its login shell on a pty, a socket
//! at `SSH_AUTH_SOCK` that relays to its agent (`agent_relay.rs`). The
//! request is taken before the shell's start only, and only where the key's
//! rules allow agent forwarding (`no-agent-forwarding`, a certificate
//! without `permit-agent-forwarding`). A command, or a shell with no pty,
//! takes the request too but gets no socket: it answers as sshd's does.

use russh::ChannelId;

use super::Served;

impl Served {
    /// Whether the request on `channel` is taken. The reason for a refusal
    /// goes to serve's log, not to the channel: the client's `-A` goes on.
    pub(super) fn agent_asked(&mut self, channel: ChannelId) -> bool {
        let allowed = match self.rules() {
            Ok(rules) => !rules.no_agent_forwarding,
            Err(_) => false,
        };
        match self.channels.get_mut(&channel) {
            Some(open) if allowed && !open.started() => {
                open.agent = true;
                true
            }
            _ => {
                self.settings.say(&format!("key {}: refused: agent forwarding", self.who));
                false
            }
        }
    }
}
