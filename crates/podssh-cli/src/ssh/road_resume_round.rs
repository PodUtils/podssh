//! One resume round through the session driver and the ordered race.

use super::*;
use podssh_relay::session::{far, keep::Keeper, Ask, Ended, OsEntropy, Role, Settings};
use tokio::io::{duplex, AsyncReadExt, AsyncWriteExt};

#[tokio::test(start_paused = true)]
async fn a_silent_transit_then_a_slow_fallback_resume_in_one_round() {
    let settings = Settings { spare_links: false, resumes: true, ..Settings::default() };
    let keeper = Arc::new(Keeper::new(settings.resume_deadline));
    let (first, mut front) = duplex(4096);
    let (mut back, node) = duplex(4096);
    let old = tokio::spawn(async move { tokio::io::copy_bidirectional(&mut front, &mut back).await });
    let (target, mut far_app) = duplex(4096);
    let start = keeper.clone();
    tokio::spawn(async move {
        let accepted = far::accept(node, Role::NODE, settings, &start.sessions, &mut OsEntropy).await.unwrap();
        start.run_new(accepted, target).await
    });
    let first = client::Rewound::new(Vec::new(), Road::Pair(first));
    let client = client::start(first, Ask::New, settings, &mut OsEntropy).await.unwrap();
    let (app, mut near) = duplex(4096);
    let (new, node) = duplex(4096);
    let mut next = Some((new, node));
    let connect = |_: &Ended| {
        let pair = next.take();
        let keeper = keeper.clone();
        async move {
            let Some((new, node)) = pair else { return Next::Stop("a second round".into()) };
            let transit = bounded(Box::pin(std::future::pending()), LAST_ATTEMPT);
            let fallback = Box::pin(async move {
                tokio::time::sleep(Duration::from_secs(10)).await;
                tokio::spawn(async move {
                    let accepted =
                        far::accept(node, Role::NODE, settings, &keeper.sessions, &mut OsEntropy).await.unwrap();
                    keeper.run_resumed(accepted).await.unwrap();
                });
                Ok(Road::Pair(new))
            });
            let (won, _) =
                in_turn(vec![(Start::WhenAllFailed, transit), (Start::WhenAllFailed, fallback)]).await.unwrap();
            Next::Link(won.link.rewound())
        }
    };
    // Cut only the old wire. The keeper and the one target live through the loss.
    let carrying = crate::layered::roads::run(client, app, connect, |_| {});
    let exchange = async {
        near.write_u8(1).await.unwrap();
        assert_eq!(far_app.read_u8().await.unwrap(), 1);
        old.abort();
        far_app.write_u8(2).await.unwrap();
        assert_eq!(near.read_u8().await.unwrap(), 2);
    };
    tokio::select! {
        result = carrying => panic!("session ended before the reply: {result:?}"),
        () = exchange => {}
    }
}

/// A relay which upgrades but never greets must leave room for the next
/// fallback in the same sweep, just as one which never opens does.
#[tokio::test(start_paused = true)]
async fn a_silent_open_link_cannot_exhaust_the_sweep() {
    let carried = Mutex::new(Carried::default());
    let (link, _silent) = duplex(16);
    let (next, mut peer) = duplex(16);
    peer.write_u8(1).await.unwrap();
    let list = [link, next].into_iter().map(|wire| {
        let open = bounded(Box::pin(async move { Ok(Road::Pair(wire)) }), LAST_ATTEMPT);
        (Start::WhenAllFailed, swept(&carried, open))
    });
    let (won, took) = in_turn(list.collect()).await.unwrap();
    assert_eq!(won.at, 1);
    assert!(took < SWEEP);
}

/// The old driver and the caller-bounded driver share the same random
/// backoff. Count actual attempts on the paused clock, excluding login.
#[tokio::test(start_paused = true)]
async fn a_dead_pair_stops_at_the_deadline() {
    use podssh_relay::session::{resume, End, Sessions};
    for silent in [false, true] {
        for old in [true, false] {
            let settings = Settings { spare_links: false, resumes: true, ..Settings::default() };
            let (first, node) = duplex(4096);
            let sessions = Mutex::new(Sessions::new());
            let first = client::Rewound::new(Vec::new(), first);
            let (started, accepted) =
                tokio::join!(async { client::start(first, Ask::New, settings, &mut OsEntropy).await }, async {
                    far::accept(node, Role::NODE, settings, &sessions, &mut OsEntropy).await
                });
            let client = started.unwrap();
            drop(accepted.unwrap());
            let (app, _near) = duplex(4096);
            let start = Instant::now();
            let mut dials = Vec::new();
            let mut peers = Vec::new();
            let connect = |_: &Ended| {
                dials.push(start.elapsed());
                let (wire, peer) = duplex(16);
                peers.push(peer);
                async move {
                    if !silent {
                        Next::Retry("offline".into())
                    } else if old {
                        Next::Link(client::Rewound::new(Vec::new(), wire))
                    } else {
                        crate::layered::roads::greeted(wire).await
                    }
                }
            };
            let end = if old {
                resume::run(client, app, connect, |_| {}, &mut OsEntropy).await
            } else {
                crate::layered::roads::run(client, app, connect, |_| {}).await
            };
            assert!(matches!(end, client::Outcome::Layer(Ended { end: End::GaveUp(_), .. })));
            let minute = dials.iter().filter(|t| t.as_secs() < 60).count();
            let _ = std::io::Write::write_fmt(
                &mut std::io::stderr(),
                format_args!("silent={silent} old={old}: {minute} / {}\n", dials.len()),
            );
            assert!((595..=600).contains(&start.elapsed().as_secs()));
            assert!(dials.iter().all(|t| t.as_secs() < 600));
            if silent && !old {
                assert_eq!(minute, 2);
                assert!((18..=20).contains(&dials.len()));
            }
        }
    }
}
