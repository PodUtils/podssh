//! A slow carrier with a spare link, through the operator, role and node.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use podssh_cli::layered::{carry, Begin, Line};
use podssh_relay::reverse::OperatorConfig;
use podssh_relay::session::{client, Ask, OsEntropy, Settings};
use tokio::io::DuplexStream;

/// A turn of the slow pipe takes longer than a question may wait (3 s), and a
/// request takes several. A spare opens while the first leg waits for the reply. Its greeting queues behind the request,
/// so the first leg carries the reply and the end of the session.
#[tokio::test(start_paused = true)]
async fn a_slow_leg_that_outspeaks_its_spare_gives_the_session_its_end() {
    use podssh_relay::relay::Relay;
    use podssh_relay::reverse::{self, operator, wire::Carrier, Handler, Layered, Opening, SessionId, Wire};
    use podssh_relay::serve::reverse::carrier::{self, Door, Role, NAME};
    use podssh_ws::{ProxyChoice, Trust};
    use tokio::io::{duplex, AsyncReadExt, AsyncWriteExt};

    const REQUEST: [u8; 1536] = [7; 1536];
    struct Target;

    impl Handler for Target {
        type Stream = DuplexStream;

        fn open(&self, _: SessionId) -> Opening<DuplexStream> {
            Box::pin(async {
                let (ours, mut target) = duplex(4096);
                tokio::spawn(async move {
                    let mut request = [0; REQUEST.len()];
                    target.read_exact(&mut request).await.unwrap();
                    target.write_all(&request).await.unwrap();
                });
                Ok(ours)
            })
        }
    }

    let (near, role_end) = duplex(4096);
    let (node_end, far) = duplex(4096);
    let (mut from_role, mut to_role) = tokio::io::split(role_end);
    let (mut from_node, mut to_node) = tokio::io::split(node_end);
    tokio::spawn(async move {
        let mut buf = [0; 1024];
        while let Ok(n @ 1..) = from_role.read(&mut buf).await {
            tokio::time::sleep(Duration::from_secs(4)).await;
            if to_node.write_all(&buf[..n]).await.is_err() {
                break;
            }
        }
    });
    tokio::spawn(async move { tokio::io::copy(&mut from_node, &mut to_role).await });
    let layer = Settings { spare_links: true, resumes: true, ..Settings::default().on_the_pair() };
    let node = tokio::spawn(async move {
        let socket = carrier::node_socket(far);
        carrier::greet(&socket).await.unwrap();
        let handler = Arc::new(Layered::new(Target, layer, 64 << 20));
        let mut stop = std::future::pending();
        reverse::serve(socket, handler, reverse::Settings::default(), &mut stop).await
    });
    let role = Role::new("slow pipe", None, None).unwrap();
    role.attach(Box::new(near)).unwrap();
    let door = Door::of(role);
    let limit = Duration::from_secs(30);
    let config = OperatorConfig {
        relay: &Relay { host: NAME.into(), port: 0 },
        name: NAME,
        connect_token: "",
        trust: &Trust::Default,
        ctx: &podssh_relay::context::of(&ProxyChoice::Direct),
        timeout: limit,
        limits: reverse::limits(),
        wire: Wire::Carrier(Carrier::of(door)),
    };
    let (link, leg) = duplex(4096);
    let first = operator::start(&config, leg).await.unwrap();
    let client = client::start(client::Rewound::new(Vec::new(), link), Ask::New, layer, &mut OsEntropy).await.unwrap();
    let (app, mut local) = duplex(4096);
    local.write_all(&REQUEST).await.unwrap();
    let lines = Mutex::new(Vec::new());
    let say = |line| {
        if let Line::Verbose(text) = line {
            lines.lock().unwrap().push(text);
        }
    };
    let run = carry(&config, Begin::Started(Box::new(client)), first, app, None, &say, None);
    let carried = tokio::time::timeout(limit, run).await.unwrap();
    let mut reply = Vec::new();
    tokio::time::timeout(limit, local.read_to_end(&mut reply)).await.unwrap().unwrap();
    assert_eq!(reply, REQUEST);
    assert!(lines.lock().unwrap().iter().any(|line| line.contains("a spare link opens")), "{lines:?}");
    assert_eq!(carried.why, None);
    let end = carried.leg.expect("the leg that carried the reply must end in time");
    assert!(end.is_success(), "{end:?}");
    door.role().close(limit).await;
    tokio::time::timeout(limit, node).await.unwrap().unwrap();
}
