//! `podssh node NAME TARGET --iroh` (T-163): the node in front of the TCP
//! service TARGET, over the iroh road. Its key is its identity, kept in a
//! private file and shown by its public half; its ticket (`iroh:...`),
//! printed when it starts and again when its home relay changes, is its
//! address; a record of its home relay at a server of pkarr lets a client
//! with an older ticket find it (T-350), and names its DERP home too
//! (T-445, `node_record`). A client gets in only when its key
//! is in the file of `--iroh-allow`, read again for each connection. With
//! the pair NAME, or the one of `--pair-file`, the node serves the pair's
//! road too, with one
//! keeper of sessions for both, so that a session resumes on either road
//! (T-164). Each session runs the resumable layer, and reaches TARGET only
//! after its handshake. stdout stays empty: the lines are on stderr. The
//! roads serve any target: `podssh chat --listen NAME --iroh` serves its
//! conversations on both (T-099). With `--sshd`, the node is a roost: its
//! sshd's version line is checked at the start and on each road's sessions
//! (T-166). With `--derp`, it serves the DERP road too, with the same keeper
//! and channel (T-379, `node_derp`). At SIGUSR2 the node hands its sessions
//! to the binary that takes its place, as the pair's road's node does
//! (T-679, `node_upgrade`), which opens its endpoint again under the same
//! key, a key for this run only too, so that the ticket stays. The node of
//! `podssh serve NAME --iroh` has no TARGET: serve in this process answers
//! each session on each road (T-1075, `node_serve_iroh`).

// Its key and who may connect (`node_iroh_door.rs`).
#[path = "node_iroh_door.rs"]
mod admission;

use std::future::Future;
use std::io::Write;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use iroh::{PublicKey, RelayUrl};
use pod_iroh::keys::{self, Place};
use pod_iroh::ticket;
use pod_iroh::version::Offline;
use podssh_relay::e2e::ends;
use podssh_relay::pair::Pair;
use podssh_relay::reverse::routes::{Route, Routes};
use podssh_relay::reverse::{self, Handler, Layered, NodeConfig, Wire};
use podssh_relay::session::keep::Keeper;
use podssh_ws::{ProxyChoice, Trust};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::watch;

use crate::exitmap::Fault;
use crate::node::NodeArgs;
use crate::relay_settings::Refusal;

/// Bound on each dial of TARGET, under the node's 10 s to open a session.
const DIAL_LIMIT: Duration = Duration::from_secs(8);
/// How long the node may take to have a home relay: with none, no client
/// can reach it.
const ONLINE_LIMIT: Duration = Duration::from_secs(30);
/// How long the endpoint may take to close when the node stops.
const CLOSE_LIMIT: Duration = Duration::from_secs(5);

/// Run the node; returns the process exit code.
pub fn run(args: &NodeArgs, err: &mut dyn Write) -> i32 {
    let (ready, targets) = match prepare(args) {
        Ok(ready) => ready,
        Err(refusal) => return refusal.report("node", err),
    };
    let runtime = match tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build() {
        Ok(rt) => rt,
        Err(e) => {
            let _ = writeln!(err, "podssh node: could not start the async runtime: {}", podssh_ws::text::said(&e));
            return Fault::SessionFault.code();
        }
    };
    // A run of --restart beats from this runtime, while it polls (T-394).
    crate::detach::beat::keep(runtime.handle());
    // On the heap, as each large future here: Windows gives the main
    // thread 1 MiB of stack.
    let mut code = runtime.block_on(Box::pin(serve_tcp(ready, targets, args.sshd, err)));
    // An upgrade whose binary did not start: this one serves its sessions
    // again, from a new start of the road (T-679).
    while code == crate::node_upgrade::AGAIN {
        code = match prepare(args) {
            Ok((ready, targets)) => runtime.block_on(Box::pin(serve_tcp(ready, targets, args.sshd, err))),
            Err(refusal) => refusal.report("node", err),
        };
    }
    // Its roads' health file goes (T-1075); a session may still be closing, and none is waited for.
    crate::node_health::forget();
    runtime.shutdown_background();
    code
}

/// Each check of a node of both roads that needs no network, done.
pub(crate) struct Ready {
    pub label: String,
    pub place: Place,
    pub allow: Option<PathBuf>,
    pub relays: Vec<RelayUrl>,
    pub trust: Trust,
    /// The pair's road: the pair, and whether it came from the store; or
    /// why there is none.
    pub pair: Result<(Pair, bool), String>,
    /// The end-to-end channel on both roads (T-088); off with `--no-e2e`.
    pub e2e: bool,
    /// The server of pkarr that keeps the record of the home relay (T-350).
    pub pkarr: Option<pod_iroh::pkarr::Server>,
    /// The DERP road's servers, with `--derp` (T-379).
    pub derp: Option<Vec<podssh_relay::derp::Server>>,
}

/// The flags of a node of both roads, as its command gives them.
pub(crate) struct Flags<'a> {
    pub label: &'a str,
    pub place: Place,
    pub allow: Option<PathBuf>,
    pub iroh_relay: Option<&'a str>,
    pub relay_addr: Option<&'a str>,
    pub pair_file: Option<&'a str>,
    pub ca_file: Option<&'a str>,
    pub e2e: bool,
}

fn prepare(args: &NodeArgs) -> Result<(Ready, Vec<Route>), Refusal> {
    let label = args.name.clone().ok_or("missing NAME: the node's name, which labels its key")?;
    crate::pairs::check_label(&label)?;
    // serve NAME has no TARGET: serve answers each session (T-1075).
    let targets = match crate::node_serve::serving() {
        true => Vec::new(),
        false => crate::node::targets_of(&crate::node::words_of(args), args.no_e2e)?,
    };
    // One key for both roads (T-087), by the flags' names of T-087 or T-163.
    let flags = crate::node::key_flags(args)?;
    let place: Place = crate::channel::node_place(&label, flags.key.as_deref(), flags.ephemeral)?;
    // The DERP road beside the others (T-379), checked as `--derp` alone is.
    let derp = match args.derp {
        true => {
            crate::node_derp::check(args)?;
            crate::node_derp::door(flags.allow.as_deref(), &place)?; // before the key is made (T-452)
            Some(crate::ssh::derp::servers(args.derp_server.as_deref())?)
        }
        false => None,
    };
    let mut ready = ready(Flags {
        label: &label,
        place,
        allow: flags.allow,
        iroh_relay: args.iroh_relay.as_deref(),
        relay_addr: args.relay_addr.as_deref(),
        pair_file: args.pair_file.as_deref(),
        ca_file: args.ca_file.as_deref(),
        e2e: !args.no_e2e,
    })?;
    ready.derp = derp;
    Ok((ready, targets))
}

/// The relays, the pins and the pair of a node of both roads, in order.
pub(crate) fn ready(flags: Flags<'_>) -> Result<Ready, Refusal> {
    // A bad flag is a usage error, a bad variable a configuration error.
    let relays = match crate::iroh_way::relays(flags.iroh_relay) {
        Ok((relays, _)) => relays,
        Err(why) if flags.iroh_relay.is_some() => return Err(Refusal::usage(why)),
        Err(why) => return Err(Refusal::config(why)),
    };
    // The record's server: n0's for n0's relays, else the variable's (T-350).
    let pkarr = crate::iroh_way::pkarr_server(&relays).map_err(Refusal::config)?;
    crate::pins::apply(flags.relay_addr)?;
    // A pair that `--pair-file` names must be good; a stored one may be
    // missing or expired, and the node then serves the iroh road alone.
    let pair = match flags.pair_file {
        Some(file) => Ok((crate::pairs::usable(crate::pairs::from_file(file)?, flags.label)?, false)),
        None => crate::pairs::stored(flags.label).map(|pair| (pair, true)).map_err(|refusal| refusal.message),
    };
    crate::pairs::online()?;
    let trust = crate::pairs::trust(flags.ca_file);
    Ok(Ready {
        label: flags.label.to_string(),
        place: flags.place,
        allow: flags.allow,
        relays,
        trust,
        pair,
        e2e: flags.e2e,
        pkarr,
        derp: None,
    })
}

/// The node in front of its targets: each dialled once first, then each
/// session's, by its route (T-089); a roost's checked as an sshd each time
/// (T-166).
async fn serve_tcp(ready: Ready, targets: Vec<Route>, roost: bool, err: &mut dyn Write) -> i32 {
    if crate::node_serve::serving() {
        return Box::pin(crate::node_serve_iroh::serve(ready, err)).await;
    }
    // TARGET first: a node that cannot reach it would serve no session, and
    // a roost whose sshd does not answer as one would refuse each.
    let target = match crate::node::probe(&targets, roost).await {
        Ok(versions) => crate::node::serving(&targets, &versions),
        Err(refusal) => return refusal.report("node", err),
    };
    // Each route as the allowlist grants it; `serve` adds the net's, with the key.
    // The exit's dial needs the node's key, which `serve` loads (T-431).
    let routes = crate::node::routes_of(&targets, crate::channel::grant_of(ready.allow.clone()), roost, None);
    let first = crate::node_exit::first(&targets);
    let (host, port) = (first.host, first.port);
    let handler = reverse::tcp::handler(host.clone(), port, DIAL_LIMIT, roost);
    let open = move || {
        let host = host.clone();
        async move { reverse::tcp::dial_target(&host, port, DIAL_LIMIT, roost).await }
    };
    let serving = format!("serving {target}");
    let roads = Roads { verb: "node", serving, after: " until Ctrl-C", handler, open, routes };
    // Ctrl-C, or an upgrade, whose handover ends this binary (T-679).
    let code = serve(ready, roads, crate::node_upgrade::stop(), err).await;
    crate::node_upgrade::or_finish(|| code).await
}

/// What a node of both roads serves: its words, and each session's stream
/// before the channel, on the pair's road (`handler`) and on the iroh road
/// (`open`).
pub(crate) struct Roads<H, O> {
    /// The command, in each line: node, or chat.
    pub verb: &'static str,
    /// What the first line says that the node does.
    pub serving: String,
    /// The end of the first line.
    pub after: &'static str,
    pub handler: H,
    pub open: O,
    /// The routes of a node (T-089), which choose each session's target in
    /// place of `handler` and `open`.
    pub routes: Option<Routes>,
}

/// Serve both roads until `until`, or until both ended.
pub(crate) async fn serve<H, O, F, A>(
    ready: Ready,
    roads: Roads<H, O>,
    until: impl Future<Output = ()>,
    err: &mut dyn Write,
) -> i32
where
    H: Handler,
    O: Fn() -> F + Clone + Send + Sync + 'static,
    F: Future<Output = Result<A, String>> + Send + 'static,
    A: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let Ready { label, place, allow, relays, trust, pair, e2e, pkarr, derp } = ready;
    let Roads { verb, serving, after, handler, open: target, routes } = roads;
    // The pair's road needs these after the iroh road has taken its own.
    let (label_text, trust_pair) = (label.clone(), trust.clone());
    let way = crate::iroh_way::way();
    // A node of `podssh node` takes an upgrade in place, never `podssh chat` (T-679).
    let upgrades = verb == "node";
    let key = match admission::key(&place, upgrades) {
        Ok(key) => key,
        Err(refusal) => return refusal.report(verb, err),
    };
    // A member of the net lets in its members on both roads (T-429); with the
    // DERP road and no --allow, them alone, on each road (T-452).
    let me = key.identity.public();
    if let Err(refusal) = crate::node_exit::ready(&label, &me) {
        return refusal.report(verb, err);
    }
    let exit = crate::node_exit::dial(me);
    let (door, grant) = crate::net::admit::doors(allow.clone(), me, derp.is_some());
    let routes = routes.map(|r| Routes { grant, exit, ..r });
    // The first relay of the list that answers `/ping` is the home relay,
    // and the ticket names it for the run (T-165).
    let (home, missed) = pod_iroh::relays::home(&relays, &trust, &way).await;
    for why in &missed {
        let _ = writeln!(err, "podssh {verb}: {label}: an iroh relay did not answer: {why}");
    }
    // The question of a refused version (T-348) goes as the endpoint goes.
    let (asked, asked_trust, asked_way) = (home.clone(), trust.clone(), way);
    let mut options = match crate::iroh_way::options() {
        Ok(options) => options,
        Err(why) => return Refusal::config(why).report(verb, err),
    };
    options.relays = home;
    options.trust = trust;
    options.secret = Some(key.secret.clone());
    options.accepts = true;
    let (endpoint, udp) = match Box::pin(pod_iroh::endpoint::open(&options)).await {
        Ok(opened) => {
            // Which answer the road took of this host's UDP, once a run, as a
            // node has no -v (T-359), and an arm of QUIC not iroh's (T-665).
            for line in std::iter::once(opened.udp.to_string()).chain(opened.quic_lines()) {
                let _ = writeln!(err, "podssh {verb}: {label}: {line}");
            }
            (opened.endpoint, opened.udp.keeps_udp())
        }
        Err(e) => return Refusal::config(podssh_ws::text::said(&e)).report(verb, err),
    };
    // A home relay that refuses this build's iroh ends the wait at once; a
    // relay that never became the home relay is asked at the limit.
    let remedy = crate::iroh_way::REMEDY;
    let came = pod_iroh::version::online(&endpoint, ONLINE_LIMIT, &asked_trust, &asked_way, remedy).await;
    let refused = match &came {
        Ok(()) => None,
        Err(Offline::Refused(notice)) => Some(notice.clone()),
        Err(Offline::TimedOut) => pod_iroh::version::refusal(&asked, &asked_trust, &asked_way, remedy).await,
    };
    let relay = if came.is_ok() { ticket::home_relay(&endpoint) } else { None };
    let Some(relay) = relay else {
        let relays: Vec<String> = relays.iter().map(ToString::to_string).collect();
        let message = refused.unwrap_or_else(|| {
            format!(
                "no iroh relay answered within {} s ({}); podssh doctor checks the way to them",
                ONLINE_LIMIT.as_secs(),
                relays.join(", ")
            )
        });
        let refusal = Refusal { message, code: Fault::RelayUnreachable.code() };
        let _ = tokio::time::timeout(CLOSE_LIMIT, endpoint.close()).await;
        return refusal.report(verb, err);
    };
    let fingerprint = keys::fingerprint(&key.public());
    let kept = match (&key.path, key.made) {
        (None, _) => "a key for this run only: the ticket lasts as long as the run".to_string(),
        (Some(path), true) => format!("a new key, in {}: the ticket is new", path.display()),
        (Some(path), false) => format!("in {}", path.display()),
    };
    let roads = match &pair {
        Ok((pair, _)) => format!(
            "the iroh road and the pair's road through {} (the pair expires {})",
            pair.relay.host,
            crate::pairs::utc(pair.expires_ms)
        ),
        Err(why) => format!("the iroh road alone ({why})"),
    };
    let roads = if derp.is_some() { format!("{roads}, with the DERP road") } else { roads };
    let _ = writeln!(err, "podssh {verb}: {label}: {serving} over {roads}{after}");
    let _ = writeln!(
        err,
        "podssh {verb}: {label}: key {fingerprint}, the node iroh:{} ({kept})",
        keys::name(&key.public())
    );
    if let Some(note) = key.path.as_deref().and_then(podssh_relay::cache::kept_note) {
        let _ = writeln!(err, "podssh {verb}: {label}: {note}");
    }
    let _ = writeln!(err, "podssh {verb}: {label}: ticket {}", ticket::of(&endpoint, &relay));
    // The endpoint is up with its home relay: a detached node goes on (T-380).
    crate::detach::ready("node");
    // Each road's health for `podssh status`, a node's alone (T-1075).
    let _health = crate::node_iroh_health::start(upgrades, &label, &endpoint, udp);
    // With no --allow, a net's members are the whole door (T-941).
    let member = crate::net::admit::line(&me);
    if allow.is_some() || member.is_none() {
        let _ = writeln!(err, "podssh {verb}: {label}: {}", admission::who_may(allow.as_deref()));
    }
    if let Some(line) = member {
        let _ = writeln!(err, "podssh {verb}: {label}: {line}");
    }
    let say = {
        let label = label.clone();
        move |line: String| podssh_ssh::err_line!("podssh {verb}: {label}: {line}")
    };
    // The channel of T-088 on both roads, with this node's key: a session
    // made on one road may resume on the other, so each session has it. On
    // the pair's road with no allowlist, each operator with the connect
    // token comes in.
    let channel = match e2e {
        true => Some(ends::Node {
            identity: Arc::new(podssh_relay::identity::Identity::from_seed(&key.identity.seed())),
            admit: door,
            events: podssh_relay::e2e::events(Arc::new(say.clone())),
            // Grants used once (T-226), and the person of --ask (T-638), as on the node's other roads.
            redeem: crate::grants::door(&label, me, allow.clone()),
            leases: Default::default(),
            gate: crate::node_ask::gate(),
            docs: podssh_relay::e2e::net::process(),
            holds: podssh_relay::e2e::hold::holds(),
            chunk: podssh_relay::e2e::MAX_DATA,
        }),
        false => {
            let _ = writeln!(err, "podssh {verb}: {label}: no end-to-end channel (--no-e2e): the relay sees each byte");
            None
        }
    };
    // A client needs the new ticket when the home relay changes.
    let follow = tokio::spawn(ticket::follow(endpoint.clone(), Some(relay), {
        let say = say.clone();
        move |ticket| say(format!("the home relay changed; the ticket is now {ticket}"))
    }));
    // A client with an older ticket finds the home relay in the record,
    // which the node keeps at the server of pkarr (T-350), and a client with
    // the node's key alone each road (T-445); it stops as the node ends.
    let line = |words: String| {
        let _ = writeln!(err, "podssh {verb}: {label}: {words}");
    };
    let (_record, tell) = crate::node_record::keep(&endpoint, pkarr, &asked_trust, &asked_way, say.clone(), line);
    let admit = {
        let say = say.clone();
        move |key: &PublicKey| admission::admits(allow.as_deref(), &me, key, &say)
    };
    // Each session of either road is a pipe (T-164): with the channel, the
    // target is reached once the operator's key is let in.
    let open = {
        let (channel, routes) = (channel.clone(), routes.clone());
        move || {
            let (target, channel, routes) = (target.clone(), channel.clone(), routes.clone());
            async move { crate::channel::piped_by(channel, routes, target).await }
        }
    };
    // With `keep.v1` where serve NAME keeps shells (T-1075).
    let settings = crate::node_serve_iroh::settings();
    let budget = podssh_relay::reverse::layered::NODE_BUDGET;
    // One keeper for both roads: a session resumes on either (T-164). A
    // node's is the upgrade's, which hands its sessions to the next binary
    // and takes those of the one before (T-679).
    let keeper = match (upgrades, &channel) {
        (true, Some(node)) => crate::node_upgrade::channel_keeper(node, settings.resume_deadline),
        (true, None) => crate::node_upgrade::pipe_keeper(settings.resume_deadline),
        (false, _) => Arc::new(Keeper::new(settings.resume_deadline).with_tell(podssh_relay::session::budget::told())),
    };
    if upgrades {
        crate::node_upgrade::lines(Arc::new(say.clone()));
    }
    let (stop, stopped) = watch::channel(false);
    let until_stopped = |mut stopped: watch::Receiver<bool>| async move {
        let _ = stopped.wait_for(|stop| *stop).await;
    };
    // The DERP road (T-379), with the same keeper and channel; a road that
    // does not come online leaves the others.
    let derp_road = {
        let (open, keeper, channel, say) = (open.clone(), keeper.clone(), channel.clone(), say.clone());
        let (trust, stopped, keeps) = (asked_trust.clone(), stopped.clone(), crate::node_serve::keeps());
        async move {
            let (Some(servers), Some(channel)) = (derp, channel) else { return };
            let said: podssh_relay::derp::Say = Arc::new(say.clone());
            let road = match crate::node_derp::online(&channel.identity, &servers, &trust, said).await {
                Ok(road) => road,
                Err(refusal) => return crate::node_iroh_health::derp_ended(&say, &refusal.message),
            };
            say(format!("home {}, the first DERP server whose probe answered", road.home()));
            say(format!("ticket {}", road.ticket));
            // The record names the DERP home now, and again when it moves.
            let road = road.telling(tell);
            tokio::select! {
                () = Box::pin(road.serve(crate::node_derp_roads::derp_layer(keeps), budget, open, keeper)) => {}
                () = until_stopped(stopped) => {}
            }
        }
    };
    let iroh_road = async {
        tokio::select! {
            () = Box::pin(pod_iroh::far::serve_kept(endpoint.clone(), settings, budget, open, admit, keeper.clone())) => {}
            () = until_stopped(stopped.clone()) => {}
        }
    };
    let pair_road = async {
        let Ok((pair, stored)) = pair else { return };
        let say_pair = crate::node_iroh_health::pair_say(upgrades, &label_text, Arc::new(say.clone()));
        let proxy = ProxyChoice::FromEnvironment;
        let said: crate::node_expiry::Say = Arc::new(say.clone());
        let (repair, expiry) = crate::node_expiry::watch(&label_text, &pair, stored, said, &trust_pair);
        crate::relay_layer::pair_offer::read(&pair.relay, &trust_pair).await;
        let mut config = NodeConfig {
            pair,
            label: stored.then(|| label_text.clone()),
            trust: &trust_pair,
            ctx: &podssh_relay::context::of(&proxy),
            timeout: crate::pairs::REQUEST_LIMIT,
            settings: reverse::Settings { rejoin: crate::node_serve::layer().resume_deadline, ..reverse::settings() },
            repair,
            wire: Wire::Tls,
            say: Some(&*say_pair),
        };
        let piped = crate::channel::Piped { inner: Arc::new(handler), channel: channel.clone(), routes };
        let layered = Layered::with_keeper(piped, crate::node_serve::layer(), budget, keeper.clone());
        let until = || until_stopped(stopped.clone()); // serve NAME's reload cycles it (T-1076)
        let exit = Box::pin(crate::serve_cycle::pair_runs(&mut config, Arc::new(layered), until)).await;
        expiry.abort();
        if let Some((_, why)) = crate::node::ended(&label_text, exit) {
            crate::node_iroh_health::pair_ended(&say, &why);
        }
    };
    // Until the caller's end, or until each road ended by itself.
    let both = async { tokio::join!(iroh_road, pair_road, derp_road) };
    tokio::pin!(both);
    tokio::select! {
        _ = &mut both => {}
        () = until => {
            let _ = stop.send(true);
            both.await;
        }
    }
    follow.abort();
    let _ = tokio::time::timeout(CLOSE_LIMIT, endpoint.close()).await;
    // At an upgrade the node goes on in the binary after, which says so.
    if !crate::node_upgrade::upgrading() {
        say("stopped".into());
    }
    0
}
