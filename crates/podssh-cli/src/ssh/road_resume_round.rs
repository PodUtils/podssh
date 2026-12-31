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
