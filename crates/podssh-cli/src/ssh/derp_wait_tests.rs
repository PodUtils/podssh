//! The tests of podssh's glue over pod-derp's bound of a link: the dialer
//! that podssh makes has the bound, each server missed reaches `-v`, and the
//! road's lines and order. pod-derp's own tests hold the rules of the bound
//! (`derp_bound.rs` of PodUtils/podcrates).

use std::pin::Pin;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use pod_derp::standin::StandIn;
use podssh_relay::derp::client::MISSED;
use podssh_relay::derp::link::OPEN_LIMIT;
use podssh_relay::derp::Key;
use podssh_relay::identity::PublicKey;
use podssh_relay::session::race::{in_turn, Start};
use pod_core::Class;
use tokio::io::{AsyncRead, AsyncWriteExt};

use super::*;

/// The limit of the tests with a stand-in: far under pod-derp's 6 s at one
/// server, so a road that ends near it ended by the dialer's bound.
const SHORT: Duration = Duration::from_secs(2);

/// What the dialer said for `-v`, a line each.
type Heard = Arc<Mutex<Vec<String>>>;

/// A dialer of a node that is not at the stand-in DERP server, made as
/// podssh makes each with [`bounded`], with `bound`; three servers, which
/// pod-derp alone would try 6 s each. The stand-in drops each packet to the
/// node as derper drops one to a key it does not know, unless `not_here`.
fn offline(bound: Duration, not_here: bool) -> (Arc<StandIn>, Dialer, Heard) {
    let standin = StandIn::new(0);
    standin.not_here.store(not_here, Ordering::SeqCst);
    let list = vec![StandIn::server(), Server::parse("derp2.test").unwrap(), Server::parse("derp3.test").unwrap()];
    let ticket = Ticket { node: PublicKey([7; 32]), derp: Key([9; 32]), server: StandIn::server() };
    let heard = Heard::default();
    let sink = heard.clone();
    let say: podssh_relay::derp::Say = Arc::new(move |line: String| sink.lock().unwrap().push(line));
    let dialer = bounded(&ticket, &list, standin.dial(), say, bound).expect("entropy for this run's key");
    (standin, dialer, heard)
}

/// The bound that each dialer of podssh has: the home server keeps its
/// whole wait, and a live login (under 1.5 s) is far inside.
#[test]
fn the_bound_lets_the_home_server_have_its_whole_wait() {
    assert!(FIRST_ANSWER > OPEN_LIMIT * 2, "{FIRST_ANSWER:?} against {OPEN_LIMIT:?}");
}

/// The road to an offline node ends at the bound, with pod-derp's line,
/// while pod-derp with no bound would still be at the first of its three
/// servers; `-v` heard the server that the bound cut.
#[tokio::test]
async fn an_offline_node_at_a_stand_in_server_ends_the_derp_road_at_the_bound() {
    let (standin, dialer, heard) = offline(SHORT, false);
    let started = tokio::time::Instant::now();
    // `Link` has no `Debug`, so no `expect_err`.
    let Err(why) = first(&dialer, Bound::OWN).await else { panic!("no node answers") };
    let took = started.elapsed();
    assert!(took >= SHORT && took < OPEN_LIMIT, "ended in {took:?}");
    assert!(why.contains("derp.test or the servers after it in 2 s: it may be offline"), "{why}");
    assert!(standin.logins.load(Ordering::SeqCst) >= 1, "the server was reached");
    let heard = heard.lock().unwrap().clone();
    assert!(heard.iter().any(|line| line.contains("derp.test") && line.contains("bound")), "-v: {heard:?}");
    dialer.close().await;
}

/// `ConnectTimeout` of the run takes the bound of the wait when it is the
/// smaller (T-1278), and the line says which bound ended it: one table of the
/// limits and of the words, for the class that the bound's end has.
#[test]
fn connect_timeout_bounds_the_wait_when_it_is_under_the_road_s_own() {
    let secs = |n| Some(Duration::from_secs(n));
    // (ConnectTimeout, the limit, whether ConnectTimeout set it)
    for (connect, limit, by_it) in [
        (None, FIRST_ANSWER, false),
        (secs(1), Duration::from_secs(1), true),
        (secs(14), Duration::from_secs(14), true),
        (secs(15), FIRST_ANSWER, false),
        (secs(60), FIRST_ANSWER, false),
        (secs(86_400), FIRST_ANSWER, false),
    ] {
        let bound = Bound::of(connect);
        assert_eq!((bound.limit, bound.by_connect_timeout()), (limit, by_it), "{connect:?}");
        assert!(bound.limit <= FIRST_ANSWER, "{connect:?}");
        assert!(connect.is_none_or(|c| bound.limit <= c), "never past ConnectTimeout: {connect:?}");
    }
    let line = || "the node did not answer through derp.test in 1 s: it may be offline".to_string();
    assert!(Bound::of(secs(1)).tagged(Class::Timeout, line()).ends_with(" (ConnectTimeout)"));
    let own = Bound::of(secs(60)).tagged(Class::Timeout, line());
    assert!(own.ends_with("(the road's own bound of 15 s; ConnectTimeout is 60 s)"), "{own}");
    assert_eq!(Bound::of(None).tagged(Class::Timeout, line()), line(), "no ConnectTimeout, nothing to add");
    for class in [Class::NotFound, Class::Unavailable] {
        assert_eq!(Bound::of(secs(1)).tagged(class, line()), line(), "{class:?}: the bound did not end it");
    }
    assert_eq!(Bound::OWN, Bound::of(None));
}

/// A dialer made under `ConnectTimeout` of 1 s ends the road at 1 s, with
/// pod-derp's line and the bound that ended it, though its own is 15 s.
#[tokio::test]
async fn an_offline_node_ends_the_derp_road_at_connect_timeout() {
    let bound = Bound::of(Some(Duration::from_secs(1)));
    let (_standin, dialer, _) = offline(bound.limit, false);
    let started = tokio::time::Instant::now();
    let Err(why) = first(&dialer, bound).await else { panic!("no node answers") };
    let took = started.elapsed();
    assert!(took >= bound.limit && took < SHORT, "ended in {took:?}");
    assert!(why.contains("in 1 s: it may be offline") && why.ends_with("(ConnectTimeout)"), "{why}");
    dialer.close().await;
}

/// A `NOT_HERE` of the ticket's own server ends the road at once, with one
/// line that says the node is not at its home, and `-v` names the server.
#[tokio::test]
async fn not_here_at_the_home_server_ends_the_derp_road_at_once() {
    let (standin, dialer, heard) = offline(FIRST_ANSWER, true);
    let started = tokio::time::Instant::now();
    let Err(why) = first(&dialer, Bound::OWN).await else { panic!("no node answers") };
    assert!(started.elapsed() < SHORT, "ended in {:?}", started.elapsed());
    assert!(why.contains("not connected to its DERP server derp.test") && why.contains("offline"), "{why}");
    assert_eq!(standin.logins.load(Ordering::SeqCst), 1, "no other server was tried");
    let heard = heard.lock().unwrap().clone();
    assert!(heard.iter().any(|line| line.contains("derp.test") && line.contains("NOT_HERE")), "-v: {heard:?}");
    dialer.close().await;
}

/// pod-derp's event of a server missed is the kind that its glue passes on:
/// each event goes to `-v`, so no kind of it is filtered out here.
#[test]
fn each_event_of_the_dialer_reaches_the_lines_of_v() {
    let heard = Heard::default();
    let sink = heard.clone();
    let events = podssh_relay::derp::events(Arc::new(move |line: String| sink.lock().unwrap().push(line)));
    events.event(pod_core::Event::info(MISSED, "DERP server derp.test: no link: refused"));
    assert_eq!(*heard.lock().unwrap(), vec!["DERP server derp.test: no link: refused".to_string()]);
}

type Reads = Box<dyn AsyncRead + Unpin + Send>;
type Going<'a> = Pin<Box<dyn std::future::Future<Output = Result<Reads, String>> + Send + 'a>>;

/// In the order of `node://NAME`, the DERP road that ran out counts as
/// failed: the road after it, a fallback that starts only then, is asked
/// and carries the session.
#[tokio::test]
async fn the_next_road_is_asked_once_the_derp_road_s_bound_ran_out() {
    let (_standin, dialer, _) = offline(SHORT, false);
    let (mut near, far) = tokio::io::duplex(64);
    near.write_all(b"\x01").await.expect("the next road's first byte");
    let derp: Going<'_> = Box::pin(async { first(&dialer, Bound::OWN).await.map(|link| Box::new(link) as Reads) });
    let next: Going<'_> = Box::pin(async move { Ok(Box::new(far) as Reads) });
    let started = tokio::time::Instant::now();
    let roads = vec![(Start::After(Duration::ZERO), derp), (Start::WhenAllFailed, next)];
    let Ok((won, _)) = in_turn(roads).await else { panic!("the next road answers") };
    let took = started.elapsed();
    assert_eq!(won.at, 1, "the road after the DERP road carried it");
    assert!(took >= SHORT && took < OPEN_LIMIT, "the next road started at the bound: {took:?}");
    drop(near);
    dialer.close().await;
}
