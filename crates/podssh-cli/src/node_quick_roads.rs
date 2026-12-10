//! The roads of a quick tunnel's node to the edge (T-400), made for each race.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use podssh_relay::quick::keep::{Made, Plan, Roads, Say};
use podssh_relay::quick::roads::{self, Link, Road};
use podssh_relay::quick::{edge, edge_relay, quic};
use podssh_ws::ProxyChoice;
use tokio::sync::Mutex;

use crate::node_warp::WarpRoad;

/// The roads to the edge for one race, as `plan` asks: QUIC where no proxy
/// stands in its way, as a proxy carries no UDP (T-301), HTTP/2, then HTTP/2
/// inside WARP's tunnel, WARP's first with `--warp`, and last HTTP/2 through
/// the relay (T-1158); the road that won the last race first; each to the
/// edge's regions in the order of the connection's index (T-402). The edge
/// is asked for at each race, and its fixed names are said once a run, as
/// `podssh node` has no -v (T-339); so is why strict ECH holds no road back
/// (T-1262).
pub(crate) fn edge_roads(proxy: ProxyChoice, warp: WarpRoad, say: Say) -> Roads {
    let over_quic = matches!(podssh_ws::dial::proxy_from_env(edge::regions()[0]), Ok(None));
    let warp_first = warp.first;
    // A test's stand-in of the edge is said, never taken silently (T-1075);
    // it is on this host, where no relay reaches, so the relay leg stays off.
    let stand_in = match edge::for_tests() {
        Some(Ok(stand_in)) => Some(stand_in),
        _ => None,
    };
    if let Some(stand_in) = &stand_in {
        let (host, port, var) = (&stand_in.regions[0], stand_in.port, edge::TEST_EDGE_ENV);
        say(format!("the edge is {host}:{port}, of {var} (for tests only)"));
    }
    // Strict ECH would hold back a road whose hello it cannot seal; none of
    // the edge's is sealed on any road, so the node says why it takes them.
    if let Some(note) = quic::strict_note(podssh_ws::ech::choice()) {
        say(note);
    }
    // The relay's settings, read once a run; one that does not read says so.
    let relay = stand_in.is_none().then(|| crate::quick_leg::dial(&*say)).flatten();
    let warp = Arc::new(Mutex::new(warp));
    let said_fixed = Arc::new(AtomicBool::new(false));
    Arc::new(move |plan: Plan| -> Made {
        let (proxy, warp, say, said_fixed) = (proxy.clone(), warp.clone(), say.clone(), said_fixed.clone());
        let relay = relay.clone();
        Box::pin(async move {
            let found = edge::find(&proxy).await;
            if let Some(why) = &found.fixed {
                if !said_fixed.swap(true, Ordering::SeqCst) {
                    say(format!("{why}; the two names of Cloudflare's documents, port {}", edge::port()));
                }
            }
            let found = found.for_connection(plan.conn_index);
            let mut list = Vec::new();
            if over_quic {
                list.push(roads::quic(found.clone()));
            }
            list.push(roads::http2(proxy, found.clone()));
            let inside = warp_road(warp, found.clone(), say);
            match warp_first {
                true => list.insert(0, inside),
                false => list.push(inside),
            }
            // The relay's leg last (T-1158): a relay hop costs a round trip and
            // a session's cap that no other road pays. It names its own
            // failure in the line of an end with no name (T-1159).
            if let Some(relay) = relay {
                list.push(edge_relay::road(relay, found));
            }
            roads::first_of(&mut list, plan.first);
            list
        })
    })
}

/// HTTP/2 inside WARP's tunnel to `found`: the tunnel opens at its first use,
/// one road at a time, and stays for the node's later connections.
fn warp_road(warp: Arc<Mutex<WarpRoad>>, found: edge::Edge, say: Say) -> Road {
    let dial = async move {
        let io = warp.lock().await.edge(&found, &*say).await?;
        Ok::<Link, String>(Link::Http2(Box::new(io)))
    };
    Road { name: crate::node_warp::ROAD, dial: Box::pin(dial) }
}
