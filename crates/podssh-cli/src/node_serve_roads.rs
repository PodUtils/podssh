//! `podssh serve NAME` with a tunnel of Cloudflare's beside its other roads
//! (T-1075): `--quick-tunnel` or `--tunnel-token-file` with the pair stored
//! under NAME (or the one of `--pair-file`), with `--derp`, or with both.
//! One key, one door and one end of the channel for each road, and one
//! keeper of sessions, so that a session made on one road resumes on
//! another (`node_derp_roads`). Each road keeps its own loop of
//! reconnection: the node stays reachable on one road while another
//! connects again, and each road's health goes to `podssh status`. A tunnel
//! with no pair and no `--derp` runs here too, alone, so that each tunnel of
//! serve takes `serve reload`'s lock and its reload's cycles (T-1076). Each
//! road asked must start: a DERP road with no server that
//! answers, or a tunnel that the API does not give, ends the start with the
//! code of that road alone.

use std::io::Write;
use std::sync::Arc;

use podssh_relay::derp::{self, servers, Server};
use podssh_relay::e2e;
use podssh_relay::pair::Pair;
use podssh_ws::Trust;

use crate::exitmap::Fault;
use crate::node::NodeArgs;
use crate::node_derp::Door;
use crate::relay_settings::Refusal;

/// Why the node's door is needed: who can reach it with no door.
const WHY_OPEN: &str = "the tunnel's name is public, so anyone may reach it";

/// Which roads go beside serve NAME's tunnel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Set {
    /// The DERP road (`--derp`).
    pub derp: bool,
    /// The pair's road: `--pair-file`, or a usable pair stored under NAME.
    pub pair: bool,
}

/// The roads beside serve NAME's tunnel, none of them when it serves alone.
fn set_of(derp: bool, pair_file: bool, stored: bool) -> Set {
    Set { derp, pair: pair_file || stored }
}

/// serve NAME's tunnel with its other roads, or alone: the exit code of the
/// run; none for a node of another kind.
pub(crate) fn dispatch(args: &NodeArgs, err: &mut dyn Write) -> Option<i32> {
    if !crate::node_serve::serving() || !args.quick_tunnel {
        return None;
    }
    let stored = args
        .name
        .as_deref()
        .is_some_and(|label| crate::pairs::check_label(label).is_ok() && crate::pairs::stored(label).is_ok());
    Some(run(args, set_of(args.derp, args.pair_file.is_some(), stored), err))
}

/// Each check that needs no network, done.
struct Ready {
    label: String,
    key: podssh_relay::identity::file::Key,
    door: Door,
    /// The DERP road's servers, with `--derp`.
    servers: Option<Vec<Server>>,
    trust: Trust,
    /// The pair's road: the pair, and whether it came from the store; or why
    /// there is none.
    pair: Result<(Pair, bool), String>,
    /// Whether the pair's road was asked: a pair that is missing is said then.
    pair_asked: bool,
    /// The edge inside WARP's tunnel first (`--warp`).
    warp: bool,
    /// The server of its record: n0's, or the one of PODSSH_IROH_PKARR (T-445, Q81).
    record: Option<crate::node_record::Named>,
}

/// The flags that no road of this node carries: the first one given.
fn not_here(args: &NodeArgs) -> Option<&'static str> {
    let each = [
        (args.iroh, "--iroh"),
        (args.iroh_relay.is_some(), "--iroh-relay"),
        (args.plain, "--plain"),
        (args.no_e2e, "--no-e2e"),
    ];
    each.into_iter().find(|(given, _)| *given).map(|(_, flag)| flag)
}

fn prepare(args: &NodeArgs, set: Set) -> Result<Ready, Refusal> {
    let label = args.name.clone().ok_or("missing NAME: the label of a pair (podssh relay pair NAME)")?;
    crate::pairs::check_label(&label)?;
    if let Some(flag) = not_here(args) {
        return Err(Refusal::usage(format!(
            "{flag} is not for a tunnel of Cloudflare's beside serve's other roads, which run the resumable layer \
             and the end-to-end channel"
        )));
    }
    if args.derp_server.is_some() && !args.derp {
        return Err(Refusal::usage("--derp-server is for the DERP road: add --derp"));
    }
    if args.warp && !cfg!(feature = "warp") {
        let message = crate::ssh::cloud::warp::not_built("--warp");
        return Err(Refusal { message, code: crate::exit_codes::EXIT_NOT_IMPLEMENTED });
    }
    if set.derp {
        crate::node_derp::check(args)?;
    }
    let flags = crate::node::key_flags(args)?;
    let place = crate::channel::node_place(&label, flags.key.as_deref(), flags.ephemeral)?;
    // One door for each road: --allow, else the net that names the key.
    let door = crate::node_derp::door_of("--quick-tunnel", WHY_OPEN, flags.allow.as_deref(), &place)?;
    let servers = match set.derp {
        true => Some(crate::ssh::derp::servers(args.derp_server.as_deref())?),
        false => None,
    };
    crate::pins::apply(args.relay_addr.as_deref())?;
    // A pair that `--pair-file` names must be good; a stored one may have
    // expired since the dispatch, and the other roads then serve alone.
    let pair = match (&args.pair_file, set.pair) {
        (Some(file), _) => Ok((crate::pairs::usable(crate::pairs::from_file(file)?, &label)?, false)),
        (None, true) => crate::pairs::stored(&label).map(|pair| (pair, true)).map_err(|refusal| refusal.message),
        (None, false) => Err(format!("no usable pair is stored under {label}")),
    };
    crate::pairs::online()?;
    crate::node_transit::check()?; // PODSSH_TRANSIT (T-436), before anything connects
    let record = crate::node_record::named()?;
    let trust = crate::pairs::trust(args.ca_file.as_deref());
    // The key is made only once each check passed; one for this run only
    // stays across an upgrade in place (T-679).
    let key = crate::node_upgrade::parts::node_key(&place)?;
    crate::node_exit::ready(&label, &key.identity.public())?;
    Ok(Ready { label, key, door, servers, trust, pair, pair_asked: set.pair, warp: args.warp, record })
}

/// Run the node of the roads of `set`; returns the process exit code.
fn run(args: &NodeArgs, set: Set, err: &mut dyn Write) -> i32 {
    let ready = match prepare(args, set) {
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
    // On the heap: Windows gives the main thread 1 MiB of stack.
    let mut code = runtime.block_on(Box::pin(serve(ready, err)));
    // An upgrade whose binary did not start: this one serves its sessions
    // again, from a new start of the roads (T-679).
    while code == crate::node_upgrade::AGAIN {
        code = match prepare(args, set) {
            Ok(ready) => runtime.block_on(Box::pin(serve(ready, err))),
            Err(refusal) => refusal.report("node", err),
        };
    }
    crate::node_health::forget();
    // A session may still be closing; the node has ended, so none is waited for.
    runtime.shutdown_background();
    code
}

/// The roads as the first line names them: the DERP road, the pair's road,
/// then the tunnel; a pair that was asked and is missing is said after them.
fn roads_line(derp: bool, pair: Option<&Result<String, String>>, tunnel: &str) -> String {
    let mut each = Vec::new();
    if derp {
        each.push("the DERP road".to_string());
    }
    if let Some(Ok(pair)) = pair {
        each.push(pair.clone());
    }
    each.push(tunnel.to_string());
    let last = each.pop().unwrap_or_default();
    let roads = match each.is_empty() {
        true => last,
        false => format!("{} and {last}", each.join(", ")),
    };
    match pair {
        Some(Err(why)) => format!("{roads} (no pair's road: {why})"),
        _ => roads,
    }
}

async fn serve(ready: Ready, err: &mut dyn Write) -> i32 {
    let Ready { label, key, door, servers, trust, pair, pair_asked, warp, record } = ready;
    // serve's keys, and its roads' settings, read again on SIGHUP, which
    // `serve reload NAME` finds by the lock taken here (T-855, T-1076).
    let _hangups = crate::node_serve::hangups();
    let say: derp::Say = {
        let label = label.clone();
        Arc::new(move |line: String| {
            podssh_ssh::err_line!("podssh node: {label}: {line}");
            crate::detach::on_line("node", &line);
        })
    };
    let kept = match (&key.path, key.made) {
        (None, _) => "a key for this run only: each ticket lasts as long as the run".to_string(),
        (Some(path), true) => format!("a new key, in {}", path.display()),
        (Some(path), false) => format!("in {}", path.display()),
    };
    // A key that an earlier run kept in another user's tree (T-593).
    let note = key.path.as_deref().and_then(podssh_relay::cache::kept_note);
    let identity = Arc::new(key.identity);
    // Each road's health for `podssh status`, under this node's label.
    crate::node_health::keep(&label);
    let road = match servers {
        Some(servers) => match crate::node_derp::online(&identity, &servers, &trust, say.clone()).await {
            Ok(road) => Some(road),
            Err(refusal) => return refusal.report("node", err),
        },
        None => None,
    };
    // The tunnel: its name is in the first line. Ctrl-C ends a request that
    // waits, with nothing made to undo (T-401).
    let tunnel = match Box::pin(crate::node_tunnel_road::take(&trust, warp, &say)).await {
        Ok(Some(tunnel)) => tunnel,
        Ok(None) => {
            return crate::node_upgrade::or_finish(|| {
                let _ = writeln!(err, "podssh node: {label}: stopped");
                0
            })
            .await
        }
        Err(refusal) => return refusal.report("node", err),
    };
    let through = pair.as_ref().map(|(pair, _)| {
        format!("the pair's road through {} (the pair expires {})", pair.relay.host, crate::pairs::utc(pair.expires_ms))
    });
    let through = through.map_err(Clone::clone);
    let roads = roads_line(road.is_some(), pair_asked.then_some(&through), &tunnel.shown());
    // With no --allow, the net is the door, and the first line says so.
    let by = match &door {
        Door::Allow(_) => String::new(),
        Door::Net(net) => format!("; with no --allow, the members of the net {net} are its door"),
    };
    let shown = crate::node_serve::SHOWN;
    let _ = writeln!(err, "podssh node: {label}: serving {shown} over {roads} until Ctrl-C{by}");
    let public = identity.public();
    let derp_node = match road.is_some() {
        true => format!(", the node derp:{}", public.hex()),
        false => String::new(),
    };
    let _ = writeln!(err, "podssh node: {label}: key {public}{derp_node} ({kept})");
    if let Some(note) = &note {
        let _ = writeln!(err, "podssh node: {label}: {note}");
    }
    if let Some(road) = &road {
        let fleet = servers::fleet_note(road.home());
        let _ = writeln!(err, "podssh node: {label}: home {}, the first DERP server that answered{fleet}", road.home());
        let _ = writeln!(err, "podssh node: {label}: ticket {}", road.ticket);
        if let Some(line) = crate::net::lookup::add_line_unless_held(&label, &public, &road.ticket) {
            let _ = writeln!(err, "podssh node: {label}: {line}");
        }
    }
    if let Door::Allow(allow) = &door {
        let _ = writeln!(err, "podssh node: {label}: {}", crate::channel::who_may(Some(allow.as_path())));
    }
    if let Some(line) = crate::net::admit::line(&public) {
        let _ = writeln!(err, "podssh node: {label}: {line}");
    }
    // Its record names its DERP home and the tunnel (T-445).
    let line = |words: String| {
        let _ = writeln!(err, "podssh node: {label}: {words}");
    };
    let (_record, tell) = crate::node_record::alone(record, &identity, &trust, say.clone(), line);
    let road = road.map(|road| road.telling(tell.clone()));
    // A quick tunnel's name is the node's answer, the one line on stdout, and
    // its record's: both once the edge registered it (T-1178).
    if let Some(url) = tunnel.url() {
        let (tell, host, say) = (tell.clone(), tunnel.tunnel.hostname.clone(), say.clone());
        let done: Box<dyn FnOnce() + Send> = Box::new(move || {
            tell.quick(&host);
            say(format!("the tunnel's road: Cloudflare's edge registered it; it serves at {url}"));
            podssh_ssh::out_line!("{url}");
        });
        *tunnel.first.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(done);
    }
    // The channel of T-088 on each road, with this node's key and its door.
    let allow = match door {
        Door::Allow(path) => Some(path),
        Door::Net(_) => None,
    };
    // Grants used once (T-226), and the person of --ask (T-638).
    let redeem = crate::grants::door(&label, public, allow.clone());
    let (admit, _) = crate::net::admit::doors(allow, public, true);
    let channel = e2e::node(identity.clone(), admit, say.clone(), redeem, crate::node_ask::gate());
    let tunnel = Some(tunnel);
    let both = crate::node_derp_roads::Both { label: label.clone(), pair, trust, say, channel, road, tell, tunnel };
    Box::pin(crate::node_derp_roads::run(both, crate::node_derp_roads::Opens::Serve)).await;
    // An upgrade's handover ends this binary; else the stop's line.
    crate::node_upgrade::or_finish(|| {
        let _ = writeln!(err, "podssh node: {label}: stopped");
        0
    })
    .await
}

#[cfg(test)]
#[path = "node_serve_roads_tests.rs"]
mod tests;
