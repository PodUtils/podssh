//! The russh client handler: where the host key is checked, the server's
//! banner shown, its disconnect kept, each channel that it opens unasked
//! refused, and each channel's window paced (T-661). Everything else russh
//! handles itself.

use std::sync::{Arc, Mutex};

use russh::client::{ChannelOpenHandle, DisconnectReason, Handler, Msg, Session};
use russh::keys::PublicKeyOrCertificate;
use russh::{Channel, ChannelId, ChannelOpenFailure};

use crate::agent_forward::Forward;
use crate::hostkey::{Offer, Policy, Verdict};
use crate::log::Log;
use crate::options::Agent;

// The last SSH_MSG_DISCONNECT of a server, made safe, and why the last
// connection failed after its handshake, in words, are kept in the record
// of the session ([`crate::outcome`]): the process's, which runs one chain of
// connections, or each host's own in `podssh each`, so that a lost session
// never names another host's error (T-484). The handler runs in russh's own
// task, so each `Client` takes the record of the session that made it.

/// The last server's words of a disconnect, taken: a run of `-N` says them
/// once the connection ended (T-026).
pub fn take_last_disconnect() -> Option<String> {
    crate::outcome::take_said()
}

/// The last connection's error, taken: russh gives the error to the
/// handler alone, and a lost session names it (T-227: a write that made no
/// progress, a reset).
pub fn take_last_error() -> Option<String> {
    crate::outcome::take_broke()
}

/// Whether a server's words or an error are kept, untaken: russh tells the
/// handler after it closed the queue of requests, so an open can fail first
/// (T-464).
pub fn cause_kept() -> bool {
    crate::outcome::cause_kept()
}

pub struct Client {
    policy: Arc<Policy>,
    log: Arc<Log>,
    /// Why the host key was refused, for the error message: russh itself only
    /// reports "unknown server key".
    refusal: Arc<Mutex<Option<String>>>,
    /// The server's SSH_MSG_DISCONNECT, made safe for a terminal: russh keeps
    /// no reason, and the server's words name the cause of a drop.
    disconnect: Arc<Mutex<Option<String>>>,
    /// The forwards of `-R` that the server took: a `forwarded-tcpip`
    /// channel is accepted for these only.
    forwards: crate::remote::Table,
    /// The listeners of a warm connection: the destination's alone.
    listeners: Option<Arc<crate::warm::listeners::Listeners>>,
    /// The agent that this server may use (`-A`): an agent channel is
    /// accepted only when it is on, which it is for the destination alone.
    agent: Forward,
    /// The display that this server may use (`-X`, `-Y`): an `x11` channel
    /// is accepted only then, for the destination alone (T-037).
    x11: Option<crate::x11::Forward>,
    /// What the host key must meet before known_hosts is read:
    /// `RequiredRSASize` and `CASignatureAlgorithms` (T-505).
    limits: crate::algorithms::HostLimits,
    /// The handshake's record, where the host key's question is marked while
    /// it waits (T-588).
    record: crate::handshake::Record,
    /// The record of the session that made this client, where the server's
    /// last words and the connection's error go (T-484).
    here: crate::outcome::Here,
    /// Each channel's window, held while a key waits (T-661).
    pace: crate::pace::Pace,
    /// The algorithm policy that judges the server's KEXINIT at its host
    /// key, before any authentication (T-838): the destination's alone.
    judge: Option<Arc<crate::policy::Judge>>,
}

impl Client {
    pub fn new(policy: Policy, log: Arc<Log>) -> Self {
        Client {
            policy: Arc::new(policy),
            log,
            refusal: Arc::new(Mutex::new(None)),
            disconnect: Arc::new(Mutex::new(None)),
            forwards: Arc::new(Mutex::new(Vec::new())),
            listeners: None,
            agent: Forward::new(Agent::Off),
            x11: None,
            limits: crate::algorithms::HostLimits::default(),
            record: crate::handshake::Record::default(),
            here: crate::outcome::here(),
            pace: crate::pace::Pace::default(),
            judge: None,
        }
    }

    /// Judge the server's KEXINIT by `judge` before its host key is checked
    /// (T-838).
    pub fn judging(mut self, judge: Option<Arc<crate::policy::Judge>>) -> Self {
        self.judge = judge;
        self
    }

    /// Pace each channel's window as `pace` says (T-661): a hop's, or the
    /// destination's, under its road's cap.
    pub fn pacing(mut self, pace: crate::pace::Pace) -> Self {
        self.pace = pace;
        self
    }

    /// Mark the host key's question on `record`, the handshake's (T-588).
    pub fn recording(mut self, record: crate::handshake::Record) -> Self {
        self.record = record;
        self
    }

    /// Hold the host key to the lists of `algorithms` (T-505): the hop's own.
    pub fn limiting(mut self, algorithms: &crate::algorithms::Algorithms) -> Self {
        self.limits = crate::algorithms::HostLimits::of(algorithms);
        self
    }

    /// Let this server use `agent` (T-036): the destination's, with `-A`.
    pub fn forwarding_agent(mut self, agent: Agent) -> Self {
        self.agent = Forward::new(agent);
        self
    }

    /// The agent's forward, whose clones share the binding that the
    /// handshake's end gives (T-279).
    pub fn agent_forward(&self) -> Forward {
        self.agent.clone()
    }

    /// Let this server open X11 channels to `x11` (T-037): the destination's,
    /// with `-X` or `-Y`.
    pub fn forwarding_x11(mut self, x11: Option<crate::x11::Forward>) -> Self {
        self.x11 = x11;
        self
    }

    /// Give the connections that `listeners` asked the server for to them.
    pub fn listening(mut self, listeners: Option<Arc<crate::warm::listeners::Listeners>>) -> Self {
        self.listeners = listeners;
        self
    }

    /// A handle on the forwards that the server took, to fill after the login.
    pub fn forwards(&self) -> crate::remote::Table {
        self.forwards.clone()
    }

    /// A handle on the server's disconnect, to read after a drop.
    pub fn disconnect(&self) -> Arc<Mutex<Option<String>>> {
        self.disconnect.clone()
    }

    /// A handle on the refusal message, to read after the handshake fails.
    pub fn refusal(&self) -> Arc<Mutex<Option<String>>> {
        self.refusal.clone()
    }

    /// The one place that refuses a channel that the server opens and podssh
    /// did not ask for, as OpenSSH refuses it; russh would accept it, and read
    /// and drop its data with no end. -R, -A and -X (T-035, T-036, T-037)
    /// accept their own channels before this, only for their own requests.
    /// Each reads an accepted channel at once or closes it: a channel kept
    /// unread stops its own data, and the whole session once 100 messages that
    /// are no data wait in it.
    async fn unasked(&self, kind: &str, reply: ChannelOpenHandle) {
        match kind {
            "auth-agent@openssh.com" => {
                self.log.warning("Warning: the server tried agent forwarding, which podssh did not ask for; refused.")
            }
            "x11" => {
                self.log.warning("Warning: the server tried X11 forwarding, which podssh did not ask for; refused.")
            }
            _ => self.log.verbose(&format!("refused a {kind} channel that the server opened unasked")),
        }
        reply.reject(ChannelOpenFailure::AdministrativelyProhibited).await;
    }
}

impl Handler for Client {
    type Error = russh::Error;

    async fn check_server_key(&mut self, key: &PublicKeyOrCertificate) -> Result<bool, Self::Error> {
        // The policy first: a server that it refuses gets no question of
        // its key, and a probe ends here (T-838).
        if let Some(judge) = &self.judge {
            if let Some(why) = judge.judge(crate::policy::observe(&self.record.offers(), key)) {
                *self.refusal.lock().unwrap_or_else(|e| e.into_inner()) = Some(why);
                return Ok(false);
            }
            // A pass: stdout is the session's, so the verdict goes to -v.
            if let crate::policy::Reading::Judged(verdict) = judge.reading() {
                self.log.verbose(&verdict.line());
            }
        }
        let mut policy = Policy::clone(&self.policy);
        if let Err(why) = policy.ask_program(Some(key)).await {
            *self.refusal.lock().unwrap_or_else(|e| e.into_inner()) = Some(why);
            return Ok(false);
        }
        // RequiredRSASize and CASignatureAlgorithms end the connection
        // before any question, as in OpenSSH (T-505).
        if let Some(why) = self.limits.refuses(key, || policy.entries(&policy.name), &policy.name) {
            *self.refusal.lock().unwrap_or_else(|e| e.into_inner()) = Some(why);
            return Ok(false);
        }
        // A host certificate is checked against the `@cert-authority` lines,
        // and as its plain key when no line names its CA, as OpenSSH falls
        // back (T-027).
        let offer = match key {
            PublicKeyOrCertificate::Certificate(cert) => Offer::Certificate(Box::new(cert.clone())),
            plain => Offer::Key(plain.public_key()),
        };
        let (log, record) = (self.log.clone(), self.record.clone());
        // The check may wait for the user; keep it off the runtime's thread so
        // the relay's keepalive frames are still read meanwhile. Its question
        // is marked on the handshake, whose limit leaves its time out.
        let check = move || crate::handshake::checking(&record, || policy.check_offer(&offer, &log));
        let verdict = tokio::task::spawn_blocking(check)
            .await
            .unwrap_or_else(|e| Verdict::Reject(format!("the host key check failed: {}", podssh_ws::text::said(&e))));
        match verdict {
            Verdict::Accept => Ok(true),
            Verdict::Reject(message) => {
                *self.refusal.lock().unwrap_or_else(|e| e.into_inner()) = Some(message);
                Ok(false)
            }
        }
    }

    async fn auth_banner(&mut self, banner: &str, _session: &mut Session) -> Result<(), Self::Error> {
        self.log.banner(&podssh_ws::text::multi_line(banner));
        Ok(())
    }

    // A refused request carries no reason on the wire; a server that has
    // one (podssh serve) sends it as a debug message to show (T-1234).
    async fn server_debug(&mut self, always_display: bool, message: &str) -> Result<(), Self::Error> {
        if let Some(listeners) = &self.listeners {
            listeners.server_said(message);
        }
        if let Some(text) = always_display.then(|| crate::refusal::clean(message)).flatten() {
            self.log.verbose(&format!("the server said: {text}"));
            crate::remote::debugged(&self.forwards, text);
        }
        Ok(())
    }

    async fn disconnected(&mut self, reason: DisconnectReason<Self::Error>) -> Result<(), Self::Error> {
        match reason {
            DisconnectReason::ReceivedDisconnect(info) => {
                let text = podssh_ws::text::one_line(&info.message);
                let said = if text.is_empty() {
                    format!("{:?}", info.reason_code)
                } else {
                    format!("{text} ({:?})", info.reason_code)
                };
                self.here.said(said.clone());
                *self.disconnect.lock().unwrap_or_else(|e| e.into_inner()) = Some(said);
                Ok(())
            }
            DisconnectReason::Error(e) => {
                self.here.broke(crate::run::describe(&e));
                Err(e)
            }
        }
    }

    async fn server_channel_open_forwarded_tcpip(
        &mut self,
        channel: Channel<Msg>,
        connected_address: &str,
        connected_port: u32,
        originator_address: &str,
        originator_port: u32,
        reply: ChannelOpenHandle,
        _session: &mut Session,
    ) -> Result<(), Self::Error> {
        match crate::remote::find(&self.forwards, connected_address, connected_port) {
            // Asked for: joined at once, as a channel is read or closed.
            Some(forward) => {
                reply.accept().await;
                tokio::spawn(crate::remote::join(channel, forward, self.log.clone()));
            }
            None => {
                let (at, from) = ((connected_address, connected_port), (originator_address, originator_port));
                let left = match &self.listeners {
                    Some(listeners) => listeners.arrived(channel, at, from, reply),
                    None => Some(reply),
                };
                if let Some(reply) = left {
                    self.unasked("forwarded-tcpip", reply).await;
                }
            }
        }
        Ok(())
    }

    async fn server_channel_open_forwarded_streamlocal(
        &mut self,
        channel: Channel<Msg>,
        socket_path: &str,
        reply: ChannelOpenHandle,
        _session: &mut Session,
    ) -> Result<(), Self::Error> {
        // A path that podssh asked the server to listen on (T-365), as a
        // port of `forwarded-tcpip`.
        match crate::remote::find_path(&self.forwards, socket_path) {
            Some(forward) => {
                reply.accept().await;
                tokio::spawn(crate::remote::join(channel, forward, self.log.clone()));
            }
            None => {
                let left = match &self.listeners {
                    Some(listeners) => listeners.arrived_path(channel, socket_path, reply),
                    None => Some(reply),
                };
                if let Some(reply) = left {
                    self.unasked("forwarded-streamlocal@openssh.com", reply).await;
                }
            }
        }
        Ok(())
    }

    async fn server_channel_open_agent_forward(
        &mut self,
        channel: Channel<Msg>,
        reply: ChannelOpenHandle,
        _session: &mut Session,
    ) -> Result<(), Self::Error> {
        if self.agent.is_on() {
            crate::agent_forward::join(self.agent.clone(), channel, reply, self.log.clone());
        } else {
            self.unasked("auth-agent@openssh.com", reply).await;
        }
        Ok(())
    }

    async fn server_channel_open_session(
        &mut self,
        _channel: Channel<Msg>,
        reply: ChannelOpenHandle,
        _session: &mut Session,
    ) -> Result<(), Self::Error> {
        self.unasked("session", reply).await;
        Ok(())
    }

    async fn server_channel_open_direct_tcpip(
        &mut self,
        _channel: Channel<Msg>,
        _host_to_connect: &str,
        _port_to_connect: u32,
        _originator_address: &str,
        _originator_port: u32,
        reply: ChannelOpenHandle,
        _session: &mut Session,
    ) -> Result<(), Self::Error> {
        self.unasked("direct-tcpip", reply).await;
        Ok(())
    }

    async fn server_channel_open_direct_streamlocal(
        &mut self,
        _channel: Channel<Msg>,
        _socket_path: &str,
        reply: ChannelOpenHandle,
        _session: &mut Session,
    ) -> Result<(), Self::Error> {
        self.unasked("direct-streamlocal@openssh.com", reply).await;
        Ok(())
    }

    async fn server_channel_open_x11(
        &mut self,
        channel: Channel<Msg>,
        _originator_address: &str,
        _originator_port: u32,
        reply: ChannelOpenHandle,
        _session: &mut Session,
    ) -> Result<(), Self::Error> {
        match &self.x11 {
            Some(x11) => crate::x11::join(x11.clone(), channel, reply, self.log.clone()),
            None => self.unasked("x11", reply).await,
        }
        Ok(())
    }

    // The window of each channel (T-661): russh hands over the bytes as they
    // come, and as they are read it asks for the target and for the room left
    // under which it adjusts, then tells of the adjust that went out
    // (podssh's patches of russh, T-670).

    /// The host's first names, for the next login's guess (T-752).
    async fn kex_done(
        &mut self,
        _shared_secret: Option<&[u8]>,
        names: &russh::Names,
        _session: &mut russh::client::Session,
    ) -> Result<(), Self::Error> {
        let (kex, key) = &names.peer_first;
        crate::kex_first::named(&crate::kex_first::host_id(&self.policy.name), kex, key);
        Ok(())
    }

    fn window_target(&mut self, channel: ChannelId, _window: u32) -> u32 {
        self.pace.target(u32::from(channel), std::time::Instant::now())
    }

    fn window_low(&mut self, _channel: ChannelId, target: u32) -> u32 {
        self.pace.low(target, std::time::Instant::now())
    }

    fn window_granted(&mut self, channel: ChannelId, more: u32) {
        self.pace.granted(u32::from(channel), more, std::time::Instant::now());
    }

    async fn data(&mut self, channel: ChannelId, data: &[u8], _session: &mut Session) -> Result<(), Self::Error> {
        self.pace.received(u32::from(channel), data.len(), std::time::Instant::now());
        Ok(())
    }

    async fn extended_data(
        &mut self,
        channel: ChannelId,
        _ext: u32,
        data: &[u8],
        _session: &mut Session,
    ) -> Result<(), Self::Error> {
        self.pace.received(u32::from(channel), data.len(), std::time::Instant::now());
        Ok(())
    }

    async fn channel_close(&mut self, channel: ChannelId, _session: &mut Session) -> Result<(), Self::Error> {
        self.pace.closed(u32::from(channel));
        Ok(())
    }
}

#[cfg(test)]
#[path = "handler_tests.rs"]
mod tests;
