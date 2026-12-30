use super::*;
use crate::ssh::derp::wait::{bounded, Bound};
use pod_derp::standin::StandIn;
use podssh_relay::derp::{Key, Ticket};
use podssh_relay::identity::PublicKey;
use std::cell::Cell;
use std::sync::atomic::AtomicUsize;
use std::time::Duration;
use tokio::time::Instant;

#[test]
fn only_roads_that_report_absence_can_repeat() {
    let missing = "the node is not connected to its DERP server home (NOT_HERE): it is offline";
    for (kind, reason, close, retry) in [
        (Kind::Derp, missing, false, true),
        (Kind::Derp, "no link to the node: home: the node did not answer at its DERP server within 6 s", false, true),
        (Kind::Pair, "the relay refused the session: HTTP 503: reverse: node unavailable", false, true),
        (Kind::Pair, "end of stream", true, true),
        (Kind::Pair, "end of stream", false, false),
        (Kind::Member, "relay: the relay answered 404: /v1/leg/: no node of that key is joined here", false, true),
        (
            Kind::Member,
            "relay: the relay refused the token: the relay answered 404: /v1/leg/: no node of that key is joined here",
            false,
            false,
        ),
        (Kind::Derp, "no link to the node: bad certificate", false, false),
        (Kind::Pair, "the relay refused the pair (403): pair expired", false, false),
        (Kind::Iroh, "the node refused this client's key", false, false),
        (Kind::Piping, "not tried: no cue", false, true),
    ] {
        assert_eq!(absent(&[Kind::Derp, kind], &[missing.into(), reason.into()], close), retry, "{reason}");
    }
    assert!(!absent(&[Kind::Piping], &["not tried: no cue".into()], false));
}

#[tokio::test(start_paused = true)]
async fn a_returning_node_gets_one_handoff_and_a_slow_retry_keeps_the_deadline() {
    for (ready, bound, success) in [(7, 45, true), (8, 45, true), (30, 45, true), (100, 13, false)] {
        let start = Instant::now();
        let notices = Cell::new(0);
        let result = LoginWait::new(Some(Duration::from_secs(bound)))
            .dial(
                |again| async move {
                    if again && bound == 13 {
                        std::future::pending::<()>().await;
                    }
                    if start.elapsed().as_secs() >= ready {
                        Ok(())
                    } else {
                        Err("original absence")
                    }
                },
                |_| true,
                |_| "deadline",
                |left| {
                    assert_eq!(left, bound);
                    notices.set(notices.get() + 1);
                },
            )
            .await;
        assert_eq!(notices.get(), 1);
        assert_eq!(result.is_ok(), success);
        if !success {
            assert_eq!(result, Err("original absence"));
            assert_eq!(start.elapsed(), Duration::from_secs(bound));
        }
    }
}

#[tokio::test(start_paused = true)]
async fn a_shorter_command_timeout_owns_the_exit_and_limits_the_notice() {
    let seconds = Cell::new(0);
    let attempts = Cell::new(0);
    let run = async {
        LoginWait::new(None)
            .dial(
                |_| {
                    attempts.set(attempts.get() + 1);
                    std::future::ready(Err::<(), _>("absent"))
                },
                |_| true,
                |_| "road timeout",
                |left| seconds.set(left),
            )
            .await
    };
    assert!(crate::ssh::login_wait::command_timeout(Duration::from_secs(4), run).await.is_err());
    assert_eq!(seconds.get(), 4);
    assert_eq!(attempts.get(), 2);
}

struct OfflinePair(Arc<AtomicUsize>);

impl podssh_relay::reverse::wire::Door for OfflinePair {
    fn open<'a>(
        &'a self,
        path: &'a str,
        _: Duration,
    ) -> pod_core::BoxFuture<'a, Result<podssh_ws::RelaySession<tokio::io::DuplexStream>, podssh_ws::ConnectError>>
    {
        assert_eq!(path, "/v1/connect/login-test");
        self.0.fetch_add(1, Ordering::SeqCst);
        Box::pin(async {
            Err(podssh_ws::ConnectError::Refused { status: 503, body: "reverse: node unavailable".into(), relay: true })
        })
    }

    fn label(&self) -> String {
        "offline relay".into()
    }
}

#[tokio::test(start_paused = true)]
async fn twenty_offline_clients_share_an_address() {
    use podssh_relay::derp::Server;
    use podssh_relay::reverse::wire::Carrier;
    for not_here in [true, false] {
        let requests = Arc::new(AtomicUsize::new(0));
        let wire = Wire::Carrier(Carrier::of(OfflinePair(requests.clone())));
        let servers = [StandIn::new(0), StandIn::new(0), StandIn::new(0)];
        servers[0].not_here.store(not_here, Ordering::SeqCst);
        let mut clients = tokio::task::JoinSet::new();
        for _ in 0..20 {
            let fronts = servers.clone();
            clients.spawn(async move {
                let home = StandIn::server();
                let ticket = Ticket { node: PublicKey([7; 32]), derp: Key([9; 32]), server: home.clone() };
                let list = vec![home, Server::parse("second.test").unwrap(), Server::parse("third.test").unwrap()];
                let names = list.clone();
                let dial = Arc::new(move |server: &Server| {
                    fronts[names.iter().position(|s| s == server).unwrap()].dial()(server)
                });
                let make =
                    |servers: &[Server]| bounded(&ticket, servers, dial.clone(), Arc::new(|_| {}), Bound::OWN.limit);
                let dialer = make(&list).unwrap();
                let cold_derp = crate::ssh::derp_first::Search::new(&list, make).unwrap();
                let pair = OperatorConfig {
                    relay: &podssh_relay::relay::parse_relay("pair.test").unwrap(),
                    name: "login-test",
                    connect_token: "",
                    trust: &Trust::Default,
                    ctx: &podssh_relay::context::process(),
                    timeout: Duration::from_secs(5),
                    limits: podssh_relay::reverse::limits(),
                    wire,
                };
                let roads = Roads {
                    pair: Some(&pair),
                    derp: Some((dialer, false)),
                    derp_bound: Bound::OWN,
                    cold_derp,
                    iroh: None,
                    opentunnel: None,
                    transit: None,
                    piping: None,
                    record: None,
                    member: None,
                    frp: None,
                    tunnel: None,
                    pinggy: None,
                    croc: None,
                    last: Default::default(),
                    refused: Default::default(),
                    label: "login-test",
                    legs: Default::default(),
                    pair_final: Default::default(),
                    carried: Default::default(),
                };
                let result = roads
                    .login(LoginWait::new(None), "node://login-test", &Log::new(podssh_ssh::LogLevel::Quiet))
                    .await;
                assert!(result.is_err());
                roads.close().await;
            });
        }
        while let Some(done) = clients.join_next().await {
            done.unwrap();
        }
        assert_eq!(requests.load(Ordering::SeqCst), 60);
        assert_eq!(
            servers.each_ref().map(|s| s.logins.load(Ordering::SeqCst)),
            if not_here { [20, 0, 0] } else { [20; 3] }
        );
    }
}
