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

/// Start a sweep immediately, with no session-owned road available.
async fn fallback_race(carried: &Mutex<Carried>, roads: Vec<(Start, Going<'_>)>) -> Result<Winner, String> {
    lock(carried).next = Some(Instant::now());
    let kinds = vec![Kind::Transit; roads.len()];
    let roads = roads.into_iter().map(|(start, road)| (start, swept(carried, road))).collect();
    resumed(carried, false, false, |_| (vec![], vec![]), |_, _| (roads, kinds), |_| {}).await
}

#[tokio::test(start_paused = true)]
async fn a_silent_open_link_cannot_exhaust_the_sweep() {
    for late_winner in [false, true] {
        let carried = Mutex::new(Carried::default());
        let (first, mut peer) = duplex(16);
        let (next, mut other) = duplex(16);
        let (opened, second_open) = tokio::sync::oneshot::channel();
        let start = Instant::now();
        let roads: Vec<Going<'_>> = vec![
            Box::pin(async move { Ok(Road::Pair(first)) }),
            Box::pin(async move {
                opened.send(start.elapsed()).unwrap();
                Ok(Road::Pair(next))
            }),
        ];
        let greet = async {
            assert_eq!(second_open.await.unwrap(), LAST_ATTEMPT);
            if late_winner {
                tokio::time::sleep(Duration::from_secs(1)).await;
                peer.write_u8(1).await.unwrap();
            } else {
                other.write_u8(1).await.unwrap();
            }
        };
        let (result, ()) = tokio::join!(
            fallback_race(&carried, roads.into_iter().map(|road| (Start::WhenAllFailed, road)).collect()),
            greet
        );
        let (won, took, _) = result.unwrap();
        assert_eq!(won.at, usize::from(!late_winner));
        assert_eq!(took, LAST_ATTEMPT + Duration::from_secs(u64::from(late_winner)));
        let loser = if late_winner { &mut other } else { &mut peer };
        assert_eq!(tokio::time::timeout(Duration::ZERO, loser.read(&mut [0])).await.unwrap().unwrap(), 0);
    }
}

#[tokio::test(start_paused = true)]
async fn failures_advance_immediately_and_silent_links_obey_the_sweep() {
    let starts = [Duration::ZERO, LAST_ATTEMPT];
    let explicit = [Duration::ZERO, HEAD_START, HEAD_START + LAST_ATTEMPT];
    for (silent, named, expected) in
        [(false, false, &[Duration::ZERO; 4][..]), (true, false, &starts[..]), (true, true, &explicit[..])]
    {
        let carried = Mutex::new(Carried::default());
        let peers = Mutex::new(Vec::new());
        let start = Instant::now();
        let roads = (0..4)
            .map(|at| {
                let road: Going<'_> = Box::pin(async {
                    let (wire, peer) = duplex(16);
                    peers.lock().unwrap().push((start.elapsed(), peer));
                    if silent {
                        Ok(Road::Pair(wire))
                    } else {
                        Err("offline".into())
                    }
                });
                let when = if named && at == 1 { Start::After(HEAD_START) } else { Start::WhenAllFailed };
                (when, road)
            })
            .collect();
        assert!(fallback_race(&carried, roads).await.is_err());
        let peers = peers.into_inner().unwrap();
        assert_eq!(peers.iter().map(|(at, _)| *at).collect::<Vec<_>>(), expected);
        for (_, mut peer) in peers {
            assert_eq!(tokio::time::timeout(Duration::ZERO, peer.read(&mut [0])).await.unwrap().unwrap(), 0);
        }
    }
}

/// The old driver and the caller-bounded driver share the same random
/// backoff. Count actual attempts on the paused clock, excluding login.
#[tokio::test(start_paused = true)]
async fn a_dead_pair_stops_at_the_deadline() {
    use podssh_relay::session::{resume, End, Sessions};
    use std::io::Write;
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
            let _ = writeln!(std::io::stderr(), "silent={silent} old={old}: {minute} / {}", dials.len());
            assert!((595..=600).contains(&start.elapsed().as_secs()));
            assert!(dials.iter().all(|t| t.as_secs() < 600));
            if silent && !old {
                assert_eq!(minute, 2);
                assert!((18..=20).contains(&dials.len()));
            }
        }
    }
}
