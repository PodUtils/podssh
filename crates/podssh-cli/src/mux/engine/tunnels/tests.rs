//! Who has a place, and what the end of a tunnel says, on a machine that never
//! answers.

use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering};

use podssh_ssh::local::{Accepted, Listen};
use podssh_ssh::LogLevel;
use tokio::io::AsyncReadExt;
use tokio::sync::Semaphore;

use super::*;
use crate::mux::engine::link::ssh::SshDialer;
use crate::mux::engine::link::{Link, Settings};
use crate::mux::engine::pool::Warmer;
use crate::mux::engine::warm::Alone;
use crate::ssh::args::SshArgs;
use crate::ssh::resolve::{resolve, Env};

const SOON: Duration = Duration::from_secs(5);

/// The tunnels of a machine whose program of `ProxyCommand` says nothing.
fn silent() -> Arc<Tunnels> {
    let args = SshArgs {
        destination: Some("agent@silent.invalid".into()),
        options: [
            "ProxyCommand=exec:sleep 100",
            "StrictHostKeyChecking=yes",
            "UserKnownHostsFile=/no/such/file",
            "GlobalKnownHostsFile=none",
        ]
        .map(String::from)
        .to_vec(),
        ..SshArgs::default()
    };
    let way = resolve(&args, &Env::default()).unwrap_or_else(|e| panic!("{e}"));
    let dialer = Warmer { ssh: SshDialer::new(vec![way]), ahead: 0, far: Arc::default() };
    let log = Arc::new(Log::new(LogLevel::Quiet));
    let pool = Pool::new(Link::start(dialer, Settings::new("silent"), Arc::new(Alone)), "silent", Arc::default(), &log);
    Tunnels::new(&Arc::new(pool), Bind::default(), &log)
}

fn at(port: u32) -> At {
    At::Port("127.0.0.1".into(), port)
}

fn no_sink() -> Sink {
    Arc::new(|_| {})
}

async fn soon<T>(what: &str, work: impl Future<Output = T>) -> T {
    tokio::time::timeout(SOON, work).await.unwrap_or_else(|_| panic!("not within {SOON:?}: {what}"))
}

/// Two clients that ask for one place at the same moment: one has it, and the
/// other hears who. Each port of the machine's choice is a place of its own.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_place_goes_to_one_client() {
    let tunnels = silent();
    for (port, places) in [(8080, 1), (0, 8)] {
        for round in 0..50 {
            let refused = Arc::new(AtomicUsize::new(0));
            let gate = Arc::new(tokio::sync::Barrier::new(8));
            let clients: Vec<_> = (0..8)
                .map(|_| {
                    let (tunnels, refused, gate) = (tunnels.clone(), refused.clone(), gate.clone());
                    tokio::spawn(async move {
                        gate.wait().await;
                        let refusal = tunnels.lend(at(port), no_sink()).await.err().expect("nobody answers");
                        assert_eq!(refusal.code, "port_held", "{}", refusal.text);
                        assert!(refusal.text.contains("an ssh -R that runs"), "{}", refusal.text);
                        refused.fetch_add(1, Ordering::SeqCst);
                    })
                })
                .collect();
            soon("each client has an answer or a place", async {
                while refused.load(Ordering::SeqCst) + tunnels.hub.list().tunnels.len() != 8 {
                    tokio::time::sleep(Duration::from_millis(1)).await;
                }
            })
            .await;
            assert_eq!(tunnels.hub.list().tunnels.len(), places, "port {port}, round {round}");
            clients.iter().for_each(|client| client.abort());
            // A client that goes gives its own place back.
            soon("the places are free", async {
                while !tunnels.hub.list().tunnels.is_empty() {
                    tokio::time::sleep(Duration::from_millis(1)).await;
                }
            })
            .await;
        }
    }
}

/// A standing tunnel at the place of a client waits behind it, moves with its
/// own later words only, and stays when the client goes.
#[tokio::test]
async fn a_standing_tunnel_does_not_take_the_place_of_a_client() {
    let tunnels = silent();
    let client = tokio::spawn(tunnels.clone().lend(at(8080), no_sink()));
    let count = |lent: bool| tunnels.hub.list().tunnels.iter().filter(|t| t.is_lent() == lent).count();
    soon("the client has the place", async {
        while count(true) == 0 {
            tokio::task::yield_now().await;
        }
    })
    .await;
    for target in [1, 2] {
        drop(tunnels.set(&[Spec::Remote(format!("8080:127.0.0.1:{target}"))]));
        assert_eq!((count(true), count(false)), (1, 1), "target {target}");
        assert_eq!(tunnels.rows()[0]["local_port"], target);
    }
    assert!(tunnels.hub.lent(&at(8080)).is_some() && tunnels.hub.lent(&at(8081)).is_none());
    client.abort();
    soon("the client's place is free", async {
        while count(true) == 1 {
            tokio::task::yield_now().await;
        }
    })
    .await;
    assert_eq!(count(false), 1);
    let refusal = soon("the refusal", tunnels.clone().lend(at(8080), no_sink())).await.err().unwrap();
    assert!(refusal.text.contains("the standing tunnel -R 8080:127.0.0.1:2"), "{}", refusal.text);
}

/// The mux ends while its link is away: a client that waits for its `-R` is
/// refused, and so is one that comes after that.
#[tokio::test]
async fn a_client_that_waits_hears_the_end_of_the_mux() {
    let tunnels = silent();
    let client = tokio::spawn(tunnels.clone().lend(at(8080), no_sink()));
    soon("the client has the place", async {
        while tunnels.hub.list().tunnels.is_empty() {
            tokio::task::yield_now().await;
        }
    })
    .await;
    tunnels.close();
    let waited = soon("the end of the wait", client).await.unwrap();
    let late = soon("the refusal of a late one", tunnels.clone().lend(at(8080), no_sink())).await;
    for refusal in [waited, late] {
        let refusal = refusal.err().expect("no listener");
        assert_eq!((refusal.code, refusal.text.as_str()), ("not_running", "the mux is ending"));
    }
}

/// Only a task that says that nothing has the port makes it free: not one that
/// broke, one that nobody has any more, or one that never ends.
#[tokio::test(start_paused = true)]
async fn an_end_with_no_word_of_the_port_is_not_free() {
    async fn broken() -> bool {
        panic!("the task of a tunnel broke, as this test wants it")
    }
    let rows: [(&str, Option<tokio::task::JoinHandle<bool>>, bool); 5] = [
        ("released", Some(tokio::spawn(async { true })), true),
        ("no word", Some(tokio::spawn(async { false })), false),
        ("broken", Some(tokio::spawn(broken())), false),
        ("for ever", Some(tokio::spawn(std::future::pending())), false),
        ("gone", None, false),
    ];
    for (name, task, free) in rows {
        let live = Live {
            spec: name.into(),
            aim: Aim::Give(no_sink()),
            word: Word::Up,
            since: SystemTime::now(),
            trouble: None,
            port: 0,
        };
        let tunnel = Arc::new(Tunnel {
            kind: 'R',
            place: Place::Far(at(1)),
            live: watch::channel(live).0,
            open: AtomicU64::new(0),
            total: AtomicU64::new(0),
            stop: watch::channel(false).0,
            task: Mutex::new(task),
        });
        assert_eq!(ended(&tunnel).await, free, "{name}");
    }
}

/// A listener whose clients are given to it.
struct Given(tokio::sync::Mutex<tokio::sync::mpsc::UnboundedReceiver<tokio::io::DuplexStream>>);

impl Listen for Given {
    fn accept(&self) -> Pin<Box<dyn Future<Output = std::io::Result<Accepted>> + Send + '_>> {
        Box::pin(async move {
            let Some(stream) = self.0.lock().await.recv().await else { return std::future::pending().await };
            let (read, write) = tokio::io::split(stream);
            Ok(Accepted { read: Box::new(read), write: Box::new(write), from: None })
        })
    }
}

/// Clients of a `-D` that say nothing have their places until they go; one
/// more is closed at once, and a place that is free again is given again.
#[tokio::test]
async fn a_client_too_many_is_closed_at_once() {
    let tunnels = silent();
    let (come, comes) = tokio::sync::mpsc::unbounded_channel();
    let listener: Arc<dyn Listen> = Arc::new(Given(tokio::sync::Mutex::new(comes)));
    let forward = LocalForward { shown: "-D 1".into(), target: Target::Socks, listeners: vec![listener] };
    let asked = Asked::read(&Spec::Dynamic("1".into())).unwrap();
    // One that has its listener already binds none here.
    let none = LocalForward { shown: "-D 1".into(), target: Target::Socks, listeners: Vec::new() };
    let tunnel = tunnels.keep(asked, Some(none));
    let (hub, room) = (tunnels.hub.clone(), Arc::new(Semaphore::new(2)));
    let serving = tokio::spawn({
        let room = room.clone();
        async move { local::serve(&hub, &tunnel, &forward, &room).await }
    });
    let client = || {
        let (near, far) = tokio::io::duplex(64);
        come.send(far).unwrap();
        near
    };
    let (one, mut two, mut three) = (client(), client(), client());
    assert_eq!(soon("the third is closed", three.read(&mut [0; 1])).await.unwrap(), 0);
    let open = tokio::time::timeout(Duration::from_millis(100), two.read(&mut [0; 1])).await;
    assert!(open.is_err(), "the second has its place: {open:?}");
    drop(one);
    soon("a place is free again", async {
        while room.available_permits() == 0 {
            tokio::task::yield_now().await;
        }
    })
    .await;
    let mut four = client();
    let open = tokio::time::timeout(Duration::from_millis(100), four.read(&mut [0; 1])).await;
    assert!(open.is_err(), "the fourth has the place of the first: {open:?}");
    serving.abort();
}
