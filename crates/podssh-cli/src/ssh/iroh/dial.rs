//! The dial of `podssh ssh iroh:TICKET` (T-163): this client's key, an
//! endpoint set up as podssh's other roads, and SSH over a session of the
//! resumable layer, carried to a new link after each lost one. When the
//! ticket's relay does not reach the node, the node's record of pkarr names
//! where it is now (T-350). `podssh pipe iroh:` (T-175) sets up its dial the
//! same way (`prepare`).

use std::sync::Arc;
use std::time::Duration;

use iroh::RelayUrl;
use pod_iroh::keys::{self, Place};
use pod_iroh::{ticket, Dialer, Failure, Finder};
use podssh_relay::session::hearing::WAIT;
use podssh_relay::session::resume::Note;
use podssh_relay::session::{Hearing, OsEntropy};
use podssh_ssh::{Log, EXIT_FAILURE};
use podssh_ws::Trust;

use crate::layered::Line;
use crate::ssh::transport::carriage;

/// Each direction of the pipe between the SSH client and the layer.
const PIPE: usize = 256 * 1024;
/// How long the endpoint may take to close after the session.
const CLOSE_LIMIT: Duration = Duration::from_secs(3);

/// A dial, set up: the dialer, its endpoint, how the node is shown, this
/// client's key as its allowlist names it, and the two keys of the
/// end-to-end channel (T-088): this client's, and the one that the ticket
/// names.
pub(crate) struct Prepared {
    pub dialer: Dialer,
    pub endpoint: iroh::Endpoint,
    pub shown: String,
    pub fingerprint: String,
    pub identity: Arc<podssh_relay::identity::Identity>,
    pub node: podssh_relay::identity::PublicKey,
    /// The relays of the dial, the ticket's first: each is asked whether it
    /// takes this build's iroh when the road fails with no relay (T-348).
    pub relays: Vec<RelayUrl>,
}

/// Set up the dial of the node of the ticket `text`: this client's key,
/// the relays (the ticket's first), and the endpoint; else the line that
/// says why not.
pub(crate) async fn prepare(
    text: &str,
    key: Option<&str>,
    relays: &[String],
    trust: &Trust,
    log: &Arc<Log>,
) -> Result<Prepared, String> {
    let addr = ticket::parse(text)?;
    let shown = format!("{}{}", super::SCHEME, keys::name(&addr.id));
    crate::pairs::online().map_err(|refusal| format!("{shown}: {}", refusal.message))?;
    let place = match key {
        Some(file) => Place::File(file.into()),
        None => keys::client_place(),
    };
    let key = crate::iroh_way::load_key(&place, &mut OsEntropy)
        .map_err(|why| format!("{shown}: this client's key: {why}"))?;
    let fingerprint = keys::fingerprint(&key.public());
    let node = keys::identity_key(&addr.id);
    let kept = key.path.as_ref().map(|p| p.display().to_string()).unwrap_or_default();
    if key.made {
        log.info(&format!(
            "a new iroh key for this client, in {kept}: {fingerprint}; a node lets it in once its allowlist holds it"
        ));
    }
    log.verbose(&format!("this client's iroh key: {fingerprint} ({kept})"));
    // A key that an earlier run kept in another user's tree (T-593).
    if let Some(note) = key.path.as_deref().and_then(podssh_relay::cache::kept_note) {
        log.info(&format!("this client's iroh key: {note}"));
    }
    // The ticket's relays first: this client's home relay is then the
    // node's, when it answers (T-165).
    let mut list: Vec<RelayUrl> = addr.relay_urls().cloned().collect();
    let theirs = list.len();
    let ours: Vec<RelayUrl> = relays.iter().filter_map(|text| pod_iroh::relays::parse_url(text).ok()).collect();
    for relay in &ours {
        if !list.contains(relay) {
            list.push(relay.clone());
        }
    }
    // The server of the node's record: n0's for n0's relays, else the
    // variable's (T-350).
    let record = crate::iroh_way::pkarr_server(&ours).map_err(|why| format!("{shown}: {why}"))?;
    let way = crate::iroh_way::way();
    let (home, missed) = pod_iroh::relays::home(&list, trust, &way).await;
    for why in &missed {
        log.verbose(&format!("{shown}: an iroh relay did not answer: {why}"));
    }
    let mut options = crate::iroh_way::options().map_err(|why| format!("{shown}: {why}"))?;
    options.relays = home;
    options.trust = trust.clone();
    options.secret = Some(key.secret.clone());
    let opened =
        pod_iroh::endpoint::open(&options).await.map_err(|e| format!("{shown}: {}", podssh_ws::text::said(&e)))?;
    // Which answer the road took of this host's UDP (T-359), and the arm of
    // QUIC's settings when it is not iroh's own (T-665).
    log.verbose(&format!("{shown}: the iroh road: {}", opened.udp));
    for line in opened.quic_lines() {
        log.verbose(&format!("{shown}: the iroh road's {line}"));
    }
    let endpoint = opened.endpoint;
    // Each end, new dial, failure and return of this client's connection to
    // its relay, at -v: which way a stall went (T-780).
    let (said, about) = (log.clone(), shown.clone());
    drop(pod_iroh::home_relay::say_changes(&endpoint, move |line| said.verbose(&format!("{about}: {line}"))));
    let through: Vec<String> = addr.relay_urls().map(ToString::to_string).collect();
    log.verbose(&format!("connecting to {shown} over the iroh road, through {}", through.join(", ")));
    let mut dialer = Dialer::new(endpoint.clone(), addr);
    if let Some(server) = record {
        // Each of the ticket's relays missed its `/ping`: the record is
        // asked before the first dial, not after a wait at that relay.
        let first = theirs > 0 && missed.len() >= theirs;
        log.verbose(&format!("{shown}: if the ticket's relay does not reach the node, its record is at {server}"));
        let (said, about) = (log.clone(), shown.clone());
        let finder = Finder::new(server, trust.clone(), way)
            .first(first)
            .saying(move |line| said.verbose(&format!("{about}: {line}")));
        dialer = dialer.finding(finder);
    }
    let identity = Arc::new(key.identity);
    Ok(Prepared { dialer, endpoint, shown, fingerprint, identity, node, relays: list })
}

/// What a session of the iroh road that failed says; nothing for a clean
/// end. A refused key names itself, and what lets it in.
pub(crate) fn why_failed(
    carried: Result<podssh_relay::session::client::Outcome, Failure>,
    fingerprint: &str,
) -> Option<String> {
    match carried {
        Err(Failure::Refused) => Some(crate::channel::said::not_allowed_at_door(fingerprint)),
        Err(Failure::Failed(why)) => Some(why),
        Ok(outcome) => crate::layered::why_ended(outcome),
    }
}

pub(super) async fn connect(
    text: &str,
    key: Option<&str>,
    relays: &[String],
    trust: &Trust,
    ask: &crate::channel::Ask,
    opts: &podssh_ssh::options::Options,
    log: Arc<Log>,
) -> i32 {
    let Prepared { dialer, endpoint, shown, fingerprint, identity, node, relays } =
        match prepare(text, key, relays, trust, &log).await {
            Ok(prepared) => prepared,
            Err(why) => {
                log.error(&why);
                return EXIT_FAILURE;
            }
        };
    let (ssh_end, layer_end) = tokio::io::duplex(PIPE);
    // A write to SSH that waits 20 s is said at -v: with pod-session's line
    // of a stall, it tells SSH's wait from the channel's own (T-780).
    let (seen, seen_ssh) = (Arc::new(crate::ssh::held::Seen::to_ssh()), Arc::new(crate::ssh::held::Seen::from_ssh()));
    let layer_end = crate::ssh::held::Held::new(layer_end, seen.clone());
    let ssh_end = crate::ssh::held::Held::new(ssh_end, seen_ssh.clone());
    let watching = {
        let (log, shown) = (log.clone(), shown.clone());
        tokio::spawn(crate::ssh::held::watch(seen, move |line| log.verbose(&format!("{shown}: {line}"))))
    };
    let watching_ssh = {
        let (log, shown) = (log.clone(), shown.clone());
        tokio::spawn(crate::ssh::held::watch(seen_ssh, move |line| log.verbose(&format!("{shown}: {line}"))))
    };
    let say = |line: Line| match line {
        Line::Always(text) => log.info(&format!("{shown}: {text}")),
        Line::Verbose(text) => log.verbose(&format!("{shown}: {text}")),
    };
    let note = |note: Note| {
        if !crate::layered::folded(&note, Some(&opts.silence)) {
            say(crate::layered::line_of(note));
        }
    };
    let settings = crate::layered::iroh_settings(pod_iroh::FEATURES);
    // The far end's silence, for a notice (T-302).
    let hearing = Arc::new(Hearing::default());
    let read = hearing.clone();
    opts.silence.attach(move || read.silent(tokio::time::Instant::now(), WAIT));
    // The SSH client and the layer in one task: when the client closes its
    // end, the layer sends `CLOSE` on the link that it has.
    // The channel of T-088, to the node that the ticket names.
    let me = identity.clone();
    let channel = ask.with(identity, crate::channel::Expect::Ticket(node));
    let pin_say = {
        let (log, shown) = (log.clone(), shown.clone());
        move |line: String| log.info(&format!("{shown}: {line}"))
    };
    let crate::channel::Ends { stream: layer_app, first: message, session, told: _ } =
        crate::channel::early(layer_end, channel, pin_say);
    let session = async move {
        match session {
            Some(session) => session.await.err(),
            None => None,
        }
    };
    // The cap of the iroh road's SSH windows (T-662).
    let opts = &crate::ssh::window::on(opts, podssh_ssh::pace::Road::Iroh);
    // Each part of the one task, watched: a poll that does not return holds
    // SSH's pump (T-780).
    let polls = Arc::new(crate::ssh::polls::Polls::default());
    let watching_polls = {
        let (log, shown) = (log.clone(), shown.to_string());
        tokio::spawn(crate::ssh::polls::watch(polls.clone(), move |line| log.verbose(&format!("{shown}: {line}"))))
    };
    let (code, carried, failed) = tokio::join!(
        polls.watched("SSH", podssh_ssh::run(ssh_end, opts, None, log.clone())),
        polls.watched("the iroh road's layer", carry_heard(&dialer, (layer_app, &message), settings, note, hearing)),
        polls.watched("the end-to-end channel", session)
    );
    drop(polls);
    watching_polls.abort();
    watching.abort();
    watching_ssh.abort();
    // Whether the relay carried each byte, or a direct path some (T-335).
    if let Some(path) = dialer.path() {
        log.verbose(&format!("{shown}: {path}"));
    }
    // The ticket names a relay where the node is no more (T-350).
    if let Some(now) = dialer.moved() {
        log.info(&format!("{shown}: the node's record named another home relay than the ticket: its ticket is {now}"));
    }
    if let Some((fault, why)) = failed.as_ref().and_then(|e| crate::channel::judged(e, Some(&me))) {
        log.error(&format!("{shown}: {why}"));
        crate::ssh::result::channel_failed(&fault);
        dialer.close().await;
        let _ = tokio::time::timeout(CLOSE_LIMIT, endpoint.close()).await;
        return EXIT_FAILURE;
    }
    if let (true, Some(why)) = (code == EXIT_FAILURE, why_failed(carried, &fingerprint)) {
        log.error(&format!("{shown}: {why}"));
        // A relay that refused this build's iroh says so (T-348).
        if !pod_iroh::version::is_online(&endpoint) {
            let (way, remedy) = (crate::iroh_way::way(), crate::iroh_way::REMEDY);
            if let Some(notice) = pod_iroh::version::refusal(&relays, trust, &way, remedy).await {
                log.error(&format!("{shown}: {notice}"));
            }
        }
    }
    dialer.close().await;
    let _ = tokio::time::timeout(CLOSE_LIMIT, endpoint.close()).await;
    code
}

/// The stream to the node of `text` over the iroh road, for a command whose
/// SSH runs on a stream (`each`, `job`, `run`, T-782): a task carries the
/// session in the layer, as [`connect`] does, and says why when the carriage
/// fails; SSH then sees its stream end.
pub(super) async fn reach(
    text: &str,
    key: Option<&str>,
    relays: &[String],
    trust: &Trust,
    ask: &crate::channel::Ask,
    log: &Arc<Log>,
) -> Result<crate::ssh::transport::Reached, crate::ssh::transport::NotReached> {
    let not = |why: String| crate::ssh::transport::NotReached {
        lines: vec![why],
        code: crate::exitmap::sysexits::EX_UNAVAILABLE,
    };
    let Prepared { dialer, endpoint, shown, fingerprint, identity, node, .. } =
        prepare(text, key, relays, trust, log).await.map_err(not)?;
    let (ssh_end, layer_end) = tokio::io::duplex(PIPE);
    let me = identity.clone();
    let channel = ask.with(identity, crate::channel::Expect::Ticket(node));
    let pin_say = {
        let (log, shown) = (log.clone(), shown.clone());
        move |line: String| log.info(&format!("{shown}: {line}"))
    };
    let crate::channel::Ends { stream: layer_app, first: message, session, told: _ } =
        crate::channel::early(layer_end, channel, pin_say);
    let log = log.clone();
    let layer = crate::ssh::transport::Carriage::spawn(async move {
        let say = |line: Line| match line {
            Line::Always(text) => log.info(&format!("{shown}: {text}")),
            Line::Verbose(text) => log.verbose(&format!("{shown}: {text}")),
        };
        let note = |note: Note| {
            carriage::noted(&note);
            say(crate::layered::line_of(note));
        };
        let settings = crate::layered::iroh_settings(pod_iroh::FEATURES);
        let session = async move {
            match session {
                Some(session) => session.await.err(),
                None => None,
            }
        };
        // As in carry_heard, but keep the negotiated deadline before the
        // resume loop takes ownership of the client.
        let carry = carry_heard(&dialer, (layer_app, &message), settings, note, Arc::default());
        let (carried, failed) = tokio::join!(carry, session);
        if let Some((fault, why)) = failed.as_ref().and_then(|e| crate::channel::judged(e, Some(&me))) {
            log.error(&format!("{shown}: {why}"));
            crate::ssh::result::channel_failed(&fault);
        } else if let Some(why) = why_failed(carried, &fingerprint) {
            log.error(&format!("{shown}: {why}"));
        }
        dialer.close().await;
        let _ = tokio::time::timeout(CLOSE_LIMIT, endpoint.close()).await;
    });
    let stream: Box<dyn crate::ssh::transport::Duplex> = Box::new(ssh_end);
    Ok(crate::ssh::transport::Reached { stream, relay: None, direct_proxy: None, direct: false, layer: Some(layer) })
}

/// Both the interactive session and a handed-off stream use the same dial and greeting bounds.
async fn carry_heard<A, N>(
    dialer: &Dialer,
    (layer_app, early): (A, &[u8]),
    settings: podssh_relay::session::Settings,
    note: N,
    hearing: Arc<Hearing>,
) -> Result<podssh_relay::session::client::Outcome, Failure>
where
    A: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send,
    N: FnMut(Note),
{
    use podssh_relay::session::resume::Next;
    use podssh_relay::session::{client, Ended};

    let first = dialer.link().await?;
    let client =
        match client::start_early(client::Rewound::new(Vec::new(), first), settings, &mut OsEntropy, early).await {
            Ok(client) => carriage::begins(client.with_hearing(hearing), &settings),
            Err(_) if dialer.refused().await => return Err(Failure::Refused),
            Err(e) => return Err(Failure::Failed(podssh_ws::text::said(&e))),
        };
    let connect = |_: &Ended| async {
        match dialer.link().await {
            Ok(stream) => crate::layered::roads::greeted(stream).await,
            Err(Failure::Refused) => Next::Stop(Failure::Refused.to_string()),
            Err(Failure::Failed(why)) => Next::Retry(why),
        }
    };
    Ok(crate::layered::roads::run(client, layer_app, connect, note).await)
}
