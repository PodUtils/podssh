//! The quick tunnel's relay leg (T-1158), against the stand-in edge of
//! T-300. The race takes it last: a host that reaches the edge over UDP or
//! TCP 7844 never starts it, and a host that reaches the relay alone
//! registers over it, after a silent road's stagger too. Its budget's spend
//! is said at once: the next connection registers under the other index of
//! the pair while the spent one drains, and the node ends the spent one at
//! its drain's end, as the edge sends no GOAWAY for it.

#![cfg(feature = "quick")]

mod quick_harness;

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bytes::Bytes;
use h2::RecvStream;
use podssh_relay::quick::edge_relay;
use podssh_relay::quick::keep::{self, Keep, Made, Plan, Roads};
use podssh_relay::quick::roads::{self, Link, Road, Spend, Spent};
use podssh_ws::frame::{self, Frame, Role};
use quick_harness::*;
use tokio::io::DuplexStream;
use tokio::sync::{mpsc, oneshot, watch};
use tokio::time::timeout;

type Echo = Pin<Box<dyn Future<Output = ()> + Send>>;
type Lines = Arc<Mutex<Vec<String>>>;
/// The edge's ends of a control stream.
type Control = (h2::SendStream<Bytes>, RecvStream);

/// The drain of the test's spent leg: long enough for a visitor's echo.
const TEST_DRAIN: Duration = Duration::from_secs(3);

/// How a road of the table goes.
#[derive(Clone, Copy, Debug)]
enum Goes {
    Fails(&'static str),
    Registers,
    Silent,
}

/// A road `name` that goes as `goes`, `started` set once its dial runs:
/// one that registers gives the test's edge its end of a pipe, the relay
/// leg's with a budget that is never spent.
fn road(name: &'static str, goes: Goes, edges: mpsc::UnboundedSender<DuplexStream>, started: Arc<AtomicBool>) -> Road {
    let dial = async move {
        started.store(true, Ordering::SeqCst);
        match goes {
            Goes::Fails(why) => Err(why.to_string()),
            Goes::Silent => std::future::pending::<Result<Link, String>>().await,
            Goes::Registers => {
                let (node_io, edge_io) = tokio::io::duplex(1 << 20);
                edges.send(edge_io).map_err(|_| "the test is gone".to_string())?;
                let io = Box::new(node_io);
                Ok(match name == edge_relay::ROAD {
                    true => Link::Bounded { io, spent: Box::pin(std::future::pending::<Spend>()) },
                    false => Link::Http2(io),
                })
            }
        }
    };
    Road { name, dial: Box::pin(dial) }
}

/// The test's edge: each connection that a road dialed, registered and held
/// open until the test ends.
fn edge(mut at_edge: mpsc::UnboundedReceiver<DuplexStream>) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        while let Some(io) = at_edge.recv().await {
            tokio::spawn(async move {
                let Ok((mut client, connection)) = h2::client::handshake(io).await else { return };
                tokio::spawn(connection);
                let control = register_edge(&mut client).await;
                // Held: their end would be the connection's.
                let _held = (client, control);
                std::future::pending::<()>().await
            });
        }
    })
}

/// One rule for each host: the race keeps the first road that registers in
/// the order QUIC, HTTP/2, WARP, then the relay leg, and the relay leg
/// starts only where each road before it failed or stayed silent past the
/// stagger.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_relay_leg_starts_only_where_no_road_before_it_registered() {
    use Goes::{Fails, Registers, Silent};
    let (quic, h2, relay) = (roads::QUIC, roads::HTTP2, edge_relay::ROAD);
    let probe = Fails("UDP to the edge got no answer to a QUIC packet");
    let warp = Fails("a build with the feature warp reaches the edge inside WARP's tunnel too");
    let refused = Fails("connection refused");
    // (host, QUIC, HTTP/2, WARP and the relay leg, the road kept, the relay leg started)
    let cases: [(&str, [Goes; 4], Option<&str>, bool); 5] = [
        ("UDP reaches the edge", [Registers, Silent, warp, Registers], Some(quic), false),
        ("TCP 7844 reaches the edge", [probe, Registers, warp, Registers], Some(h2), false),
        ("TCP 7844 refused, the relay reached", [probe, refused, warp, Registers], Some(relay), true),
        ("TCP 7844 dropped, the relay reached", [probe, Silent, warp, Registers], Some(relay), true),
        ("no road, the relay refused", [probe, refused, warp, Fails("403 not in the ALLOW list")], None, true),
    ];
    for (host, goes, kept, relay_started) in cases {
        let (edges, at_edge) = mpsc::unbounded_channel();
        let held = edge(at_edge);
        let started = Arc::new(AtomicBool::new(false));
        let names = [quic, h2, "WARP", relay];
        let list = names
            .iter()
            .zip(goes)
            .map(|(&name, goes)| {
                let started = match name == relay {
                    true => started.clone(),
                    false => Arc::new(AtomicBool::new(false)),
                };
                road(name, goes, edges.clone(), started)
            })
            .collect();
        let (all, stopped) = watch::channel(false);
        let visit: fn(DuplexStream) -> Echo = |stream| Box::pin(echo(stream));
        let race = timeout(LIMIT, roads::race(list, Arc::new(connector()), 0, visit, stopped)).await.expect(host);
        assert_eq!(race.kept.as_ref().map(|serving| serving.road), kept, "{host}");
        assert_eq!(started.load(Ordering::SeqCst), relay_started, "{host}: the relay leg started");
        if goes[1].is_silent() && kept == Some(relay) {
            assert_eq!(race.silent, [h2], "{host}: the silent road gave way after its stagger");
        }
        if kept.is_none() {
            let last = race.failed.last().map(|(road, why)| format!("{road}: {why}"));
            assert_eq!(last.as_deref(), Some("HTTP/2 through the relay: 403 not in the ALLOW list"), "{host}");
        }
        let _ = all.send(true);
        held.abort();
    }
}

impl Goes {
    fn is_silent(&self) -> bool {
        matches!(self, Goes::Silent)
    }
}

/// The node's roads for `keep`: the relay leg alone, whose first link's
/// budget is spent at the test's word and each later one's never; each
/// dial gives the test the race's plan and the edge's end of a pipe.
fn relay_alone(edges: mpsc::UnboundedSender<(Plan, DuplexStream)>, word: oneshot::Receiver<Spend>) -> Roads {
    let first = Arc::new(Mutex::new(Some(word)));
    Arc::new(move |plan: Plan| -> Made {
        let (edges, first) = (edges.clone(), first.clone());
        let dial = async move {
            let (node_io, edge_io) = tokio::io::duplex(1 << 20);
            edges.send((plan, edge_io)).map_err(|_| "the test is gone".to_string())?;
            let word = first.lock().unwrap().take();
            let spent: Spent = match word {
                Some(word) => Box::pin(async move { word.await.expect("the test's word") }),
                None => Box::pin(std::future::pending()),
            };
            Ok::<Link, String>(Link::Bounded { io: Box::new(node_io), spent })
        };
        Box::pin(async move { vec![Road { name: edge_relay::ROAD, dial: Box::pin(dial) }] })
    })
}

/// The edge's side of a connection that the node dialed: HTTP/2's handshake
/// and the registration; the client, the ends of the control stream, and the
/// index that the registration named.
async fn edge_of(io: DuplexStream) -> (h2::client::SendRequest<Bytes>, Control, u8) {
    let (mut client, connection) = h2::client::handshake(io).await.unwrap();
    tokio::spawn(connection);
    let (to_node, from_node, sent) = register_edge(&mut client).await;
    (client, (to_node, from_node), conn_index_of(&sent))
}

/// A visitor's message on its stream `out`, masked as a client's, and its
/// echo on `back`.
async fn echoes(out: &mut h2::SendStream<Bytes>, back: &mut RecvStream, message: &[u8]) {
    let frame = Frame { fin: true, opcode: 0x2, payload: message.to_vec() };
    out.send_data(Bytes::from(frame::encode(&frame, Role::Client, [3, 1, 4, 1])), false).unwrap();
    assert_eq!(read_frame(back).await.payload, message);
}

/// The node's unregistration of a connection, answered.
async fn unregistered(control: &mut Control) {
    let (to_node, from_node) = control;
    assert_eq!(read_exactly(from_node, CALL_UNREGISTER.len()).await, CALL_UNREGISTER);
    to_node.send_data(Bytes::from(empty_return(2)), false).unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_spent_relay_leg_gives_way_at_once_and_is_closed_after_its_drain() {
    let (edges, mut at_edge) = mpsc::unbounded_channel();
    let (spend, word) = oneshot::channel();
    let lines = Lines::default();
    let said = lines.clone();
    let say = Arc::new(move |line: String| said.lock().unwrap().push(line));
    let visit: fn(DuplexStream) -> Echo = |stream| Box::pin(echo(stream));
    let (connector, roads, ready) = (Arc::new(connector()), relay_alone(edges, word), Box::new(|| {}));
    let node = Keep { connector, visit, roads, say, ready, connections: 1 };
    let (stop, stopped) = watch::channel(false);
    let edge = async {
        // The first connection, over the relay leg, and a visitor on it.
        let (plan, io) = timeout(LIMIT, at_edge.recv()).await.unwrap().unwrap();
        assert_eq!(plan, Plan { conn_index: 0, first: None });
        let (mut first, mut first_control, index) = edge_of(io).await;
        assert_eq!(index, 0);
        let (mut out, mut back) = visitor(&mut first).await;
        echoes(&mut out, &mut back, b"before the spend").await;
        // Its budget is spent: the next connection comes at once, under the
        // other index of the pair, and registers while the first is open.
        spend.send(Spend { why: "the test's budget is spent".into(), drain: TEST_DRAIN }).unwrap();
        let (plan, io) = timeout(LIMIT, at_edge.recv()).await.expect("the next connection at once").unwrap();
        assert_eq!(plan, Plan { conn_index: 2, first: Some(edge_relay::ROAD) });
        let (mut second, mut second_control, index) = edge_of(io).await;
        assert_eq!(index, 2);
        // The first connection's visitor goes on while it drains.
        echoes(&mut out, &mut back, b"while it drains").await;
        // At the drain's end the node unregisters it, with no GOAWAY of the
        // edge's; the second serves on.
        unregistered(&mut first_control).await;
        let (mut out2, mut back2) = visitor(&mut second).await;
        echoes(&mut out2, &mut back2, b"on the next connection").await;
        stop.send(true).unwrap();
        unregistered(&mut second_control).await;
    };
    let (ended, ()) = tokio::join!(timeout(LIMIT, keep::keep(node, stopped)), edge);
    ended.expect("the end in time").expect("a stop is no failure");
    let lines = lines.lock().unwrap();
    let spent = "the test's budget is spent: a new connection now; its visitors stay up to 3 s";
    assert!(lines.iter().any(|line| line == spent), "{lines:?}");
    let next = "connection 2: registered at Cloudflare's msp01, over HTTP/2 through the relay";
    assert!(lines.iter().any(|line| line.starts_with(next)), "{lines:?}");
    let closed = "the drain of its connection over HTTP/2 through the relay is over: closed";
    assert!(lines.iter().any(|line| line == closed), "{lines:?}");
}
