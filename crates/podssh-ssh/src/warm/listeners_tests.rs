use std::time::Duration;

use tokio::sync::mpsc;

use super::*;

/// A server whose answers the test gives, one for each request.
struct Fake {
    asked: mpsc::UnboundedSender<(String, oneshot::Sender<Result<u32, No>>)>,
}

impl Fake {
    fn ask(&self, what: String) -> oneshot::Receiver<Result<u32, No>> {
        let (give, take) = oneshot::channel();
        let _ = self.asked.send((what, give));
        take
    }
}

impl Far for Fake {
    fn listen<'a>(&'a self, at: &'a At) -> BoxFuture<'a, Result<u32, No>> {
        let answer = self.ask(format!("listen on {at}"));
        Box::pin(async move { answer.await.unwrap_or(Err(No::Lost)) })
    }

    fn cancel<'a>(&'a self, at: &'a At) -> BoxFuture<'a, Result<(), No>> {
        let answer = self.ask(format!("cancel {at}"));
        Box::pin(async move { answer.await.unwrap_or(Err(No::Lost)).map(drop) })
    }
}

type Asked = mpsc::UnboundedReceiver<(String, oneshot::Sender<Result<u32, No>>)>;

fn fake() -> (Arc<Listeners>, Arc<dyn Far>, Asked) {
    let (asked, requests) = mpsc::unbounded_channel();
    (Arc::default(), Arc::new(Fake { asked }), requests)
}

fn port(port: u32) -> At {
    At::Port("127.0.0.1".into(), port)
}

fn nobody() -> Sink {
    Arc::new(|_| {})
}

/// `table` asked for `at` by `owner`, on a task.
fn ask(
    table: &Arc<Listeners>,
    far: &Arc<dyn Far>,
    at: At,
    owner: &str,
) -> tokio::task::JoinHandle<Result<Listener, Refused>> {
    let (table, far, owner) = (table.clone(), far.clone(), owner.to_string());
    tokio::spawn(async move { table.listen(far, at, owner, nobody()).await })
}

/// The next request of the server, which must be `want`, answered.
async fn answer(requests: &mut Asked, want: &str, with: Result<u32, No>) {
    let (what, give) = tokio::time::timeout(Duration::from_secs(60), requests.recv()).await.expect(want).unwrap();
    assert_eq!(what, want);
    let _ = give.send(with);
}

#[test]
fn two_listeners_meet_where_one_server_cannot_have_both() {
    let at = |address: &str, port: u32| At::Port(address.into(), port);
    let rows = [
        (at("127.0.0.1", 80), at("127.0.0.1", 80), true),
        (at("127.0.0.1", 80), at("localhost", 80), true),
        (at("", 80), at("10.0.0.1", 80), true),
        (at("10.0.0.1", 80), at("127.0.0.1", 80), false),
        (at("127.0.0.1", 80), at("127.0.0.1", 81), false),
        (at("127.0.0.1", 0), at("127.0.0.1", 0), false),
        (At::Path("/a".into()), At::Path("/a".into()), true),
        (At::Path("/a".into()), at("/a", 80), false),
    ];
    for (one, other, want) in rows {
        assert_eq!((one.meets(&other), other.meets(&one)), (want, want), "{one:?} {other:?}");
    }
}

/// A connection goes to the listener of its port, by the address where two
/// have it, and never to another one while its own leaves.
#[test]
fn a_connection_for_a_listener_that_leaves_goes_to_no_other() {
    let place = |address: &str, port: u32| At::Port(address.into(), port);
    let held = |rows: &[(At, bool)]| -> Vec<Held> {
        let one = |(at, leaving): &(At, bool)| Held {
            at: at.clone(),
            number: 0,
            owner: String::new(),
            sink: nobody(),
            leaving: *leaving,
        };
        rows.iter().map(one).collect()
    };
    let (a, b) = (place("10.0.0.1", 80), place("10.0.0.2", 80));
    // What is held, the address that the server names, and which one gets it.
    let rows = [
        (held(&[(a.clone(), false)]), "0.0.0.0", Some(0)),
        (held(&[(a.clone(), true)]), "10.0.0.1", None),
        (held(&[(a.clone(), false), (b.clone(), false)]), "10.0.0.2", Some(1)),
        (held(&[(a.clone(), false), (b.clone(), true)]), "10.0.0.2", None),
        (held(&[(a.clone(), false), (b.clone(), true)]), "10.0.0.1", Some(0)),
        (held(&[(a, false), (b, false)]), "10.0.0.3", None),
    ];
    for (number, (held, address, want)) in rows.into_iter().enumerate() {
        let got = on_port(&held, address, 80);
        let which = got.and_then(|sink| held.iter().position(|h| Arc::ptr_eq(&h.sink, &sink)));
        assert_eq!(which, want, "row {number}");
        assert!(on_port(&held, address, 81).is_none(), "row {number}");
    }
}

/// Who asked went before the server answered: what it grants then ends at
/// once, a port that it chose too.
#[tokio::test(start_paused = true)]
async fn a_grant_that_nobody_waits_for_is_cancelled() {
    for (asked, given, cancel) in [(80, 0, "cancel port 80"), (0, 4242, "cancel port 4242")] {
        let (table, far, mut requests) = fake();
        let asking = ask(&table, &far, port(asked), "a client");
        let (_, give) = requests.recv().await.unwrap();
        asking.abort();
        let _ = asking.await;
        give.send(Ok(given)).unwrap();
        answer(&mut requests, cancel, Ok(0)).await;
        while table.count() > 0 {
            tokio::task::yield_now().await;
        }
    }
}

/// A port that somebody has here is refused with who has it, and the server
/// is not asked; once it is let go, it is free for the next.
#[tokio::test(start_paused = true)]
async fn a_port_has_one_owner_here() {
    let (table, far, mut requests) = fake();
    for (first, second) in [("the tunnel -R 80", "an ssh -R"), ("an ssh -R", "the tunnel -R 80")] {
        let one = ask(&table, &far, port(80), first);
        answer(&mut requests, "listen on port 80", Ok(0)).await;
        let one = one.await.unwrap().unwrap();
        let refused = ask(&table, &far, At::Port("localhost".into(), 80), second).await.unwrap().err().unwrap();
        assert_eq!(
            (refused.code, refused.text.as_str()),
            ("port_held", format!("port 80 is held by {first}").as_str())
        );
        assert!(requests.try_recv().is_err(), "the server was asked");

        // The next one waits for the server's word that the first is gone.
        let ending = tokio::spawn(one.end());
        let (what, give) = requests.recv().await.unwrap();
        assert_eq!(what, "cancel port 80");
        let next = ask(&table, &far, port(80), second);
        tokio::time::sleep(Duration::from_secs(1)).await;
        assert!(requests.try_recv().is_err(), "asked before the cancel was answered");
        give.send(Ok(0)).unwrap();
        assert!(ending.await.unwrap(), "end() says that the port is free");
        answer(&mut requests, "listen on port 80", Ok(0)).await;
        drop(next.await.unwrap().unwrap());
        answer(&mut requests, "cancel port 80", Ok(0)).await;
    }
}

/// The words of an sshd that forbids forwards tell that from a taken port,
/// and no other debug message does.
#[tokio::test(start_paused = true)]
async fn a_refusal_by_the_settings_is_told_from_a_taken_port() {
    let (table, far, mut requests) = fake();
    let rows = [
        (None, "port_held"),
        (Some("/etc/keys:1: key options: agent-forwarding port-forwarding pty"), "port_held"),
        (Some("Server has disabled port forwarding."), "forward_refused"),
        (Some("port forwarding refused"), "forward_refused"),
        (None, "port_held"),
    ];
    for (said, code) in rows {
        let asking = ask(&table, &far, port(80), "a client");
        let (_, give) = requests.recv().await.unwrap();
        said.iter().for_each(|said| table.server_said(said));
        give.send(Err(No::Denied)).unwrap();
        assert_eq!(asking.await.unwrap().err().unwrap().code, code, "{said:?}");
        assert_eq!(table.count(), 0);
    }
}

/// A server that answers nothing holds nobody for ever, and a connection
/// that ends is said as that.
#[tokio::test(start_paused = true)]
async fn a_silent_server_holds_nobody() {
    let (table, far, mut requests) = fake();
    let one = ask(&table, &far, port(80), "a client");
    answer(&mut requests, "listen on port 80", Ok(0)).await;
    let ending = tokio::spawn(one.await.unwrap().unwrap().end());
    let silent = requests.recv().await.unwrap();
    assert!(!ending.await.unwrap());
    assert_eq!(table.count(), 0);
    drop(silent);
    let one = ask(&table, &far, port(80), "a client");
    drop(requests.recv().await.unwrap());
    assert_eq!(one.await.unwrap().err().unwrap().code, "connection_lost");
}
