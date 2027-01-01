//! The DERP road and the pair's road of one node at once (T-379, T-164),
//! apart from `node_derp` for its length. Each road runs its own loop of
//! reconnection: the DERP road calls its home again, or the next server of
//! its list, and the pair's road takes a socket of the relay again; both
//! share one keeper, so that a session made on one road resumes on the
//! other, and the node stays reachable on one road while the other connects
//! again. The transit relay's road (T-436) and croc's (T-694) go beside the
//! pair's road. Each session reaches TARGET, or `podssh serve NAME` in this
//! process (T-1075), whose layer then names `keep.v1` where serve keeps
//! shells; serve NAME may hold a tunnel of Cloudflare's beside them too
//! (`node_tunnel_road`), with or without the DERP road
//! (`node_serve_roads`). Each road's health goes to `podssh status`
//! (`node_health`).

use std::future::Future;
use std::sync::Arc;

use podssh_relay::derp;
use podssh_relay::e2e::{self, ends};
use podssh_relay::pair::Pair;
use podssh_relay::reverse::routes::{Route, Routes};
use podssh_relay::reverse::{self, Handler, Layered, NodeConfig, Wire};
use podssh_relay::session::pipe::Pipe;
use podssh_relay::session::{Settings, KEEP};
use podssh_ws::{ProxyChoice, Trust};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::watch;

use crate::node::DIAL_LIMIT;
use crate::node_derp::Online;
use crate::node_health::start::Start;
use crate::node_health::{DERP, PAIR, TUNNEL};
use crate::relay_settings::Refusal;

/// The DERP road's features with `keep.v1`, for serve NAME where it keeps
/// shells (T-159): the road's own, `derp::FEATURES`, then the one more.
const DERP_SHELL: &[&str] = &["replay.v1", "heartbeat.v1", KEEP];

/// What each session of the node reaches.
pub(crate) enum Opens {
    /// TARGET, or the route that the operator named, dialled once the
    /// operator's key is let in.
    Tcp { first: Route, roost: bool, routes: Option<Routes> },
    /// podssh serve in this process: a pipe for each session (T-1075).
    Serve,
}

/// What the roads share: the node's label, its pair or why it has none,
/// the trust, its lines, its end of the channel, its DERP road online, the
/// keeper of its record, and a tunnel of Cloudflare's beside them.
pub(crate) struct Both {
    pub label: String,
    pub pair: Result<(Pair, bool), String>,
    pub trust: Trust,
    pub say: derp::Say,
    pub channel: ends::Node,
    /// None where serve NAME holds a tunnel beside the pair's road alone.
    pub servers: Option<Vec<derp::Server>>,
    pub tell: crate::node_record::Tell,
    /// serve NAME's tunnel of Cloudflare's, beside the others (T-1075).
    pub tunnel: Option<bool>,
    /// The line of the first road that stands.
    pub serving: crate::node_health::start::Serving,
}

/// The layer of each road: the pair's road's, the DERP road's, a tunnel's.
struct Layers {
    pair: Settings,
    derp: Settings,
    tunnel: Settings,
}

/// Serve the roads until Ctrl-C, an upgrade (T-679), or until each ended
/// by itself; the refusal of a start at which no road stood (T-1377).
pub(crate) async fn run(both: Both, opens: Opens) -> Result<(), Refusal> {
    match opens {
        Opens::Tcp { first, roost, routes } => {
            let (host, port) = (first.host, first.port);
            let handler = reverse::tcp::handler(host.clone(), port, DIAL_LIMIT, roost);
            let target = move || {
                let host = host.clone();
                async move { reverse::tcp::dial_target(&host, port, DIAL_LIMIT, roost).await }
            };
            let tunnel = crate::layered::settings().off_the_pair();
            let layers = Layers { pair: crate::layered::settings(), derp: crate::node_derp::settings(), tunnel };
            Box::pin(serve(both, handler, target, routes, layers)).await
        }
        Opens::Serve => {
            let (pair, tunnel) = (crate::node_serve::layer(), crate::node_serve::layer().off_the_pair());
            let layers = Layers { pair, derp: derp_layer(crate::node_serve::keeps()), tunnel };
            Box::pin(serve(both, crate::node_serve::Sessions, crate::node_serve::pipe, None, layers)).await
        }
    }
}

/// The DERP road's layer: with `keep.v1` where serve keeps shells.
pub(crate) fn derp_layer(keeps: bool) -> Settings {
    match keeps {
        true => Settings { features: DERP_SHELL, ..crate::node_derp::settings() },
        false => crate::node_derp::settings(),
    }
}

/// The roads, with `handler` opening each session of the pair's road and
/// of a tunnel, and `target` each one of the DERP road, under the layers of
/// `layers`.
async fn serve<H, T, F, A>(
    both: Both,
    handler: H,
    target: T,
    routes: Option<Routes>,
    layers: Layers,
) -> Result<(), Refusal>
where
    H: Handler,
    T: Fn() -> F + Clone + Send + Sync + 'static,
    F: Future<Output = Result<A, String>> + Send + 'static,
    A: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let Both { label, pair, trust, say, channel, servers, tell, tunnel, serving } = both;
    let Layers { pair: layer, derp: derp_layer, tunnel: tunnel_layer } = layers;
    let handler = Arc::new(handler);
    // Each session of either road is a pipe (T-164): the target is reached
    // once the operator's key is let in.
    let open = {
        let (channel, routes) = (Some(channel.clone()), routes.clone());
        move || {
            let (target, channel, routes) = (target.clone(), channel.clone(), routes.clone());
            async move { crate::channel::piped_by(channel, routes, target).await }
        }
    };
    let budget = reverse::layered::NODE_BUDGET;
    // The upgrade's keeper, for each road of the node: the sessions of the
    // binary before this one, and those that go to the next (T-679).
    let keeper = crate::node_upgrade::channel_keeper(&channel, derp_layer.resume_deadline);
    crate::node_upgrade::lines(say.clone());
    // The transit relay of Q65 for the pair's operators (T-436), and croc's
    // relay road (T-694), the last, beside the pair's road and with its keeper.
    let transit = match (&pair, crate::node_transit::url()) {
        (Ok((pair, stored)), Some(url)) => crate::node_transit::road(&label, pair, *stored, &trust, url, say.clone()),
        _ => None,
    };
    let mut others =
        crate::node_croc::beside(&label, pair.as_ref().ok().map(|(p, s)| (p, *s)), &trust, say.clone()).telling(&tell);
    let croc = others.croc.take();
    let fallbacks = transit.is_some() || croc.is_some();
    let other_open = open.clone();
    let start = Start::new(
        say.clone(),
        &[
            (PAIR, pair.is_ok()),
            (DERP, servers.is_some()),
            (TUNNEL, tunnel.is_some()),
            ("transit", transit.is_some()),
            ("croc", croc.is_some()),
        ],
    )
    .with_serving(serving)
    // serve NAME's pair beside a tunnel waits for the network of a host that starts, with no supervisor.
    .waiting(pair.is_ok() && tunnel.is_some() && servers.is_none());
    let fallback_open = |name| {
        let (open, start) = (open.clone(), start.clone());
        move || {
            let (pipe, start) = (open(), start.clone());
            async move {
                let stream = pipe.await?;
                start.fallback_session(name);
                Ok(stream)
            }
        }
    };
    let (transit_open, croc_open) = (fallback_open("transit"), fallback_open("croc"));
    let (stop, stopped) = watch::channel(false);
    let until_stopped = |mut stopped: watch::Receiver<bool>| async move {
        let _ = stopped.wait_for(|stop| *stop).await;
    };
    // A tunnel of Cloudflare's, with the same keeper and channel (T-1075):
    // each visitor a session of the pair's handler, under the layer.
    let tunnel_road = {
        let (inner, routes) = (handler.clone(), routes.clone());
        let piped = crate::channel::Piped { inner, channel: Some(channel.clone()), routes };
        let (say, stopped, keeper) = (say.clone(), stopped.clone(), keeper.clone());
        let (trust, start, tell) = (trust.clone(), start.clone(), tell.clone());
        async move {
            let Some(warp) = tunnel else { return };
            let layered: Arc<dyn Handler<Stream = Pipe>> =
                Arc::new(Layered::with_keeper(piped, tunnel_layer, budget, keeper));
            crate::node_tunnel_road::run(warp, trust, layered, say, stopped, start, tell).await;
        }
    };
    let derp_road = async {
        let Some(servers) = servers else { return };
        let run = async {
            let road = acquire(&label, &channel, &servers, &trust, &say, &start).await;
            road.telling(tell).serve(derp_layer, budget, open, keeper.clone()).await;
        };
        tokio::select! {
            () = Box::pin(run) => {}
            () = until_stopped(stopped.clone()) => {}
        }
    };
    let pair_road = async {
        let Ok((pair, stored)) = pair else { return };
        let channel_say = e2e::say(&channel);
        // The pair's road's health, from its own lines (T-1075).
        let road_say = start.pair_lines(&label, true);
        let proxy = ProxyChoice::FromEnvironment;
        let (repair, expiry) = crate::node_expiry::watch(&label, &pair, stored, channel_say.clone(), &trust);
        crate::relay_layer::pair_offer::read(&pair.relay, &trust).await;
        let mut config = NodeConfig {
            pair,
            label: stored.then(|| label.clone()),
            trust: &trust,
            ctx: &podssh_relay::context::of(&proxy),
            timeout: crate::pairs::REQUEST_LIMIT,
            settings: reverse::Settings { rejoin: layer.resume_deadline, ..reverse::settings() },
            repair,
            wire: Wire::Tls,
            say: Some(&*road_say),
        };
        let piped = crate::channel::Piped { inner: handler, channel: Some(channel.clone()), routes };
        let layered = Layered::with_keeper(piped, layer, budget, keeper.clone());
        let pair_run = Box::pin(start.pair(&label, &mut config, Arc::new(layered), stopped.clone()));
        let mut pair_run = Box::pin(crate::node_croc::alongside(pair_run, others, other_open, keeper.clone()));
        let last = async {
            start.after_primary().await;
            let waiting = Box::pin(std::future::pending::<()>());
            let croc = crate::node_croc::with_croc(waiting, croc, croc_open, keeper.clone());
            let serve = crate::node_transit::alongside(Box::pin(croc), transit, transit_open, keeper.clone());
            tokio::pin!(serve);
            tokio::select! {
                () = &mut serve => {}
                () = tokio::time::sleep(crate::pairs::REQUEST_LIMIT), if fallbacks => {
                    start.fallback_limit();
                    serve.await;
                }
            }
        };
        let exit = tokio::select! {
            exit = &mut pair_run => exit,
            () = last => pair_run.await,
        };
        start.fallback_limit();
        expiry.abort();
        start.pair_ended(&label, exit);
    };
    // Until Ctrl-C, an upgrade (T-679), or until each road ended by itself.
    let roads = async { tokio::join!(derp_road, pair_road, tunnel_road) };
    tokio::pin!(roads);
    tokio::select! {
        reason = start.refusal() => return Err(reason),
        _ = &mut roads => return start.ended(),
        () = crate::node_upgrade::stop() => {
            let _ = stop.send(true);
            roads.await;
        }
    }
    Ok(())
}

/// The DERP road's home, however long it takes (T-1377), and its lines: one
/// attempt is a sweep of the whole list. From then on pod-derp's own loop
/// connects again and moves.
pub(crate) async fn acquire(
    label: &str,
    channel: &ends::Node,
    servers: &[derp::Server],
    trust: &Trust,
    say: &derp::Say,
    start: &Start,
) -> Online {
    let road = start
        .acquire(DERP, || crate::node_derp::online(&channel.identity, servers, trust, say.clone(), start.clone()))
        .await;
    start.serves(DERP);
    let home = road.home();
    let fleet = derp::servers::fleet_note(home);
    say(format!("home {home}, the first DERP server that answered{fleet}"));
    say(format!("ticket {}", road.ticket));
    let public = channel.identity.public();
    if let Some(line) = crate::net::lookup::add_line_unless_held(label, &public, &road.ticket) {
        say(line);
    }
    road
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The DERP road's layer of serve names each feature of the road and
    /// `keep.v1`, and nothing else; with no shells kept, the road's own.
    #[test]
    fn the_derp_layer_of_serve_is_the_road_s_features_and_keep() {
        assert_eq!(&DERP_SHELL[..derp::FEATURES.len()], derp::FEATURES);
        assert_eq!(DERP_SHELL.len(), derp::FEATURES.len() + 1);
        assert_eq!(derp_layer(true).features, DERP_SHELL);
        assert_eq!(derp_layer(false).features, derp::FEATURES);
    }
}
