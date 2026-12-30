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
use podssh_relay::session::{Settings, KEEP};
use podssh_ws::{ProxyChoice, Trust};
use tokio::io::{AsyncRead, AsyncWrite, DuplexStream};
use tokio::sync::watch;

use crate::node::DIAL_LIMIT;
use crate::node_derp::Online;
use crate::node_health::{State, PAIR};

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
    pub road: Option<Online>,
    pub tell: crate::node_record::Tell,
    /// serve NAME's tunnel of Cloudflare's, beside the others (T-1075).
    pub tunnel: Option<crate::node_tunnel_road::Beside>,
}

/// The layer of each road: the pair's road's, the DERP road's, a tunnel's.
struct Layers {
    pair: Settings,
    derp: Settings,
    tunnel: Settings,
}

/// Serve the roads until Ctrl-C, an upgrade (T-679), or until each ended
/// by itself.
pub(crate) async fn run(both: Both, opens: Opens) {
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
            Box::pin(serve(both, handler, target, routes, layers)).await;
        }
        Opens::Serve => {
            let (pair, tunnel) = (crate::node_serve::layer(), crate::node_serve::layer().off_the_pair());
            let layers = Layers { pair, derp: derp_layer(crate::node_serve::keeps()), tunnel };
            Box::pin(serve(both, crate::node_serve::Sessions, crate::node_serve::pipe, None, layers)).await;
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
async fn serve<H, T, F, A>(both: Both, handler: H, target: T, routes: Option<Routes>, layers: Layers)
where
    H: Handler,
    T: Fn() -> F + Clone + Send + Sync + 'static,
    F: Future<Output = Result<A, String>> + Send + 'static,
    A: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let Both { label, pair, trust, say, channel, road, tell, tunnel } = both;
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
    let (transit_open, croc_open) = (open.clone(), open.clone());
    let croc =
        crate::node_croc::beside(&label, pair.as_ref().ok().map(|(p, s)| (p, *s)), &trust, say.clone()).telling(&tell);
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
        async move {
            let Some(beside) = tunnel else { return };
            let layered: Arc<dyn Handler<Stream = DuplexStream>> =
                Arc::new(Layered::with_keeper(piped, tunnel_layer, budget, keeper));
            crate::node_tunnel_road::serve(beside, layered, say, stopped).await;
        }
    };
    let derp_road = async {
        let Some(road) = road else { return };
        tokio::select! {
            () = Box::pin(road.serve(derp_layer, budget, open, keeper.clone())) => {}
            () = until_stopped(stopped.clone()) => {}
        }
    };
    let pair_road = async {
        let Ok((pair, stored)) = pair else { return };
        let channel_say = e2e::say(&channel);
        // The pair's road's health, from its own lines (T-1075).
        let road_say = crate::node_health::pair_say(&label, channel_say.clone());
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
        // serve NAME's reload cycles the pair's road onto a new pair (T-1076).
        let until = || until_stopped(stopped.clone());
        let pair_run = Box::pin(crate::serve_cycle::pair_runs(&mut config, Arc::new(layered), until));
        let with_croc = Box::pin(crate::node_croc::alongside(pair_run, croc, croc_open, keeper.clone()));
        let exit = crate::node_transit::alongside(with_croc, transit, transit_open, keeper.clone()).await;
        expiry.abort();
        if let Some((_, why)) = crate::node::ended(&label, exit) {
            crate::node_health::tell(PAIR, State::Ended, Some(&why));
            channel_say(format!("the pair's road ended: {why}; the other roads go on"));
        }
    };
    // Until Ctrl-C, an upgrade (T-679), or until each road ended by itself.
    let roads = async { tokio::join!(derp_road, pair_road, tunnel_road) };
    tokio::pin!(roads);
    tokio::select! {
        _ = &mut roads => {}
        () = crate::node_upgrade::stop() => {
            let _ = stop.send(true);
            roads.await;
        }
    }
    crate::node_health::forget();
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
