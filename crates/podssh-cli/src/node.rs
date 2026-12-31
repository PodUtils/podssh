//! `podssh node NAME TARGET` (T-083): the node of the pair stored under the
//! label NAME, in front of the TCP service TARGET. Each session that an
//! operator opens is one connection to TARGET. `ROUTE=TARGET` offers a target
//! under a route (T-089), which an operator names in the end-to-end channel,
//! and the allowlist grants by key. The node runs until Ctrl-C or
//! SIGTERM (exit 0), or until the relay ends the pair. stdout stays empty:
//! a node has no answer to give. Each session runs the resumable layer
//! (T-153), or with `--plain` carries TARGET's bytes as they are (T-263).
//! With `--iroh`, the node serves the iroh road instead, with no pair
//! (T-163, `node_iroh`). With `--sshd`, the node is a roost in front of a
//! standard sshd (T-166): TARGET, by default 127.0.0.1:22, must send an SSH
//! version line first, at the start and on each session's connection. With
//! `--temporary KEY`, it is the far end of `podssh ssh --upgrade` (T-167,
//! `node_temp`). `udp:HOST:PORT` is a UDP TARGET: each session is one flow
//! of datagrams from this host (T-168, `node_udp`). With `--derp`, or with
//! no pair and a door (`--allow`, or its net), the node serves the DERP road
//! (T-379, T-452, `node_derp`); with `--opentunnel`, or with no other road,
//! the OpenTunnel road (T-531, `node_opentunnel`); with `--pinggy`, or as the last, Pinggy's (T-548,
//! `node_pinggy`), then Serveo's (T-549), ssh-j.com's (T-570), localhost.run's (T-565), localtunnel's (T-568,
//! also with `--localtunnel`) and bore.pub's (T-569), each its `node_*`. A node of the layer and the channel waits
//! at the transit relay of Q65 for the pair's operators (T-436, `node_transit`).
//! With `--exit`, it lends this host's egress to its net (T-431, `node_exit`).
//! With `--carrier ADDR`, its one road is a stream that exists already (T-595).
//! Its shares, a file read again for each session, are routes too (T-433).

use std::io::Write;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use crate::net::door::E2e;
use podssh_relay::pair::Pair;
use podssh_relay::reverse::routes::Route;
use podssh_relay::reverse::{self, Exit, Layered, NodeConfig, Wire};
use podssh_ws::dial::ProxyChoice;
use podssh_ws::Trust;

use crate::exitmap::Fault;
pub(crate) use crate::node_target::{probe, routes_of, serving};
// The routes with those to a Unix socket beside them (T-714).
use crate::node_unix_open::Routed;
// Ctrl-C and SIGTERM, with the upgrade's own signal beside them (T-668).
use crate::node_upgrade as upgrade;
pub(crate) use crate::node_upgrade::stop_signal;
use crate::pairs;
use crate::relay_settings::Refusal;

// Read by the iroh road's node too (`node_iroh`).
pub(crate) use crate::node_flags::key_flags;

/// Bound on each dial of TARGET, under the node's 10 s to open a session.
pub(crate) const DIAL_LIMIT: Duration = Duration::from_secs(8);
/// A roost's TARGET when the command line names none: the sshd of this host.
pub(crate) const SSHD: &str = "127.0.0.1:22";

// The arguments, in their own file: this one is at its limit.
pub use crate::node_args::NodeArgs;

/// Run the verb; returns the process exit code.
pub fn run_node(args: &NodeArgs, err: &mut dyn Write) -> i32 {
    // The sessions of the binary before this one, before anything connects (T-668).
    crate::node_upgrade::start(err);
    // How long it keeps a lost session (T-306), those readied ahead (T-650); its exit (T-431);
    // its routes to a Unix socket (T-714), which each road then finds.
    let checked = crate::node_flags::sessions(args).and_then(|()| crate::node_exit::check(args));
    // Its net from a signed document at a URL, before each road's door (T-715).
    let checked = checked.and_then(|()| crate::node_unix::check(args));
    if let Err(refusal) = checked.and_then(|()| crate::net::remote::start(args)) {
        return refusal.report("node", err);
    }
    // A site that podssh's relay role publishes by its name, before any other road (T-649).
    if let Some(code) = crate::node_publish::run(args, err) {
        return code;
    }
    // What fills the budget of replay buffers, said on each road (T-586).
    crate::node_flags::tell_budget(args);
    // Where its shares are, which each road's routes read (T-433).
    if let Err(refusal) = crate::share::serve::install(args) {
        return refusal.report("node", err);
    }
    // A stream that exists already, the node's one road (T-595).
    if args.carrier.is_some() {
        return crate::node_carrier::run(args, err);
    }
    if let Some(key) = &args.temporary {
        return crate::node_temp::run(args, key, err);
    }
    // --detach (T-380): the node goes on in this binary started again, which
    // says when it is online.
    if (args.restart || args.detach_name.is_some()) && !args.detach {
        let why = "--restart and --detach-name are for a detached node; give --detach too";
        return Refusal::usage(why.to_string()).report("node", err);
    }
    if args.detach && !crate::detach::is_child() {
        return crate::detach::start("node", args.restart, args.detach_name.as_deref(), err);
    }
    if args.warp && !args.quick_tunnel {
        let why = "--warp is for --quick-tunnel, whose node then reaches Cloudflare's edge inside WARP's tunnel";
        return Refusal::usage(why.to_string()).report("node", err);
    }
    // The relay role behind the quick tunnel (T-428): its flags need --relay.
    if let Err(refusal) = crate::node_quick_relay::check(args) {
        return refusal.report("node", err);
    }
    // The GSRN road by a shared secret (T-707): the road alone, 70 without the feature.
    if args.gsr || args.gsr_secret_file.is_some() {
        return crate::node_gsr::run(args, err);
    }
    // A quick tunnel of Cloudflare's, which podssh makes itself (T-300), or localtunnel's (T-568).
    if args.quick_tunnel || args.localtunnel || args.hostc {
        return crate::node_localtunnel::or_quick(args, err);
    }
    // The key and the allowlist serve each road (T-087); the relays are the
    // iroh road's alone.
    if args.iroh_relay.is_some() && !args.iroh {
        return Refusal::usage("--iroh-relay is for the iroh road: add --iroh").report("node", err);
    }
    // The DERP road (T-379): asked with --derp, or unasked by a node with no
    // pair, by the operator's ruling Q50.
    let unasked = match crate::node_derp::unasked(args) {
        Ok(unasked) => unasked,
        Err(refusal) => return refusal.report("node", err),
    };
    if args.derp_server.is_some() && !args.derp && unasked.is_none() {
        return Refusal::usage("--derp-server is for the DERP road: add --derp").report("node", err);
    }
    if let Err(refusal) = crate::node_flags::iroh_checks(args) {
        return refusal.report("node", err);
    }
    if args.iroh {
        return iroh(args, err);
    }
    if args.derp || unasked.is_some() {
        return crate::node_derp::run(args, unasked, err);
    }
    // The frp road (T-498): the user's own frps, its file named.
    if let Some(code) = crate::node_frp::dispatch(args, err) {
        return code;
    }
    // The OpenTunnel road (T-531, Q76), then Pinggy's (T-548), Serveo's (T-549), ssh-j's (T-570),
    // localhost.run's (T-565), localtunnel's (T-568) and bore's (T-569), the last (Q78): asked, or unasked.
    if let Some(code) = crate::node_bore::tunnels(args, err) {
        return code;
    }
    // The Piping Server road (T-437) that PODSSH_PIPING asks for; the
    // unasked one is decided in `serve`, once TARGET passed (Q65).
    if let Some(code) = crate::node_piping::run(args, err) {
        return code;
    }
    let ready = match prepare(args) {
        Ok(ready) => ready,
        Err(refusal) => return refusal.report("node", err),
    };
    let runtime = match tokio::runtime::Builder::new_current_thread().enable_all().build() {
        Ok(rt) => rt,
        Err(e) => {
            let _ = writeln!(err, "podssh node: could not start the async runtime: {}", podssh_ws::text::said(&e));
            return Fault::SessionFault.code();
        }
    };
    // A run of --restart beats from this runtime, while it polls (T-394).
    crate::detach::beat::keep(runtime.handle());
    let mut code = runtime.block_on(serve(ready, err));
    // An upgrade whose binary did not start: this one serves its sessions again (T-668).
    while code == crate::node_upgrade::AGAIN {
        code = match prepare(args) {
            Ok(ready) => runtime.block_on(serve(ready, err)),
            Err(refusal) => refusal.report("node", err),
        };
    }
    // The pairs of serve NAME's -R stop first (T-123); none elsewhere. The
    // file of its roads' health goes (T-1075).
    runtime.block_on(crate::serve_forward::end_all());
    crate::node_health::forget();
    // A session may still be closing; the node has ended, so none is waited for.
    runtime.shutdown_background();
    code
}

/// Each check that needs no network, in order: the arguments, the pins, the
/// pair.
struct Ready {
    label: String,
    pair: Pair,
    /// Whether the pair came from the store, whose copy goes when the relay
    /// says that the pair was stopped.
    stored: bool,
    targets: Vec<Route>,
    trust: Trust,
    plain: bool,
    /// The node's key, for the end-to-end channel; `None` with `--no-e2e`.
    key: Option<podssh_relay::identity::file::Key>,
    allow: Option<PathBuf>,
    /// A roost: each TARGET is checked as an sshd.
    sshd: bool,
    /// The one TARGET is UDP (T-168).
    udp: bool,
}

fn prepare(args: &NodeArgs) -> Result<Ready, Refusal> {
    let label = args.name.clone().ok_or("missing NAME: the label of a pair (podssh relay pair NAME)")?;
    pairs::check_label(&label)?;
    // `podssh serve NAME` (T-107): serve answers each session, no TARGET.
    let (targets, udp) = match crate::node_udp::target_of(&args.targets)? {
        _ if crate::node_serve::serving() => (Vec::new(), false),
        Some(_) if args.sshd => {
            return Err(Refusal::usage("--sshd stands in front of an sshd, which a udp: TARGET is not"))
        }
        Some(target) => (vec![target], true),
        None => (targets_of(&words_of(args), args.no_e2e)?, false),
    };
    // The channel's flags are usage errors, said before anything is read.
    let flags = key_flags(args)?;
    if args.no_e2e && (flags.key.is_some() || flags.ephemeral || flags.allow.is_some()) {
        return Err(Refusal::usage(
            "--key, --ephemeral-key and --allow are the node's side of the end-to-end channel, which --no-e2e turns off",
        ));
    }
    let place = match args.no_e2e {
        true => None,
        false => Some(crate::channel::node_place(&label, flags.key.as_deref(), flags.ephemeral)?),
    };
    crate::pins::apply(args.relay_addr.as_deref())?;
    let (pair, stored) = match &args.pair_file {
        Some(file) => (pairs::usable(pairs::from_file(file)?, &label)?, false),
        None => (pairs::stored(&label)?, true),
    };
    pairs::online()?;
    crate::node_transit::check()?; // PODSSH_TRANSIT (T-436), before anything connects
    let trust = pairs::trust(args.ca_file.as_deref());
    // The key is made only once the node goes online; one for this run only
    // stays across an upgrade in place (T-679).
    let key = match place {
        Some(place) => Some(upgrade::parts::node_key(&place)?),
        None => None,
    };
    // An exit says its net, or why it cannot be one, before it connects (T-431).
    if let Some(key) = &key {
        crate::node_exit::ready(&label, &key.identity.public())?;
    }
    let sshd = args.sshd;
    Ok(Ready { label, pair, stored, targets, trust, plain: args.plain, key, allow: flags.allow, sshd, udp })
}

/// The TARGETs of the command line; for a roost that names none, the sshd
/// of this host.
pub(crate) fn words_of(args: &NodeArgs) -> Vec<String> {
    match args.sshd && args.targets.is_empty() {
        true => vec![SSHD.to_string()],
        false => args.targets.clone(),
    }
}

/// The targets of the command line (T-089): `TARGET`, which an operator
/// that names no route reaches, and `ROUTE=TARGET` for each route; at most
/// one with no route, each route once. A route travels in the end-to-end
/// channel, so `--no-e2e` offers none.
pub(crate) fn targets_of(words: &[String], no_e2e: bool) -> Result<Vec<Route>, Refusal> {
    // An exit needs no target of its own (T-431).
    if words.is_empty() && !crate::node_exit::asked() {
        return Err("missing TARGET: the HOST:PORT that each session reaches, or ROUTE=HOST:PORT".into());
    }
    let mut targets: Vec<Route> = Vec::new();
    // A route to a Unix socket is `node_unix`'s, which `run_node` checked (T-714).
    for word in &crate::node_unix::tcp_words(words) {
        let (name, target) = match word.split_once('=') {
            Some((route, target)) => {
                podssh_ws::names::check_named(route, "a route")
                    .map_err(|why| Refusal::usage(format!("{word}: {why}")))?;
                (Some(route.to_string()), target)
            }
            None => (None, word.as_str()),
        };
        let (host, port) = crate::proxy::parse_target(Some(target), None)
            .map_err(|why| Refusal::usage(format!("TARGET {word}: {why}")))?;
        if targets.iter().any(|t| t.name == name) {
            return Err(Refusal::usage(match &name {
                Some(route) => format!("the route {route} is given twice"),
                None => "two TARGETs with no route: give each one but one a ROUTE=".to_string(),
            }));
        }
        targets.push(Route { name, host, port });
    }
    if no_e2e && targets.iter().any(|t| t.name.is_some()) {
        return Err(Refusal::usage("a route travels in the end-to-end channel, which --no-e2e turns off"));
    }
    Ok(targets)
}

/// `NAME/ROUTE` as the label of a pair and the route of its node (T-089).
pub(crate) fn label_and_route(text: &str) -> Result<(String, Option<String>), Refusal> {
    let (label, route) = match text.split_once('/') {
        Some((label, route)) => (label, Some(route)),
        None => (text, None),
    };
    pairs::check_label(label)?;
    if let Some(route) = route {
        podssh_ws::names::check_named(route, "a route").map_err(|why| Refusal::usage(format!("{text}: {why}")))?;
    }
    Ok((label.to_string(), route.map(str::to_string)))
}

/// The targets as the first line says them.
pub(crate) fn shown(targets: &[Route]) -> String {
    let each = targets.iter().map(|t| {
        let at = podssh_ws::dial::authority(&t.host, t.port);
        t.name.as_ref().map_or(at.clone(), |route| format!("{route}={at}"))
    });
    each.collect::<Vec<_>>().join(", ")
}

async fn serve(ready: Ready, err: &mut dyn Write) -> i32 {
    let Ready { label, pair, stored, targets, trust, plain, key, allow, sshd: roost, udp } = ready;
    // serve NAME's keys read again on SIGHUP while the node serves (T-855).
    let _hangups = crate::node_serve::hangups();
    let proxy = ProxyChoice::FromEnvironment;
    // TARGET first: a node that cannot reach it would serve no session, a
    // roost whose sshd does not answer as one would refuse each, and a UDP
    // one, on a host that refuses UDP, could send nothing.
    let target = if crate::node_serve::serving() {
        crate::node_serve::SHOWN.to_string()
    } else if udp {
        match crate::node_udp::probe(&targets[0], DIAL_LIMIT).await {
            Ok(()) => crate::node_udp::shown(&targets[0]),
            Err(refusal) => return refusal.report("node", err),
        }
    } else {
        match probe(&targets, roost).await {
            Ok(versions) => serving(&targets, &versions),
            Err(refusal) => return refusal.report("node", err),
        }
    };
    // The Piping Server road unasked (T-437, Q65), once TARGET passed: where
    // a probe finds the upgrade refused on the way, the node serves it alone.
    // Not with --plain, --no-e2e or UDP, which it cannot carry.
    if let (false, false, Some(_), false) = (udp, plain, &key, crate::node_serve::serving()) {
        if let Some((servers, why)) = crate::node_piping::unasked(&pair, &trust).await {
            let Some(key) = key else { return Fault::SessionFault.code() };
            let ready = crate::node_piping::Ready { label, pair, stored, targets, roost, key, allow, trust };
            return Box::pin(crate::node_piping::serve(ready, servers, Some(why), Some(target), err)).await;
        }
    }
    let me = key.as_ref().map(|key| key.identity.public());
    let routes = routes_of(&targets, crate::net::admit::grant(allow.clone(), me), roost, me);
    let mode = if plain { "in plain mode, with no resumable layer".into() } else { crate::node_flags::layer_mode() };
    let _ = writeln!(
        err,
        "podssh node: {label}: serving {target} through {} {mode} until Ctrl-C; the pair expires {}",
        pair.relay.host,
        pairs::utc(pair.expires_ms)
    );
    // The channel of T-088: the node's key and who may come in, said now.
    let channel = match key {
        Some(key) => Some(crate::channel::node(&label, key, allow, err)),
        None => {
            let _ = writeln!(err, "podssh node: {label}: no end-to-end channel (--no-e2e): the relay sees each byte");
            None
        }
    };
    // As the operator's lines, written from inside the node as they come.
    // The line first, on the caller's stderr; then a detached node goes on.
    let say: crate::node_expiry::Say = Arc::new({
        let label = label.clone();
        move |line: String| {
            podssh_ssh::err_line!("podssh node: {label}: {line}");
            crate::detach::on_line("node", &line);
        }
    });
    crate::node_upgrade::lines(say.clone());
    // Its expiry said before it comes, and the next pair taken at it (T-395);
    // the road's health from its own lines, for `podssh status` (T-1075).
    let (repair, expiry) = crate::node_expiry::watch(&label, &pair, stored, say.clone(), &trust);
    crate::relay_layer::pair_offer::read(&pair.relay, &trust).await;
    let road_say = crate::node_health::pair_say(&label, say.clone());
    let mut config = NodeConfig {
        pair,
        label: stored.then(|| label.clone()),
        trust: &trust,
        ctx: &podssh_relay::context::of(&proxy),
        timeout: pairs::REQUEST_LIMIT,
        // A lost socket is taken again for as long as the layer keeps a
        // session (T-261); the sessions of --spares (T-650).
        settings: crate::node_flags::pair_settings(&say),
        repair,
        wire: Wire::Tls,
        say: Some(&*road_say),
    };
    let first = &crate::node_exit::first(&targets);
    // A flow of UDP for each session (T-168); a flow that did not end
    // plainly says so on the node's lines.
    let exit = if crate::node_serve::serving() {
        crate::node_serve::with_handler(&mut config, crate::node_serve::Sessions, plain, channel).await
    } else if udp {
        let flow_label = label.clone();
        let flow_say: Arc<dyn Fn(String) + Send + Sync> =
            Arc::new(move |line: String| podssh_ssh::err_line!("podssh node: {flow_label}: {line}"));
        let handler = crate::node_udp::handler(first, DIAL_LIMIT, flow_say);
        crate::node_serve::with_handler(&mut config, handler, plain, channel).await
    } else {
        let tcp = reverse::tcp::handler(first.host.clone(), first.port, DIAL_LIMIT, roost);
        let (settings, budget) = (crate::layered::settings(), reverse::layered::NODE_BUDGET);
        // The transit relay of Q65 (T-436), the pairs at the net's relay members
        // (T-434) and croc's relay (T-694) beside the pair's road, with one
        // keeper for all; never with --plain or --no-e2e.
        let url = crate::node_transit::url();
        if let (false, Some(node), true) = (plain, &channel, crate::node_transit::wanted(url.is_some())) {
            let beside = crate::node_transit::Beside { label: &label, stored, trust: &trust, url, say: say.clone() };
            Box::pin(beside.run(&mut config, tcp, node.clone(), routes)).await
        } else {
            // TARGET at `open` with no layer: an operator that does not speak the
            // layer can use the node, and a lost leg ends the session. With the
            // layer (T-153), a client that loses its leg resumes the session on a
            // new one, with the same connection to TARGET, dialled only after the
            // layer's handshake. The channel (T-088) runs above the layer, and
            // reaches TARGET only once the operator's key is let in.
            // The keeper of each layered arm is the upgrade's, which hands its
            // sessions to the next binary and takes those of the one before (T-668).
            let (stop, deadline) = (crate::node_window::stop, settings.resume_deadline);
            match (plain, channel, routes) {
                // Routes (T-089): the target of the route that each operator named.
                (true, Some(node), Some(routes)) => {
                    Box::pin(reverse::run(&mut config, Arc::new(Routed::new(routes, node)), stop())).await
                }
                (false, Some(node), Some(routes)) => {
                    let keeper = upgrade::channel_keeper(&node, deadline);
                    let handler = Arc::new(Layered::with_keeper(Routed::new(routes, node), settings, budget, keeper));
                    Box::pin(reverse::run(&mut config, handler, stop())).await
                }
                (true, None, _) => Box::pin(reverse::run(&mut config, Arc::new(tcp), stop())).await,
                (true, Some(node), None) => {
                    Box::pin(reverse::run(&mut config, Arc::new(E2e::new(tcp, node)), stop())).await
                }
                (false, None, _) => {
                    let handler = Arc::new(Layered::with_keeper(tcp, settings, budget, upgrade::tcp_keeper(deadline)));
                    Box::pin(reverse::run(&mut config, handler, stop())).await
                }
                (false, Some(node), None) => {
                    let keeper = upgrade::channel_keeper(&node, deadline);
                    let handler = Arc::new(Layered::with_keeper(E2e::new(tcp, node), settings, budget, keeper));
                    Box::pin(reverse::run(&mut config, handler, stop())).await
                }
            }
        }
    };
    // A node in a terminal that ran out its `409` window is the crate's NameInUse (T-1193).
    let exit = crate::node_window::end(exit);
    expiry.abort();
    let access_why = crate::access::node_exit_why(&exit, &config.pair, &trust, &proxy).await;
    let host = config.pair.relay.host.clone();
    upgrade::or_finish(|| finish(&label, &host, exit, access_why, err)).await
}

/// The exit code for each end of a node, by the table of `exitmap`, and what
/// to do next.
pub(crate) fn finish(label: &str, host: &str, exit: Exit, access_why: Option<String>, err: &mut dyn Write) -> i32 {
    let Some((fault, why)) = crate::access::ended_with(label, host, exit, access_why) else {
        let _ = writeln!(err, "podssh node: {label}: stopped");
        return 0;
    };
    crate::journal::line(err, podssh_ssh::LogLevel::Error, &format!("podssh node: {label}: {why}"));
    fault.code()
}

/// The fault and the words for an end of the pair's road; none when it
/// was stopped.
pub(crate) fn ended(label: &str, exit: Exit) -> Option<(Fault, String)> {
    let remedy = format!("make a new pair with `podssh relay pair {label}`");
    let (fault, why) = match exit {
        Exit::Stopped => return None,
        Exit::NameInUse => (
            Fault::RelayUnreachable,
            "another node serves this pair (409), or the relay held this node's lost socket, or the socket of \
             the node before it, for too long; a pair has one node at a time"
                .to_string(),
        ),
        Exit::PairStopped => (Fault::Revoked, format!("the pair was stopped on the relay; {remedy}")),
        Exit::PairExpired => (Fault::PairExpired, format!("the pair expired; {remedy}")),
        Exit::Forbidden(_) => {
            (Fault::Auth, format!("the relay refused the pair (403): it was stopped, or its token is wrong; {remedy}"))
        }
        Exit::Unusable(why) => (Fault::Config, why),
        // pod-relay's line: the relay host serves no reverse road (69).
        Exit::NoReverseRoad(why) => (Fault::RelayUnreachable, why),
    };
    Some((fault, why))
}

/// The node over the iroh road.
#[cfg(feature = "iroh")]
fn iroh(args: &NodeArgs, err: &mut dyn Write) -> i32 {
    crate::node_iroh::run(args, err)
}

/// The iroh road is not in this build: the refusal names the feature, before
/// anything is read or connects.
#[cfg(not(feature = "iroh"))]
fn iroh(_: &NodeArgs, err: &mut dyn Write) -> i32 {
    let _ = writeln!(err, "podssh node: {}", crate::ssh::iroh::not_built("--iroh"));
    crate::exit_codes::EXIT_NOT_IMPLEMENTED
}
