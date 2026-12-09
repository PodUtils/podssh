//! The tests of the bound of the node's first answer on the DERP road.

use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use pod_derp::standin::StandIn;
use podssh_relay::derp::link::OPEN_LIMIT;
use podssh_relay::derp::{Key, Server, Ticket};
use podssh_relay::identity::PublicKey;
use podssh_relay::session::race::{in_turn, Start};
use tokio::io::{AsyncRead, AsyncWriteExt};

use super::*;

/// The limit of the tests with a stand-in: far under pod-derp's 6 s at one
/// server, so a road that ends near it ended by podssh's bound.
const SHORT: Duration = Duration::from_secs(2);

fn servers(names: &[&str]) -> Vec<Server> {
    names.iter().map(|name| Server::parse(name).expect("a server")).collect()
}

/// One rule for each way a first link ends: an answer or a refusal in the
/// limit is kept as it is; silence ends at the limit with the line of
/// [`silent`], which names the servers as the dialer tries them.
/// (case, when the attempt ends, what it ends with, what `within` gives)
type Case = (&'static str, Option<u64>, Result<u8, &'static str>, Result<u8, String>);

#[tokio::test(start_paused = true)]
async fn the_first_answer_is_bounded_and_an_answer_or_a_refusal_in_time_is_kept() {
    let limit = FIRST_ANSWER;
    let list = servers(&["derp1.test", "derp2.test"]);
    // (case, when the attempt ends, what it ends with, what `within` gives)
    let table: [Case; 5] = [
        ("answers at once", Some(0), Ok(1), Ok(1)),
        ("answers as a live node does", Some(1), Ok(2), Ok(2)),
        ("answers just inside the limit", Some(14), Ok(3), Ok(3)),
        ("refused first", Some(0), Err("refused"), Err("refused".to_string())),
        ("never answers", None, Ok(4), Err(silent(&list, limit))),
    ];
    for (case, after, ends, expected) in table {
        let started = tokio::time::Instant::now();
        let attempt = async move {
            match after {
                Some(secs) => tokio::time::sleep(Duration::from_secs(secs)).await,
                None => std::future::pending::<()>().await,
            }
            ends.map_err(str::to_string)
        };
        assert_eq!(within(attempt, limit, &list).await, expected, "{case}");
        assert!(started.elapsed() <= limit, "{case}: ended after the limit");
    }
    let line = silent(&list, limit);
    assert_eq!(line, "the node did not answer through derp1.test or the servers after it in 15 s: it may be offline");
    let one = silent(&list[..1], limit);
    assert_eq!(one, "the node did not answer through derp1.test in 15 s: it may be offline");
    // The home server keeps its whole wait; a live login (under 1.5 s) is far inside.
    assert!(FIRST_ANSWER > OPEN_LIMIT * 2, "{FIRST_ANSWER:?} against {OPEN_LIMIT:?}");
}

/// A dialer of a node that is not at the stand-in DERP server, which
/// drops each packet to it as derper drops one to a key it does not know;
/// three servers, which pod-derp would try 6 s each.
fn offline() -> (Arc<StandIn>, Dialer) {
    let standin = StandIn::new(0);
    let list = vec![StandIn::server(), Server::parse("derp2.test").unwrap(), Server::parse("derp3.test").unwrap()];
    let ticket = Ticket { node: PublicKey([7; 32]), derp: Key([9; 32]), server: StandIn::server() };
    let events = podssh_relay::derp::events(Arc::new(|_| {}));
    let dialer = Dialer::with_servers(&ticket, list, standin.dial(), events, podssh_relay::derp::names())
        .expect("entropy for this run's key");
    (standin, dialer)
}

/// The road to an offline node ends at the bound, with its line, while
/// pod-derp alone would still be at the first of its three servers.
#[tokio::test]
async fn an_offline_node_at_a_stand_in_server_ends_the_derp_road_at_the_bound() {
    let (standin, dialer) = offline();
    let started = tokio::time::Instant::now();
    // `Link` has no `Debug`, so no `expect_err`.
    let Err(why) = first_link(&dialer, SHORT).await else { panic!("no node answers") };
    let took = started.elapsed();
    assert!(took >= SHORT && took < OPEN_LIMIT, "ended in {took:?}");
    assert_eq!(why, silent(dialer.servers(), SHORT));
    assert!(why.contains("derp.test or the servers after it in 2 s: it may be offline"), "{why}");
    assert!(standin.logins.load(std::sync::atomic::Ordering::SeqCst) >= 1, "the server was reached");
    dialer.close().await;
}

type Reads = Box<dyn AsyncRead + Unpin + Send>;
type Going<'a> = Pin<Box<dyn std::future::Future<Output = Result<Reads, String>> + Send + 'a>>;

/// In the order of `node://NAME`, the DERP road that ran out counts as
/// failed: the road after it, a fallback that starts only then, is asked
/// and carries the session.
#[tokio::test]
async fn the_next_road_is_asked_once_the_derp_road_s_bound_ran_out() {
    let (_standin, dialer) = offline();
    let (mut near, far) = tokio::io::duplex(64);
    near.write_all(b"\x01").await.expect("the next road's first byte");
    let derp: Going<'_> = Box::pin(async { first_link(&dialer, SHORT).await.map(|link| Box::new(link) as Reads) });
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
