//! The far listeners of a warm connection against a stock OpenSSH server.
#![cfg(unix)]

mod warm_kit;

use std::ops::Deref;
use std::sync::Arc;
use std::time::Duration;

use podssh_ssh::outcome::Scope;
use podssh_ssh::warm::listeners::{At, Far, Listener, Listeners, On};
use podssh_ssh::warm::upstream::{Arrival, Refused, Sink};
use podssh_ssh::Connection;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::mpsc;
use warm_kit::{free_port, Sshd};

#[derive(Clone)]
struct Shared(Arc<Connection>);

impl Deref for Shared {
    type Target = Connection;

    fn deref(&self) -> &Connection {
        &self.0
    }
}

/// A connection with a record of its own, as each of a mux has.
struct Lab {
    table: Arc<Listeners>,
    far: Arc<dyn Far>,
    conn: Shared,
}

impl Lab {
    async fn new(sshd: &Sshd, delay: Option<Duration>) -> Lab {
        let scope = Scope::new();
        let conn = Shared(Arc::new(scope.run(sshd.connect(delay)).await));
        Lab { table: scope.listeners(), far: Arc::new(On(conn.clone())), conn }
    }

    async fn listen(&self, port: u32, sink: Sink) -> Result<Listener, Refused> {
        let at = At::Port("127.0.0.1".into(), port);
        self.table.listen(self.far.clone(), at, "a test".into(), sink).await
    }
}

/// Answers each connection with `word` and what it sends.
fn echo(word: &'static str) -> Sink {
    Arc::new(move |arrival: Arrival| {
        tokio::spawn(async move {
            arrival.reply.accept().await;
            let (mut read, mut write) = tokio::io::split(arrival.channel.into_stream());
            write.write_all(word.as_bytes()).await.unwrap();
            tokio::io::copy(&mut read, &mut write).await.unwrap();
            write.shutdown().await.unwrap();
        });
    })
}

async fn said(port: u32, text: &str) -> String {
    let mut stream = TcpStream::connect(("127.0.0.1", port as u16)).await.unwrap();
    stream.write_all(text.as_bytes()).await.unwrap();
    stream.shutdown().await.unwrap();
    let mut got = String::new();
    stream.read_to_string(&mut got).await.unwrap();
    got
}

async fn bound(port: u32) -> bool {
    TcpStream::connect(("127.0.0.1", port as u16)).await.is_ok()
}

/// Each connection goes to the listener of its own port, a port that the
/// server chose too, whose first connection can come before its number does.
#[tokio::test(flavor = "multi_thread")]
async fn each_connection_finds_its_listener_and_end_frees_the_port() {
    let Some(sshd) = Sshd::start("listen", "") else { return };
    let lab = Lab::new(&sshd, None).await;
    let (a, b) = (u32::from(free_port()), u32::from(free_port()));
    let (one, two, any) = tokio::join!(lab.listen(a, echo("a")), lab.listen(b, echo("b")), lab.listen(0, echo("c")));
    let (one, two, any) = (one.unwrap(), two.unwrap(), any.unwrap());
    assert_eq!(
        (said(a, "1").await, said(b, "2").await, said(any.port, "3").await),
        ("a1".into(), "b2".into(), "c3".into())
    );
    assert!(one.end().await, "the server said that the port is free");
    assert!(!bound(a).await, "it is still bound after end()");
    assert_eq!(said(b, "4").await, "b4");
    drop((two, any));
    assert!(!lab.conn.is_closed());
}

/// Who asks can go before the answer, as a client does that ends: the port
/// is free soon after, and not held for as long as the connection lives.
#[tokio::test(flavor = "multi_thread")]
async fn a_request_given_up_leaves_no_port_behind() {
    let Some(sshd) = Sshd::start("given-up", "") else { return };
    let lab = Lab::new(&sshd, Some(Duration::from_millis(100))).await;
    let port = u32::from(free_port());
    let gave_up = tokio::time::timeout(Duration::from_millis(20), lab.listen(port, echo(""))).await;
    assert!(gave_up.is_err(), "the answer cannot be there yet");
    let mut was = false;
    for _ in 0..200 {
        let now = bound(port).await;
        if was && !now {
            return;
        }
        was |= now;
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    panic!("the port was bound: {was}, and never let go");
}

/// What an sshd says of a port that it does not listen on, by its settings.
#[tokio::test(flavor = "multi_thread")]
async fn a_forbidden_forward_is_told_from_a_taken_port() {
    let taken = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let held = u32::from(taken.local_addr().unwrap().port());
    let free = u32::from(free_port());
    let rows = [
        ("", held, "port_held"),
        ("DisableForwarding yes", free, "forward_refused"),
        ("AllowTcpForwarding no", free, "forward_refused"),
        ("AllowTcpForwarding local", free, "forward_refused"),
        ("PermitListen 1", free, "forward_refused"),
    ];
    for (settings, port, code) in rows {
        let Some(sshd) = Sshd::start("refused", settings) else { return };
        let lab = Lab::new(&sshd, None).await;
        let refused = lab.listen(port, echo("")).await.err().unwrap();
        assert_eq!(refused.code, code, "{settings:?}: {}", refused.text);
    }
}

/// Two connections of one process have a table each: a channel that comes on
/// one never goes to the listener of the other.
#[tokio::test(flavor = "multi_thread")]
async fn two_connections_keep_their_listeners_apart() {
    let Some(sshd) = Sshd::start("apart", "") else { return };
    let (one, two) = (Lab::new(&sshd, None).await, Lab::new(&sshd, None).await);
    let (tell, mut told) = mpsc::unbounded_channel();
    let tell: Sink = Arc::new(move |arrival: Arrival| tell.send(arrival.port).unwrap());
    let port = u32::from(free_port());
    let first = one.listen(port, tell).await.unwrap();
    assert_eq!(two.listen(port, echo("")).await.err().unwrap().code, "port_held", "another connection has it");
    let mut far = TcpStream::connect(("127.0.0.1", port as u16)).await.unwrap();
    assert_eq!(told.recv().await, Some(port));
    // The sink dropped the arrival, which refuses it: the far side sees an end.
    let got = tokio::time::timeout(Duration::from_secs(10), far.read(&mut [0; 8])).await.expect("the end");
    assert!(matches!(got, Ok(0) | Err(_)), "{got:?}");
    assert!(first.end().await);
    assert!(two.listen(port, echo("")).await.is_ok(), "the other connection takes it now");
}
