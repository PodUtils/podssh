//! A quick tunnel's node says "ready" only at the edge's first registration
//! (T-1159), against the stand-in edge of T-300: the node prints its name
//! at that call, so a node whose roads all fail has called it never and
//! ends with each road's reason. The planted node that calls ready before
//! its first race fails the first test.

#![cfg(feature = "quick")]

mod quick_harness;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use podssh_relay::quick::keep::{self, Gone, Keep, Made, Plan, Roads};
use podssh_relay::quick::roads::{self, Link, Road};
use quick_harness::*;
use tokio::io::DuplexStream;
use tokio::sync::{mpsc, watch};
use tokio::time::timeout;

type Echo = std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send>>;

/// A race of `fails`, each road with a dial that gave this reason, and
/// after them, with `edges`, a road that reaches the test's edge.
fn roads_of(
    fails: &'static [(&'static str, &'static str)],
    edges: Option<mpsc::UnboundedSender<DuplexStream>>,
) -> Roads {
    Arc::new(move |_: Plan| -> Made {
        let mut list: Vec<Road> = fails
            .iter()
            .map(|&(name, why)| Road { name, dial: Box::pin(async move { Err::<Link, String>(why.into()) }) })
            .collect();
        if let Some(edges) = &edges {
            list.push(stand_in(roads::HTTP2, edges.clone()));
        }
        Box::pin(async move { list })
    })
}

/// A keeper of the test's visits, and the lines that it said.
type Node = (Keep<fn(DuplexStream) -> Echo>, Arc<Mutex<Vec<String>>>);

fn node(roads: Roads, ready: Arc<AtomicBool>) -> Node {
    let lines = Arc::new(Mutex::new(Vec::new()));
    let said = lines.clone();
    let say = Arc::new(move |line: String| said.lock().unwrap().push(line));
    let visit: fn(DuplexStream) -> Echo = |stream| Box::pin(echo(stream));
    let ready = Box::new(move || ready.store(true, Ordering::SeqCst));
    (Keep { connector: Arc::new(connector()), visit, roads, say, ready, connections: 1 }, lines)
}

/// Each set of road failures ends the node with a line that names each road
/// and its reason, and the node never says ready, so it prints no name.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_node_whose_roads_all_fail_ends_with_each_reason_and_never_says_ready() {
    let sets: [&'static [(&'static str, &'static str)]; 3] = [
        &[("QUIC", "no answer to its probe"), ("HTTP/2", "connection refused")],
        &[("HTTP/2", "the proxy refused CONNECT: 403")],
        &[("QUIC", "no answer"), ("HTTP/2", "timed out"), ("WARP", "no tunnel")],
    ];
    for set in sets {
        let ready = Arc::new(AtomicBool::new(false));
        let (node, lines) = node(roads_of(set, None), ready.clone());
        let (_stop, stopped) = watch::channel(false);
        let gone = timeout(LIMIT, keep::keep(node, stopped)).await.expect("the end in time");
        let Err(Gone::Unreached(why)) = gone else { panic!("not Unreached: {gone:?}") };
        for (road, reason) in set {
            assert!(why.contains(&format!("{road}: {reason}")), "{why}");
        }
        assert!(!ready.load(Ordering::SeqCst), "ready said with no registration");
        let lines = lines.lock().unwrap();
        assert!(!lines.iter().any(|line| line.contains("registered at Cloudflare")), "{lines:?}");
    }
}

/// A road that registers after one that failed: ready is said once, after
/// the line of the registration, and the node serves until the stop.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn ready_is_said_after_the_line_of_the_first_registration() {
    let (edges, mut at_edge) = mpsc::unbounded_channel();
    let ready = Arc::new(AtomicBool::new(false));
    let (node, lines) = node(roads_of(&[("QUIC", "no answer")], Some(edges)), ready.clone());
    let (stop, stopped) = watch::channel(false);
    let edge = async {
        let io = timeout(LIMIT, at_edge.recv()).await.unwrap().unwrap();
        let (mut client, connection) = h2::client::handshake(io).await.unwrap();
        tokio::spawn(connection);
        assert!(!ready.load(Ordering::SeqCst), "ready said before the registration");
        let (mut to_node, mut from_node, _) = register_edge(&mut client).await;
        // The registration's step reaches the node's loop a moment later.
        for _ in 0..200 {
            if ready.load(Ordering::SeqCst) {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        assert!(ready.load(Ordering::SeqCst), "no ready after the registration");
        assert!(
            lines.lock().unwrap().iter().any(|line| line.starts_with("registered at Cloudflare's msp01, over HTTP/2")),
            "{:?}",
            lines.lock().unwrap()
        );
        stop.send(true).unwrap();
        assert_eq!(read_exactly(&mut from_node, CALL_UNREGISTER.len()).await, CALL_UNREGISTER);
        to_node.send_data(bytes::Bytes::from(empty_return(2)), false).unwrap();
    };
    let (ended, ()) = tokio::join!(timeout(LIMIT, keep::keep(node, stopped)), edge);
    ended.expect("the end in time").expect("a stop is no failure");
}
