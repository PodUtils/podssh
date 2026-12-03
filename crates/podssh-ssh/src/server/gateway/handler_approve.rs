//! The login of an approval gateway (T-1087), and the session channels of
//! a login that waits for its operator: a part of [`Gateway`], which the
//! handler calls where no route table is.
//!
//! - An offered key is taken for its signature; once it signed, the service
//!   is asked (`login`). `granted` logs in upstream at once; `pending` lets
//!   the client in with no upstream; anything else refuses, and the client
//!   may try its next key. At most [`MOST_ASKS`] asks for a connection.
//! - A login with no key, by keyboard-interactive, is asked of the service
//!   once; a `pending` answer is told in the instruction with no prompt, and
//!   the client's empty answer is held while the service waits. Its outcome
//!   is told the same way, and a refusal leaves `publickey` alone. It is
//!   never asked after a key signed: a refused key does not become a
//!   request with no key.

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::Arc;

use russh::keys::PublicKey;
use russh::server::{Auth, ChannelOpenHandle, Msg, Session};
use russh::{Channel, ChannelId, ChannelOpenFailure, MethodKind, MethodSet, Pty};
use tokio::time::Instant;

use super::{printable, Gateway, METHOD};
use crate::server::audit::{Decisions, Trail, Verdict};
use crate::server::direct;
use crate::server::gateway::approve::held::{self, Begin, Held, Phase, PtyAsk, Shared, Start, Waiter};
use crate::server::gateway::approve::service::{self, Refusal, Waited};
use crate::server::gateway::approve::{Approval, Arrival, Decision, Grant, Pending, MOST_ASKS};
use crate::server::gateway::upstream;

/// The method of a login with no key in the audit log.
const KEYLESS: &str = "keyboard-interactive,gateway";

/// The most env requests held for one channel.
const MOST_ENV: usize = 64;

/// Where a login with no key is.
enum Keyless {
    /// Not asked.
    No,
    /// Its URL was told; the client's answer is held.
    Told(Pending, Option<String>),
    /// Its outcome was told; the next answer is refused.
    Done,
}

/// The approval service's state of one connection.
pub(super) struct Approving {
    approval: Arc<Approval>,
    arrival: Arrival,
    asked: usize,
    /// A key signed: no login with no key after it.
    keyed: bool,
    keyless: Keyless,
    /// What the client is told by a banner before the next step's answer:
    /// OpenSSH 9.6 shows a keyboard-interactive instruction at `-v` alone
    /// (T-1098).
    banner: Option<String>,
    /// The pending login that was let in, and its waiter.
    waiter: Option<(Waiter, Pending)>,
    shared: Arc<Shared>,
    held: HashMap<ChannelId, Held>,
    decisions: Decisions,
}

impl Approving {
    pub(super) fn new(approval: Arc<Approval>, arrival: Arrival, trail: &Trail) -> Approving {
        Approving {
            approval,
            arrival,
            asked: 0,
            keyed: false,
            keyless: Keyless::No,
            banner: None,
            waiter: None,
            shared: Arc::default(),
            held: HashMap::new(),
            decisions: trail.decisions(),
        }
    }

    /// The banner that waits for the next answer, once (T-1098).
    pub(super) fn take_banner(&mut self) -> Option<String> {
        self.banner.take()
    }

    /// End each task of the connection: the waiter, each channel's wait.
    pub(super) fn end(&self) {
        self.shared.end();
    }

    /// The fields of a decision's line.
    fn line(&self, decision: &str, user: &str, who: &str, target: Option<&str>, more: &[(&str, Option<&str>)]) {
        let client = self.arrival.client.map(|ip| ip.to_canonical().to_string());
        let mut pairs = vec![
            ("user", Some(user)),
            ("key", Some(who)),
            ("target", target),
            ("lane", Some(self.arrival.lane.word())),
            ("client", client.as_deref()),
        ];
        pairs.extend_from_slice(more);
        self.decisions.line(decision, &pairs);
    }
}

/// What a decision of the service makes of a login.
enum Asked {
    Grant(Box<Grant>),
    Pending(Pending),
    Refused(String),
}

impl Gateway {
    /// The upstream that a waiter logged in to, once granted.
    pub(super) fn settle(&mut self) {
        if self.up.is_none()
            && let Some(up) = self.approving.as_ref().and_then(|a| a.shared.ready())
        {
            self.up = Some(up);
        }
    }

    /// Whether this login waits for its operator.
    pub(super) fn waiting(&self) -> bool {
        self.approving.as_ref().is_some_and(|a| a.waiter.is_some())
    }

    pub(super) fn held_count(&self) -> usize {
        self.approving.as_ref().map_or(0, |a| a.held.len())
    }

    pub(super) fn is_held(&self, channel: ChannelId) -> bool {
        self.approving.as_ref().is_some_and(|a| a.held.contains_key(&channel))
    }

    pub(super) fn forget_held(&mut self, channel: ChannelId) {
        if let Some(a) = self.approving.as_mut() {
            a.held.remove(&channel);
        }
    }

    /// A `direct-tcpip` of a login that waits: refused with the URL.
    pub(super) fn waiting_refusal(&self) -> Option<ChannelOpenFailure> {
        self.waiting_words().map(|words| direct::prohibited(&words))
    }

    /// Where a login that waits is told to go: the URL and the code. A
    /// forward of `-R` while it waits is refused with them (T-1091).
    pub(super) fn waiting_words(&self) -> Option<String> {
        let (_, pending) = self.approving.as_ref()?.waiter.as_ref()?;
        Some(format!("waiting for the operator's approval at {} (code {})", pending.url, pending.code))
    }

    /// A session channel of a login that waits, opened here.
    pub(super) async fn open_held(
        &mut self,
        channel: Channel<Msg>,
        reply: ChannelOpenHandle,
        room: bool,
    ) -> Result<(), russh::Error> {
        let serving = self.control.stage() == crate::server::stop::Stage::Serving && self.conn.ended().is_none();
        let Some(a) = self.approving.as_mut().filter(|_| room && serving) else {
            reply.reject(ChannelOpenFailure::AdministrativelyProhibited).await;
            return Ok(());
        };
        let id = channel.id();
        let mut held = Held::default();
        held.channel = Some(channel);
        a.held.insert(id, held);
        reply.accept().await;
        Ok(())
    }

    /// The held channel that has not started, where `channel` is one.
    fn unstarted(&mut self, channel: ChannelId) -> Option<&mut Held> {
        self.approving.as_mut()?.held.get_mut(&channel)
    }

    /// Hold a pty request; None where the channel is not held, false for a
    /// second one or one after the start.
    pub(super) fn hold_pty(
        &mut self,
        channel: ChannelId,
        term: &str,
        size: (u32, u32, u32, u32),
        modes: &[(Pty, u32)],
    ) -> Option<bool> {
        let held = self.unstarted(channel)?;
        if held.channel.is_none() || held.pty.is_some() {
            return Some(false);
        }
        held.pty = Some(PtyAsk { term: term.chars().take(64).collect(), size, modes: modes.to_vec() });
        Some(true)
    }

    /// A window change before the start moves the pty that is held; after
    /// it, the channel's task and its pump carry it.
    pub(super) fn resize_held(&mut self, channel: ChannelId, size: (u32, u32, u32, u32)) {
        if let Some(held) = self.unstarted(channel).filter(|h| h.channel.is_some())
            && let Some(pty) = held.pty.as_mut()
        {
            pty.size = size;
        }
    }

    /// Hold an env request that `--accept-env` let in.
    pub(super) fn hold_env(&mut self, channel: ChannelId, name: &str, value: &str) -> Option<bool> {
        let held = self.unstarted(channel)?;
        if held.channel.is_none() || held.env.len() >= MOST_ENV {
            return Some(false);
        }
        held.env.push((name.to_string(), value.to_string()));
        Some(true)
    }

    /// The start of a held channel: answered yes, and its task says the URL
    /// and waits (`held.rs`).
    pub(super) fn start_held(
        &mut self,
        channel: ChannelId,
        begin: Begin,
        session: &mut Session,
    ) -> Result<(), russh::Error> {
        let handle = session.handle();
        let Some(a) = self.approving.as_mut() else { return session.channel_failure(channel) };
        let (Some((waiter, pending)), Some(held)) = (a.waiter.as_ref(), a.held.get_mut(&channel)) else {
            return session.channel_failure(channel);
        };
        let Some(down) = held.channel.take() else { return session.channel_failure(channel) };
        let hold = if held.pty.is_some() { a.approval.hold_pty } else { a.approval.hold };
        let (ready, over) = match &*a.shared.phase.borrow() {
            Phase::Ready(_) => (true, false),
            Phase::Over(_) => (false, true),
            _ => (false, false),
        };
        let mut message = Vec::new();
        if !ready && !over {
            let (label, target) = (&a.approval.label, waiter.target.as_deref());
            message = service::message(label, pending, Some(&waiter.who), target, hold);
            waiter.begin(Instant::now() + hold);
        }
        let start = Start {
            down,
            handle,
            pty: held.pty.clone(),
            env: std::mem::take(&mut held.env),
            begin,
            hold,
            message,
            label: a.approval.label.clone(),
            phase: a.shared.phase.subscribe(),
        };
        held.task = Some(tokio::spawn(held::run(start)).abort_handle());
        session.channel_success(channel)
    }

    /// An offered key, taken for its signature while asks remain.
    pub(super) fn approve_offered(&self) -> Auth {
        match self.approving.as_ref() {
            Some(a) if a.asked < MOST_ASKS && a.waiter.is_none() => Auth::Accept,
            _ => Auth::reject(),
        }
    }

    /// Ask the service for a login of `user`, with `key` or none.
    async fn ask(&mut self, user: &str, key: Option<&PublicKey>, who: &str) -> Asked {
        let Some(a) = self.approving.as_mut() else { return Asked::Refused("no approval service".into()) };
        a.asked += 1;
        let target = a.arrival.target(user).map(str::to_string);
        let body = service::login_body(target.as_deref(), user, &a.arrival, key);
        let decided = service::login(&*a.approval.service, &body).await;
        let a = self.approving.as_ref().expect("asked above");
        let (decision, why) = match &decided {
            Ok(decision) => (decision.word(), None),
            Err(why) => ("failed", Some(why.as_str())),
        };
        let code = match &decided {
            Ok(Decision::Pending(pending)) => Some(pending.code.as_str()),
            _ => None,
        };
        a.line(decision, user, who, target.as_deref(), &[("code", code), ("why", why)]);
        match decided {
            Ok(Decision::Granted(grant)) => Asked::Grant(grant),
            Ok(Decision::Pending(pending)) => Asked::Pending(pending),
            Ok(other) => {
                let why = match &other {
                    Decision::Denied(w) | Decision::Unknown(w) | Decision::Expired(w) => w.clone(),
                    _ => String::new(),
                };
                Asked::Refused(format!(
                    "the approval service said {}{}",
                    other.word(),
                    if why.is_empty() { String::new() } else { format!(": {why}") }
                ))
            }
            Err(why) => Asked::Refused(format!("the approval service failed: {why}")),
        }
    }

    /// Log in at a grant's upstream; `Err` is why not.
    async fn granted(&mut self, grant: &Grant, user: &str, who: String, method: &str) -> Result<Auth, String> {
        let a = self.approving.as_ref().ok_or("no approval service")?;
        let route = Arc::new(grant.route(&a.approval)?);
        let up = upstream::log_in(&route, user, &who).await.map_err(|why| format!("route {}: {why}", route.pattern))?;
        Ok(self.land(up, route, user, who, method))
    }

    /// A key that signed: the service decides.
    pub(super) async fn approve_signed(&mut self, user: &str, key: &PublicKey, who: String) -> Auth {
        let Some(a) = self.approving.as_mut() else { return Auth::reject() };
        a.keyed = true;
        if a.asked >= MOST_ASKS || a.waiter.is_some() {
            return self.refuse(user, &who, "no more asks of the approval service on this connection");
        }
        match self.ask(user, Some(key), &who).await {
            Asked::Grant(grant) => match self.granted(&grant, user, who.clone(), METHOD).await {
                Ok(auth) => auth,
                Err(why) => self.refuse(user, &who, &why),
            },
            Asked::Pending(pending) => self.let_in_pending(user, who, pending),
            Asked::Refused(why) => self.refuse(user, &who, &why),
        }
    }

    /// A pending login: in, with no upstream, until its operator decides.
    fn let_in_pending(&mut self, user: &str, who: String, pending: Pending) -> Auth {
        let Some(a) = self.approving.as_mut() else { return Auth::reject() };
        let target = a.arrival.target(user).map(str::to_string);
        let waiter = Waiter {
            approval: a.approval.clone(),
            shared: a.shared.clone(),
            request: pending.request.clone(),
            user: user.to_string(),
            who: who.clone(),
            target: target.clone(),
            conn: self.conn.clone(),
            settings: self.settings.clone(),
            decisions: a.decisions.clone(),
        };
        let why = format!("waits for the operator's approval (code {})", pending.code);
        a.waiter = Some((waiter, pending));
        let on = target.unwrap_or_else(|| "the machine that the operator picks".into());
        self.settings.say(&format!("key {who}: let in as {} for {on}; it {why}", printable(user)));
        self.trail.auth(Verdict::Partial, user, Some(&who), METHOD, Some(&why));
        self.who = who;
        self.conn.accept();
        Auth::Accept
    }

    /// A login with no key: asked, then held while the service waits.
    pub(super) async fn approve_keyless(&mut self, user: &str, answered: bool) -> Auth {
        let keys_only = Auth::Reject {
            proceed_with_methods: Some(MethodSet::from(&[MethodKind::PublicKey][..])),
            partial_success: false,
        };
        let ended = self.conn.ended().is_some();
        let Some(a) = self.approving.as_mut() else { return Auth::reject() };
        let state = std::mem::replace(&mut a.keyless, Keyless::Done);
        let fresh = !ended && !a.keyed && a.asked < MOST_ASKS && a.waiter.is_none();
        match (state, answered) {
            (Keyless::No, false) if fresh => {}
            (Keyless::Told(pending, target), true) if !ended => return self.hold_keyless(user, pending, target).await,
            _ => {
                self.refuse_by(user, "none", "a login with no key is asked once, and never after a key", KEYLESS);
                return keys_only;
            }
        }
        match self.ask(user, None, "none").await {
            Asked::Grant(grant) => match self.granted(&grant, user, "none".into(), KEYLESS).await {
                Ok(auth) => auth,
                Err(why) => {
                    self.refuse_by(user, "none", &why, KEYLESS);
                    keys_only
                }
            },
            Asked::Pending(pending) => {
                let Some(a) = self.approving.as_mut() else { return keys_only };
                let target = a.arrival.target(user).map(str::to_string);
                let text = service::message(&a.approval.label, &pending, None, target.as_deref(), a.approval.hold_pty);
                a.keyless = Keyless::Told(pending, target);
                a.banner = Some(format!("{}\n", text.join("\n")));
                self.trail.auth(Verdict::Partial, user, None, KEYLESS, Some("waits for the operator's approval"));
                told(text.join("\n"))
            }
            Asked::Refused(why) => {
                self.refuse_by(user, "none", &why, KEYLESS);
                keys_only
            }
        }
    }

    /// The client saw the URL: wait for the operator up to the long hold,
    /// then tell the outcome.
    async fn hold_keyless(&mut self, user: &str, pending: Pending, target: Option<String>) -> Auth {
        let Some(a) = self.approving.as_ref() else { return Auth::reject() };
        let (approval, label) = (a.approval.clone(), a.approval.label.clone());
        let until = Instant::now() + approval.hold_pty;
        let waited = service::wait(&*approval.service, &pending.request, &|| until).await;
        let (word, why) = match &waited {
            Ok(Waited::Decided(decided)) => (decided.word(), None),
            Ok(Waited::Held) => ("held", None),
            Err(why) => ("failed", Some(why.as_str())),
        };
        a.line(word, user, "none", target.as_deref(), &[("code", Some(&pending.code)), ("why", why)]);
        let refusal = match waited {
            Ok(Waited::Decided(Decision::Granted(grant))) => {
                match self.granted(&grant, user, "none".into(), KEYLESS).await {
                    Ok(auth) => return auth,
                    Err(why) => {
                        self.settings.say(&format!("key none: approved, and refused: {why}"));
                        Refusal::Upstream
                    }
                }
            }
            Ok(Waited::Decided(decided)) => Refusal::of(&decided).unwrap_or(Refusal::Failed),
            Ok(Waited::Held) => Refusal::Held(approval.hold_pty),
            Err(_) => Refusal::Failed,
        };
        let line = service::refused(&label, &refusal);
        self.refuse_by(user, "none", &line, KEYLESS);
        if let Some(a) = self.approving.as_mut() {
            a.banner = Some(format!("{line}\n"));
        }
        told(line)
    }
}

/// An instruction with no prompt: OpenSSH shows it, and answers at once.
fn told(text: String) -> Auth {
    Auth::Partial { name: Cow::Borrowed(""), instructions: Cow::Owned(text), prompts: Cow::Borrowed(&[]) }
}
