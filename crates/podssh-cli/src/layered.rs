//! The client of a node's resumable layer, over the operator's leg of the
//! reverse road (T-153), for `podssh ssh node://NAME` and `podssh operator
//! NAME`. It sends nothing until the node's first byte: a node that greets
//! gets the layer, and a lost leg is then replaced by a new one, whose
//! handshake resumes the session where it was. A node with no layer gets the
//! bytes as they are, on one leg, as before; so does a session of
//! `--no-resume`, in the layer (T-612). Each leg after the first takes the
//! session's next token of one leg, where the node gave them (T-615).

use std::sync::{Arc, Mutex};
use std::time::Duration;

use podssh_relay::reverse::closes::resumes;
use podssh_relay::reverse::{legs, OperatorConfig, OperatorLimits, Outcome as LegOutcome, RelayClose};
use podssh_relay::session::client::{self, Found};
use podssh_relay::session::resume::{Next, Note};
use podssh_relay::session::{deadline, early, hearing, replay, End, Ended, Hearing, Settings, KEEP, SHELL_FEATURES};
use podssh_ssh::handshake::{Counted, Flow};
use podssh_ssh::keep::Offer;
use podssh_ssh::notice::Silence;
use podssh_ws::client::ConnectError;
use tokio::io::{AsyncRead, AsyncWrite, DuplexStream};
use tokio::task::JoinHandle;

use crate::relay_settings::Refusal;
#[path = "layered_begin.rs"]
mod begin;
#[path = "resume_roads.rs"]
pub(crate) mod roads;
pub use begin::Begin;
pub(crate) use begin::Early;

/// Each direction of the pipe between the layer and a leg.
const PIPE: usize = 256 * 1024;
/// How long a lost leg may take to say why it ended.
pub(crate) const LEG_WAIT: Duration = Duration::from_secs(5);

/// How long a leg of the layer waits, once the layer let it go, for the node
/// to end it: more than the far end's 30 s for a handshake (T-388).
const NODE_ENDS: Duration = Duration::from_secs(35);
/// How long before the pair's expiry the user hears of it: at the expiry
/// the relay ends each session of the pair (`1001 pair expired`), and no
/// resume can carry one on (T-155).
pub const EXPIRY_WARNING: Duration = Duration::from_secs(3600);

/// One line for the user: always, or only with `-v`.
pub enum Line {
    Always(String),
    Verbose(String),
}

/// How a session to a node ended.
pub struct Carried {
    /// What the layer says of a failure; `None` when the leg says more.
    pub why: Option<String>,
    /// How the last leg ended, if it did in time.
    pub leg: Option<LegOutcome>,
    /// What the end-to-end channel says of its failure (T-088): a refused
    /// key, a changed node key, a message that failed its check. It says
    /// more than the layer and the leg.
    pub channel: Option<(crate::exitmap::Fault, String)>,
    /// A link or channel was lost before the session ended. A definite leg error takes precedence.
    pub cut: Option<String>,
    /// A signal ended the session that the node took, and it did not end in
    /// the time after it (T-586): its `CLOSE` went, and no answer is waited
    /// for, as nobody reads its bytes any more.
    pub signalled: bool,
}

/// The deadlines of `--resume-deadline` (T-306): a node's, how long it keeps
/// a lost session; and a client's own, of `ssh` and `operator`, which only
/// shortens the far end's. A process runs one command, so one of each.
static FAR_DEADLINE: Mutex<Option<Duration>> = Mutex::new(None);
static OWN_DEADLINE: Mutex<Option<Duration>> = Mutex::new(None);
/// The shortest `--resume-deadline`: a silent link is found dead after
/// 30 s, and a resume needs the time after that.
pub const SHORTEST_DEADLINE: Duration = Duration::from_secs(60);

/// `no`: a client opens no spare link beside a silent one (T-305).
pub const SPARE_LINKS_ENV: &str = "PODSSH_SPARE_LINKS";
/// The replay buffer's capacity each way: 4 to 16 MiB (`replay::capacity`).
pub const CAPACITY_ENV: &str = "PODSSH_REPLAY_BUFFER";

/// The layer's settings on the pair's road, with the replay buffer of
/// `PODSSH_REPLAY_BUFFER` and the deadlines of `--resume-deadline`; a client
/// opens a spare link beside a silent one (T-305), unless
/// `PODSSH_SPARE_LINKS` is `no`, and resumes unless its command line gave
/// `--no-resume` (T-612). A link carries less than the relay holds for a
/// slow receiver (T-443): another road takes `off_the_pair`. A record carries
/// 8 KiB at most, the reverse road's frame (`reverse::CHUNK`, T-1119).
pub fn settings() -> Settings {
    let capacity = replay::capacity(std::env::var(CAPACITY_ENV).ok().as_deref());
    let defaults = Settings::default();
    let far = *lock(&FAR_DEADLINE);
    let own = *lock(&OWN_DEADLINE);
    let spare_links = !std::env::var(SPARE_LINKS_ENV).is_ok_and(|v| v.trim().eq_ignore_ascii_case("no"));
    Settings {
        replay_capacity: capacity,
        resume_deadline: far.unwrap_or(defaults.resume_deadline),
        client_deadline: own,
        spare_links,
        resumes: !crate::no_resume::asked(),
        chunk: podssh_relay::reverse::CHUNK,
        ..defaults.on_the_pair()
    }
}

/// The layer's settings on the iroh road, with its `features`: no spare
/// link. QUIC carries a session across a new address of the client by
/// itself, and a spare link there is a stream of the same connection, so
/// it can only add a resume: 3 resumes in 5 runs with spare links, none in
/// 5 with none (T-305). The pair's relay is not between the ends, nor its
/// bound (T-443): the DERP road takes these too.
pub fn iroh_settings(features: &'static [&'static str]) -> Settings {
    Settings { features, spare_links: false, ..settings().off_the_pair() }
}

/// A time of `--resume-deadline`: a whole number, then s, m, h or d (none
/// is seconds), from 1 minute to 72 h, the longest life of a pair.
pub fn parse_deadline(text: &str) -> Result<Duration, String> {
    let bad = || format!("--resume-deadline {text:?}: a whole number, then s, m, h or d, as 90s, 30m or 8h");
    let digits = text.bytes().take_while(u8::is_ascii_digit).count();
    let (number, unit) = text.split_at(digits);
    let scale: u64 = match unit {
        "" | "s" => 1,
        "m" => 60,
        "h" => 3600,
        "d" => 86_400,
        _ => return Err(bad()),
    };
    let seconds = number.parse::<u64>().ok().and_then(|n| n.checked_mul(scale)).ok_or_else(bad)?;
    let time = Duration::from_secs(seconds);
    if time < SHORTEST_DEADLINE || time > deadline::LONGEST {
        return Err(format!("--resume-deadline {text:?}: from 1 minute to 72 h, the longest life of a pair"));
    }
    Ok(time)
}

/// A node's `--resume-deadline`, for each road that it serves.
pub fn set_far_deadline(time: Duration) {
    *lock(&FAR_DEADLINE) = Some(time);
}

/// A client's own `--resume-deadline`, when the command line gives one.
pub fn own_deadline(text: Option<&str>) -> Result<(), Refusal> {
    if let Some(text) = text {
        *lock(&OWN_DEADLINE) = Some(parse_deadline(text).map_err(Refusal::usage)?);
    }
    Ok(())
}

/// The layer's settings of `podssh ssh`: those of [`settings`], with
/// `keep.v1` named too, so that a far end that keeps shells says so (T-158).
pub fn ssh_settings() -> Settings {
    Settings { features: SHELL_FEATURES, ..settings() }
}

/// What the far end that `found` names says of its shells, into `offer`:
/// it keeps them when both sides named `keep.v1` (T-158).
pub fn learn(found: &Found, offer: &Offer) {
    if let Found::Layer { features, .. } = found {
        if features.iter().any(|name| name == KEEP) {
            offer.set();
        }
    }
}

/// What `podssh ssh` shares with the layer: whether the far end keeps
/// shells (T-158), the far end's silence, for a notice (T-302), and what the
/// layer carries, for the line of a handshake that does not finish (T-588).
#[derive(Clone, Copy)]
pub struct Shell<'a> {
    pub offer: &'a Offer,
    pub silence: &'a Silence,
    pub flow: Option<&'a Arc<Flow>>,
}

/// The session of `client` tells `silence` how long the far end has been
/// silent while a question waits (T-302).
pub fn heard<L>(client: client::Client<L>, silence: &Silence) -> client::Client<L>
where
    L: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let shared = Arc::new(Hearing::default());
    let read = shared.clone();
    silence.attach(move || read.silent(tokio::time::Instant::now(), hearing::WAIT));
    client.with_hearing(shared)
}

/// Whether a line of the layer is left out: a loss or a resume, while the
/// window's title shows the notice of silence, which tells as much and
/// writes nothing into the screen (T-302).
pub fn folded(note: &Note, silence: Option<&Silence>) -> bool {
    matches!(note, Note::Lost { .. } | Note::Resumed { .. }) && silence.is_some_and(Silence::titled)
}

/// Carry `app` to the node: `link` is the pipe to `first`, a leg already
/// connected. Each lost leg is replaced, until the session ends or cannot
/// go on. `expires_ms`, the pair's expiry in milliseconds since the epoch,
/// gives a warning an hour before it. With `shell`, the client names
/// `keep.v1`, learns whether the far end keeps shells, and tells the far
/// end's silence for a notice (T-302).
pub async fn carry<A>(
    config: &OperatorConfig<'_>,
    link: impl Into<Begin>,
    first: JoinHandle<LegOutcome>,
    app: A,
    expires_ms: Option<i64>,
    say: &(dyn Fn(Line) + Sync),
    shell: Option<Shell<'_>>,
) -> Carried
where
    A: AsyncRead + AsyncWrite + Unpin + Send,
{
    carry_early(config, link, first, (app, Early::Held), expires_ms, say, shell).await
}

async fn carry_early<A>(
    config: &OperatorConfig<'_>,
    link: impl Into<Begin>,
    first: JoinHandle<LegOutcome>,
    (app, goes_early): (A, Early),
    expires_ms: Option<i64>,
    say: &(dyn Fn(Line) + Sync),
    shell: Option<Shell<'_>>,
) -> Carried
where
    A: AsyncRead + AsyncWrite + Unpin + Send,
{
    carriage::leg(&first);
    let legs = crate::leg_end::Legs::new(first);
    let layer =
        crate::relay_layer::pair_offer::of_legs(if shell.is_some() { ssh_settings() } else { settings() }, config);
    // A signal that the command took (T-586) ends the session: at once
    // before the node took it, else as the end of the application's bytes.
    let hangup = crate::hangup::taken();
    let mut app = early::Early::new(app);
    let begun = begin::begin(link.into(), goes_early, &mut app, layer);
    // On the heap: with the signal's wait around it, the future of the
    // session outgrew a worker thread's stack in a debug build (T-586).
    let Some(started) = crate::hangup::unless(hangup.as_ref(), Box::pin(begun)).await else {
        let why = "a signal ended the session before the node took it".to_string();
        return Carried { why: Some(why), leg: None, channel: None, cut: None, signalled: false };
    };
    let client = match started {
        Ok(client) => client,
        Err(e) => {
            return Carried {
                why: Some(podssh_ws::text::said(&e)),
                leg: last(&legs.active).await,
                channel: None,
                cut: None,
                signalled: false,
            }
        }
    };
    // The layer is up, a step of --ConnectTimeout (T-589).
    crate::connect_bound::layer_up();
    crate::moved::up();
    crate::no_resume::found_lines(client.found()).into_iter().for_each(|line| say(Line::Verbose(line)));
    // What the far end does with --no-resume (T-612).
    if let Some((always, line)) = crate::no_resume::heard(client.found()) {
        say(if always { Line::Always(line) } else { Line::Verbose(line) });
    }
    // How long the far end keeps the session after a loss (T-306).
    if let Some(kept) = client.established().and_then(|e| e.peer_deadline) {
        say(Line::Verbose(format!("the far end keeps the session {} after a loss", deadline::span(kept))));
    }
    let client = match shell {
        Some(shell) => {
            learn(client.found(), shell.offer);
            heard(client, shell.silence)
        }
        None => client,
    };
    let client = carriage::begins(client, &layer);
    let connect = |ended: &Ended| {
        // The layer uses Moving for a spare too.
        let moving = matches!(ended.end, End::Moving);
        let (slot, previous) = legs.opening(moving);
        async move { crate::relay_layer::pair_offer::same(next_leg(config, slot, previous).await, moving) }
    };
    let silence = shell.map(|shell| shell.silence);
    let note = |note: Note| {
        carriage::noted(&note);
        legs.note(&note);
        if !folded(&note, silence) {
            say(line_of(note));
        }
    };
    let app = crate::hangup::ending(app, hangup.as_ref());
    let session = Box::pin(crate::layered::roads::run(client, app, connect, note));
    let run = async move {
        tokio::pin!(session);
        tokio::select! {
            outcome = &mut session => outcome,
            () = warn_of_expiry(expires_ms, say) => session.await,
        }
    };
    let Some(outcome) = crate::hangup::bounded(hangup.as_ref(), Box::pin(run)).await else {
        return Carried { why: None, leg: None, channel: None, cut: None, signalled: true };
    };
    // A loss that --no-resume did not carry over (T-612); the leg says how.
    let loss = crate::no_resume::ended(&outcome);
    let signalled = hangup.as_ref().is_some_and(|signal| signal.has_come());
    // SSH reports the loss here. A stream command reports it when judging the leg.
    if let Some(line) = loss.as_ref().filter(|_| shell.is_some() && !signalled) {
        say(Line::Always(line.clone()));
    }
    Carried {
        why: why_ended(outcome),
        leg: last(&legs.active).await,
        channel: None,
        cut: loss.filter(|_| !signalled),
        signalled: false,
    }
}

/// [`carry`], with the end-to-end channel of T-088 around `app` (none with
/// `--no-e2e`): the channel's session runs beside the layer, and its
/// failure goes into [`Carried::channel`]. `pin_say` gets the line of a
/// node's key pinned at its first sight.
#[allow(clippy::too_many_arguments)]
pub async fn carry_through<A>(
    config: &OperatorConfig<'_>,
    link: impl Into<Begin>,
    first: JoinHandle<LegOutcome>,
    app: A,
    expires_ms: Option<i64>,
    say: &(dyn Fn(Line) + Sync),
    channel: Option<crate::channel::Operator>,
    pin_say: impl Fn(String) + Send + 'static,
) -> Carried
where
    A: crate::channel::Bytes + 'static,
{
    carry_keeping(config, link, first, app, expires_ms, say, channel, pin_say, None).await
}

/// [`carry_through`] for `podssh ssh`, which names `keep.v1`: `shell`
/// learns whether the far end keeps shells (T-158), and tells the far end's
/// silence (T-302).
#[allow(clippy::too_many_arguments)]
pub async fn carry_keeping<A>(
    config: &OperatorConfig<'_>,
    link: impl Into<Begin>,
    first: JoinHandle<LegOutcome>,
    app: A,
    expires_ms: Option<i64>,
    say: &(dyn Fn(Line) + Sync),
    channel: Option<crate::channel::Operator>,
    pin_say: impl Fn(String) + Send + 'static,
    shell: Option<Shell<'_>>,
) -> Carried
where
    A: crate::channel::Bytes + 'static,
{
    // The session's tokens of one leg (T-615): its channel takes the node's
    // seed of them, and each leg after the first takes the next.
    legs::during(async move {
        let me = channel.as_ref().map(|c| c.identity.clone());
        let yes = channel.as_ref().map(|c| c.yes.clone());
        let link = link.into();
        // A layer that started already took no first message.
        let ends = match link {
            Begin::Link(_) => crate::channel::early(app, channel, pin_say),
            Begin::Started(_) => crate::channel::late(app, channel, pin_say),
        };
        let crate::channel::Ends { stream, first: message, session, told } = ends;
        let stream = Counted::new(stream, shell.and_then(|shell| shell.flow).cloned());
        let Some(session) = session else {
            return carry(config, link, first, stream, expires_ms, say, shell).await;
        };
        // The channel's lines at -v: the handshake's once the node let this end in
        // (T-643), and each write that waited 20 s (T-780).
        let told = async move {
            let mut told = told;
            while let Some(line) = told.recv().await {
                say(Line::Verbose(line));
            }
        };
        let carrying = carry_early(config, link, first, (stream, Early::Channel(message)), expires_ms, say, shell);
        let (mut carried, outcome, ()) = tokio::join!(carrying, session, told);
        if let Err(e) = outcome {
            // A signal's end closes the channel early too: that end is the user's.
            let signalled = crate::hangup::taken().is_some_and(|hangup| hangup.has_come());
            if yes.is_some_and(|yes| yes.cut_by(&e)) && !signalled {
                carried.cut = Some(podssh_ws::text::said(&podssh_relay::e2e::Error::Cut));
            }
            carried.channel = crate::channel::judged(&e, me.as_deref());
        }
        carried
    })
    .await
}

pub(crate) use crate::layer_told::{line_of, unless_cut, why_ended};
use crate::ssh::transport::carriage;

/// How long to wait before the warning of a pair that expires at
/// `expires_ms`, at `now_ms`: none once the pair expired, as the relay then
/// says so itself.
pub fn expiry_wait(expires_ms: i64, now_ms: i64) -> Option<Duration> {
    let left = expires_ms.checked_sub(now_ms).filter(|left| *left > 0)?;
    let warning = EXPIRY_WARNING.as_millis() as i64;
    Some(Duration::from_millis(left.saturating_sub(warning).max(0) as u64))
}

/// One line an hour before the pair expires, or at once when less is left;
/// never, with no expiry or one that passed.
pub(crate) async fn warn_of_expiry(expires_ms: Option<i64>, say: &(dyn Fn(Line) + Sync)) {
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX));
    let Some(wait) = expires_ms.and_then(|expires| expiry_wait(expires, now_ms)) else {
        return std::future::pending().await;
    };
    tokio::time::sleep(wait).await;
    let left = expires_ms.unwrap_or(0).saturating_sub(now_ms).saturating_sub(wait.as_millis() as i64);
    say(Line::Always(format!(
        "the pair expires in {} min; the relay then ends this session, and a new pair (podssh relay pair) is \
         needed to go on, unless its owner renews it first (podssh relay pair --renew, on podssh relay serve)",
        (left.max(0) / 60_000).max(1)
    )));
}

pub(crate) fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// The last leg's end, once it has sent its Close and the relay answered.
pub(crate) async fn last(legs: &Mutex<Option<JoinHandle<LegOutcome>>>) -> Option<LegOutcome> {
    let handle = lock(legs).take()?;
    tokio::time::timeout(crate::leg_end::now(), handle).await.ok()?.ok()
}

/// A new leg in place of a lost one, unless the lost one ended with a close
/// that a new leg would only get again.
async fn next_leg(
    config: &OperatorConfig<'_>,
    legs: &Mutex<Option<JoinHandle<LegOutcome>>>,
    previous: Option<JoinHandle<LegOutcome>>,
) -> Next<client::Rewound<DuplexStream>> {
    if let Some(handle) = previous {
        if let Ok(Ok(outcome)) = tokio::time::timeout(LEG_WAIT, handle).await {
            if let Some(stop) = stops(&outcome) {
                return Next::Stop(stop);
            }
        }
    }
    let (link, leg_end) = tokio::io::duplex(PIPE);
    // A leg of the layer: the node ends it (T-388). It takes the session's
    // next token of one leg, where the node gave them (T-615).
    let config = OperatorConfig { limits: OperatorLimits { node_ends: Some(NODE_ENDS), ..config.limits }, ..*config };
    match legs::start(&config, leg_end).await {
        Ok(handle) => {
            carriage::leg(&handle);
            *lock(legs) = Some(handle);
            crate::layered::roads::greeted(link).await
        }
        Err(e) if is_final(&e) => Next::Stop(podssh_ws::text::said(&e)),
        Err(e) => Next::Retry(podssh_ws::text::said(&e)),
    }
}

/// A leg's end that a new leg would only repeat: a stopped or expired pair,
/// a fault of podssh's own bytes.
pub(crate) fn stops(outcome: &LegOutcome) -> Option<String> {
    let (code, reason) = match outcome {
        LegOutcome::Ended { code, reason } => (*code, reason.as_str()),
        LegOutcome::NeverReady { code: Some(code), reason } => (*code, reason.as_str()),
        LegOutcome::NeverReady { code: None, .. } | LegOutcome::LocalEnd => return None,
        // The node comes back.
        LegOutcome::Interrupted { .. } => return None,
    };
    let close = RelayClose { code, reason: reason.to_string(), clean: true };
    (!resumes(&close)).then(|| crate::pairs::session_end(code, reason))
}

/// A refusal or end that a new leg would only get again: the pair or its
/// token is no longer good, the relay reads another dialect (426, T-643),
/// its owner halted it until a resume (T-647), or a carrier's stream ended
/// for good (T-905).
pub(crate) fn is_final(e: &ConnectError) -> bool {
    match e {
        ConnectError::Refused { status: 401 | 403 | 404 | 410 | 426, .. } | ConnectError::Ended(_) => true,
        ConnectError::Refused { status: 503, body, .. } => podssh_relay::pair::halt::is_halt(body),
        _ => false,
    }
}

#[cfg(test)]
#[path = "layered_tests.rs"]
mod tests;
