//! A resume of `node://NAME` whose own roads are cut (T-1378, GitHub #390):
//! the pair's relay refuses each connection, and a gate before the DERP
//! server cuts the client off while the node stays there. After a while the
//! transit relay carries the session on, no byte lost, and the DERP road
//! takes it back; a blink stays on the DERP road, and with
//! `PODSSH_TRANSIT=no` the relay is never dialed. The transit relay is a
//! stand-in with magic-wormhole's words, on the loopback.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

use podssh_relay::session::{Decoder, Record};
use podssh_ws::http::request::read_request;
use podssh_ws::{frame, server};
use tokio::io::AsyncWriteExt;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::oneshot;
use tokio::task::AbortHandle;

use crate::derp_croc::store_pair;
use crate::{lines_of, wait_for, wait_within, Lab, Node};

/// A way to the DERP server at `to`. The node's connections, those until
/// `node_in`, stay; the others end with [`Gate::shut`], and new ones are
/// refused until [`Gate::open`].
pub(crate) struct Gate {
    pub(crate) port: u16,
    pub(crate) node_in: Arc<AtomicBool>,
    shut: Arc<AtomicBool>,
    clients: Arc<Mutex<Vec<AbortHandle>>>,
}

impl Gate {
    pub(crate) async fn start(to: u16) -> Gate {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let (shut, clients) = (Arc::new(AtomicBool::new(false)), Arc::<Mutex<Vec<AbortHandle>>>::default());
        let node_in = Arc::new(AtomicBool::new(false));
        let (is_shut, kept, others) = (shut.clone(), clients.clone(), node_in.clone());
        tokio::spawn(async move {
            while let Ok((mut from, _)) = listener.accept().await {
                if is_shut.load(Ordering::SeqCst) {
                    continue;
                }
                let copy = tokio::spawn(async move {
                    let Ok(mut to) = TcpStream::connect(("127.0.0.1", to)).await else { return };
                    let _ = tokio::io::copy_bidirectional(&mut from, &mut to).await;
                });
                if others.load(Ordering::SeqCst) {
                    kept.lock().unwrap().push(copy.abort_handle());
                }
            }
        });
        Gate { port, node_in, shut, clients }
    }

    pub(crate) fn shut(&self) {
        self.shut.store(true, Ordering::SeqCst);
        self.clients.lock().unwrap().drain(..).for_each(|copy| copy.abort());
    }

    pub(crate) fn open(&self) {
        self.shut.store(false, Ordering::SeqCst);
    }
}

type Session = Arc<podssh_ws::client::RelaySession<TcpStream>>;
/// Who waits, by token: its side, and how it gets the other end.
type Waiting = Arc<Mutex<HashMap<String, (String, oneshot::Sender<Session>)>>>;

/// The transit relay: two sides of one token meet, and it copies.
struct Transit {
    url: String,
    /// The meetings so far.
    met: Arc<AtomicUsize>,
    meetings: Arc<Mutex<Vec<AbortHandle>>>,
    /// The client's next `CLOSE` goes through, and the connection falls before
    /// the node's; that takes the word back.
    cuts_at_close: Arc<AtomicBool>,
}

impl Transit {
    async fn start() -> Transit {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("ws://127.0.0.1:{}/", listener.local_addr().unwrap().port());
        let (met, meetings) = (Arc::new(AtomicUsize::new(0)), Arc::<Mutex<Vec<AbortHandle>>>::default());
        let (count, kept, waiting) = (met.clone(), meetings.clone(), Waiting::default());
        let cuts_at_close = Arc::new(AtomicBool::new(false));
        let cuts = cuts_at_close.clone();
        tokio::spawn(async move {
            while let Ok((tcp, _)) = listener.accept().await {
                let one = tokio::spawn(visitor(tcp, waiting.clone(), count.clone(), cuts.clone()));
                kept.lock().unwrap().push(one.abort_handle());
            }
        });
        Transit { url, met, meetings, cuts_at_close }
    }

    fn met(&self) -> usize {
        self.met.load(Ordering::SeqCst)
    }

    /// Each connection so far ends, as at a relay that starts again.
    fn cut(&self) {
        self.meetings.lock().unwrap().drain(..).for_each(|one| one.abort());
    }
}

async fn visitor(mut tcp: TcpStream, waiting: Waiting, met: Arc<AtomicUsize>, cuts: Arc<AtomicBool>) -> Option<()> {
    let (head, pending) = read_request(&mut tcp, Vec::new()).await.ok()?;
    let key = server::check_upgrade(&head).ok()?;
    tcp.write_all(&server::switching(&key)).await.ok()?;
    let me: Session = Arc::new(server::session(tcp, pending, None));
    let first = me.read_frame().await.ok()?;
    let line = String::from_utf8(first.payload.to_vec()).ok()?;
    let (token, side) = line.trim_end().strip_prefix("please relay ")?.split_once(" for side ")?;
    let other = {
        let mut waiting = waiting.lock().unwrap();
        // One whose connection ended does not wait any more.
        waiting.retain(|_, (_, peer)| !peer.is_closed());
        match waiting.remove(token) {
            Some((theirs, peer)) if theirs != side => Ok(peer),
            _ => {
                let (tx, rx) = oneshot::channel();
                waiting.insert(token.to_string(), (side.to_string(), tx));
                Err(rx)
            }
        }
    };
    let peer = match other {
        // The first one carries both directions, and this one lives with it.
        Ok(first) => return first.send(me).ok(),
        Err(rx) => rx.await.ok()?,
    };
    met.fetch_add(1, Ordering::SeqCst);
    me.send_binary(b"ok\n").await.ok()?;
    peer.send_binary(b"ok\n").await.ok()?;
    let mute = AtomicBool::new(false);
    tokio::select! {
        _ = copy(&me, &peer, &cuts, &mute) => {}
        _ = copy(&peer, &me, &cuts, &mute) => {}
    }
    Some(())
}

/// The frames of `from` to `to`. While `cuts` waits, the node's `CLOSE` goes
/// nowhere, and the client's goes through and ends both ways once the node
/// had time to take it: `mute` holds what the node still says.
async fn copy(from: &Session, to: &Session, cuts: &AtomicBool, mute: &AtomicBool) -> Option<()> {
    // The hello, which names the part, and the proof come before the records.
    let (mut before, mut client, mut records) = (2, false, Decoder::new());
    loop {
        let got = from.read_frame().await.ok()?;
        if mute.load(Ordering::SeqCst) {
            return std::future::pending().await;
        }
        match got.opcode {
            frame::OPCODE_BINARY => {
                let mut bytes = got.payload.to_vec();
                match before {
                    0 => records.push(&bytes),
                    2 => client = bytes.get(1) == Some(&b'C'),
                    _ => {}
                }
                before -= before.min(1);
                let mut close = None;
                while let Ok(Some(record)) = records.next() {
                    close = matches!(record, Record::Close { .. }).then_some(record).or(close);
                }
                let close = close.filter(|_| cuts.load(Ordering::SeqCst));
                match close {
                    Some(close) if !client => {
                        let close = close.to_bytes().unwrap();
                        assert!(bytes.ends_with(&close), "the CLOSE is the last record");
                        bytes.truncate(bytes.len() - close.len());
                    }
                    Some(_) => {
                        cuts.store(false, Ordering::SeqCst);
                        mute.store(true, Ordering::SeqCst);
                        to.send_binary(&bytes).await.ok()?;
                        tokio::time::sleep(Duration::from_secs(1)).await;
                        return None;
                    }
                    None => {}
                }
                if !bytes.is_empty() {
                    to.send_binary(&bytes).await.ok()?;
                }
            }
            frame::OPCODE_CLOSE => return None,
            _ => {}
        }
    }
}

/// What is special in a rig.
#[derive(Clone, Copy, PartialEq)]
enum Shape {
    Plain,
    /// The session is a command on a warm mux of a home, whose process holds
    /// the roads.
    Mux,
    /// Another process of the same pair and key waits at the transit relay,
    /// and the node of the session does not.
    Wrong,
    /// The client has no DERP road: the transit relay carries it from the start.
    Transit,
}

/// A node on the DERP road behind the gate and on the transit road, and a
/// client's session of `cat` there.
struct Rig {
    gate: Gate,
    transit: Transit,
    client: Node,
    typed: Option<ChildStdin>,
    back: mpsc::Receiver<String>,
    said: mpsc::Receiver<String>,
    sent: usize,
    nodes: Vec<Node>,
    /// The words that started the first node, to start it again.
    node: Command,
    lab: Lab,
}

impl Rig {
    fn new(name: &str, set: &[(&str, &str)], words: &[&str]) -> Rig {
        Rig::with(name, set, words, Shape::Plain)
    }

    fn with(name: &str, set: &[(&str, &str)], words: &[&str], shape: Shape) -> Rig {
        let lab = Lab::new(name);
        lab.let_in();
        let (gate, transit) = lab.runtime.block_on(async { (Gate::start(lab.a.port).await, Transit::start().await) });
        store_pair(&lab.node_home);
        store_pair(&lab.client_home);
        let server = format!("127.0.0.1:{}", gate.port);
        let (key, allow) = (lab.node_home.join("node.key"), lab.allow.to_string_lossy().into_owned());
        let key = key.to_string_lossy().into_owned();
        let args = ["node", "lab", &lab.target, "--allow", &allow, "--key", &key, "--ca-file", &lab.ca, "--derp"];
        let mut node = crate::command(&lab.node_home, &args);
        let there = if shape == Shape::Wrong { "no" } else { transit.url.as_str() };
        node.args(["--derp-server", &server]).env("PODSSH_TRANSIT", there);
        let mut first = node.stdin(Stdio::null()).stderr(Stdio::piped()).spawn().unwrap();
        let lines = lines_of(&mut first);
        let mut nodes = vec![Node(first)];
        let ticket = crate::ticket_in(&wait_for(&lines, "ticket derp:"), "ticket derp:");
        gate.node_in.store(true, Ordering::SeqCst);
        // The node's lines go on, so that it never waits for their reader.
        std::thread::spawn(move || lines.iter().for_each(drop));

        if shape == Shape::Wrong {
            let home = lab.node_home.with_file_name("other");
            podssh_relay::cache::private_dir(&home).unwrap();
            store_pair(&home);
            let mut other = crate::command(&home, &args);
            other.args(["--derp-server", &lab.b.server()]).env("PODSSH_TRANSIT", &transit.url);
            let mut other = other.stdin(Stdio::null()).stderr(Stdio::piped()).spawn().unwrap();
            let lines = lines_of(&mut other);
            nodes.push(Node(other));
            wait_for(&lines, "ticket derp:");
            std::thread::spawn(move || lines.iter().for_each(drop));
        }

        let mut all = vec!["-v"];
        if shape != Shape::Transit {
            all.extend_from_slice(&["--derp-ticket", &ticket, "--derp-server", &server]);
        }
        all.extend_from_slice(words);
        let mux_home = lab.client_home.join("mux");
        let mut client = match shape {
            Shape::Plain | Shape::Wrong | Shape::Transit => {
                all.extend_from_slice(&["node://tester@lab", "cat"]);
                lab.ssh(&all)
            }
            Shape::Mux => {
                // The first run keeps the ticket, which a mux takes from there.
                all.extend_from_slice(&["node://tester@lab", "greet"]);
                let (code, _, err) = crate::run(&mut lab.ssh(&all));
                assert_eq!(code, 0, "{err}");
                let known = format!("UserKnownHostsFile={}", lab.known);
                let start = ["mux", "start", "-o", "BatchMode=yes", "-o", &known, "--client-key", &lab.client_key];
                let mut start = crate::command(&lab.client_home, &start);
                start.arg("node://tester@lab").env("PODSSH_MUX_HOME", &mux_home).env("PODSSH_TRANSIT", &transit.url);
                start.env("PODSSH_DERP_SERVER", &server).env("SSL_CERT_FILE", &lab.ca);
                let (code, _, err) = crate::run(&mut start);
                assert_eq!(code, 0, "mux start: {err}");
                crate::command(&lab.client_home, &["mux", "exec", "node://tester@lab", "cat"])
            }
        };
        client.env("PODSSH_MUX_HOME", &mux_home);
        client.env("PODSSH_TRANSIT", &transit.url).envs(set.iter().copied());
        let mut client: Child =
            client.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        let said = lines_of(&mut client);
        let (tx, back) = mpsc::channel();
        let stdout = client.stdout.take().unwrap();
        std::thread::spawn(move || {
            BufReader::new(stdout).lines().map_while(Result::ok).all(|line| tx.send(line).is_ok())
        });
        let typed = client.stdin.take();
        let mut rig = Rig { gate, transit, client: Node(client), typed, back, said, sent: 0, nodes, node, lab };
        rig.echoes(100);
        rig
    }

    /// `n` more numbered lines go out.
    fn types(&mut self, n: usize) {
        let typed = self.typed.as_mut().unwrap();
        for _ in 0..n {
            self.sent += 1;
            writeln!(typed, "line {}", self.sent).unwrap();
        }
        typed.flush().unwrap();
    }

    /// `n` more lines go out, and they come back, each once and in order,
    /// with those typed since the last look.
    fn echoes(&mut self, n: usize) {
        let first = self.sent + 1;
        self.types(n);
        self.come_back(first);
    }

    fn come_back(&mut self, first: usize) {
        for at in first..=self.sent {
            let line = self.back.recv_timeout(Duration::from_secs(60)).unwrap_or_else(|e| {
                panic!("line {at} did not come back ({e}): {:#?}", self.said.try_iter().collect::<Vec<_>>())
            });
            assert_eq!(line, format!("line {at}"));
        }
    }

    /// The input ends, and so does the session, with exit 0.
    fn ends(mut self) -> Vec<String> {
        drop(self.typed.take());
        let deadline = Instant::now() + Duration::from_secs(30);
        let code = loop {
            if let Some(status) = self.client.0.try_wait().unwrap() {
                break status.code();
            }
            assert!(Instant::now() < deadline, "the client did not end");
            std::thread::sleep(Duration::from_millis(50));
        };
        let said: Vec<String> = self.said.try_iter().collect();
        assert_eq!(code, Some(0), "{said:#?}");
        assert!(self.back.try_iter().next().is_none(), "nothing came twice");
        drop(self.lab.runtime);
        said
    }
}

#[test]
fn a_session_whose_own_roads_are_cut_goes_on_over_the_transit_relay_and_back() {
    let mut rig = Rig::new("resume-transit", &[], &[]);
    assert_eq!(rig.transit.met(), 0, "the DERP road carries it");
    rig.gate.shut();
    let first = rig.sent + 1;
    rig.types(500);
    let begun = Instant::now();
    let said = wait_for(&rig.said, "the session goes on over the transit road, a last fallback");
    eprintln!("on the transit road {:?} after the cut", begun.elapsed());
    assert!(begun.elapsed() >= Duration::from_secs(12), "too soon: {said:#?}");
    rig.come_back(first);
    rig.echoes(100);
    assert_eq!(rig.transit.met(), 1);

    // The DERP road is back, and the next resume takes it.
    rig.gate.open();
    rig.transit.cut();
    let first = rig.sent + 1;
    rig.types(500);
    wait_for(&rig.said, "the session is back on a road of its own, the DERP road");
    rig.come_back(first);
    rig.ends();
}

#[test]
fn a_blink_of_5_s_stays_on_the_own_road() {
    let mut rig = Rig::new("resume-blink", &[], &[]);
    rig.gate.shut();
    let first = rig.sent + 1;
    rig.types(500);
    std::thread::sleep(Duration::from_secs(5));
    rig.gate.open();
    let mut said = wait_for(&rig.said, "the session resumed after");
    rig.come_back(first);
    assert_eq!(rig.transit.met(), 0, "no byte went to the transit relay: {said:#?}");
    said.extend(rig.ends());
    assert!(!said.iter().any(|line| line.contains("the session goes on over")), "{said:#?}");
}

#[test]
fn podssh_transit_no_holds_at_a_resume_too() {
    let mut rig = Rig::new("resume-off", &[("PODSSH_TRANSIT", "no")], &["--resume-deadline", "1m"]);
    rig.gate.shut();
    rig.types(1);
    // podssh tries for the whole minute of --resume-deadline before it says so.
    let said = wait_within(&rig.said, "no new link within 60 s", Duration::from_secs(90));
    assert_eq!(rig.transit.met(), 0, "{said:#?}");
    assert!(!said.iter().any(|line| line.contains("last fallback")), "{said:#?}");
    drop(rig.client);
    drop(rig.lab.runtime);
}

/// Another process of the pair answers first, at the transit relay, and does
/// not know the session: the session lives, says so once, and goes on when
/// its own road is back.
#[test]
fn a_wrong_process_at_the_transit_relay_does_not_end_the_session() {
    let mut rig = Rig::with("resume-wrong", &[], &[], Shape::Wrong);
    rig.gate.shut();
    let first = rig.sent + 1;
    rig.types(500);
    let mut said = wait_for(&rig.said, "what answers on the transit road does not take the session (unknown session");
    assert!(rig.transit.met() > 0);
    rig.gate.open();
    rig.come_back(first);
    rig.echoes(100);
    said.extend(rig.ends());
    let lines = |part: &str| said.iter().filter(|line| line.contains(part)).count();
    assert_eq!((lines("what answers on the transit road"), lines("goes on over")), (1, 0), "{said:#?}");
}

/// A mux over `node://` rides on the same roads: its running command goes on
/// over the transit relay, no byte lost.
#[cfg(unix)]
#[test]
fn a_command_on_a_warm_mux_goes_on_over_the_transit_relay() {
    let mut rig = Rig::with("resume-mux", &[], &[], Shape::Mux);
    assert_eq!(rig.transit.met(), 0, "the DERP road carries it");
    rig.gate.shut();
    let first = rig.sent + 1;
    rig.types(500);
    rig.come_back(first);
    assert!(rig.transit.met() > 0);
    let stop = ["mux", "stop", "node://tester@lab"];
    let mut stop = crate::command(&rig.lab.client_home, &stop);
    stop.env("PODSSH_MUX_HOME", rig.lab.client_home.join("mux"));
    drop(rig.typed.take());
    let (code, _, err) = crate::run(&mut stop);
    assert_eq!(code, 0, "{err}");
    drop(rig.lab.runtime);
}

/// The session ended, the node took its `CLOSE` and forgot it, and the link
/// over the transit relay fell before the answer: the client ends clean, with
/// 0 and in seconds, as the node's "unknown session" says that it had it.
#[test]
fn a_session_that_ended_does_not_wait_for_the_answer_that_its_link_lost() {
    let rig = Rig::with("resume-closed", &[("PODSSH_DERP", "no")], &[], Shape::Transit);
    assert_eq!(rig.transit.met(), 1, "the transit relay carries it");
    rig.transit.cuts_at_close.store(true, Ordering::SeqCst);
    let (met, begun) = (rig.transit.met.clone(), Instant::now());
    let said = rig.ends();
    eprintln!("the client ended {:?} after its input", begun.elapsed());
    assert!(met.load(Ordering::SeqCst) >= 2, "the node was asked again: {said:#?}");
    assert!(!said.iter().any(|line| line.contains("does not take the session")), "{said:#?}");
}

/// A node that started again, met only over the transit relay: the session
/// ends at its third refusal, with a true line and 255, and not at the end of
/// the wait.
#[test]
#[ignore = "some 4 minutes: the pauses between the refusals"]
fn a_node_that_started_again_ends_the_session_at_its_third_refusal() {
    let mut rig = Rig::with("resume-restart", &[("PODSSH_DERP", "no")], &[], Shape::Transit);
    rig.nodes.clear();
    rig.transit.cut();
    let mut again = rig.node.spawn().unwrap();
    let lines = lines_of(&mut again);
    rig.nodes.push(Node(again));
    std::thread::spawn(move || lines.iter().for_each(drop));
    let begun = Instant::now();
    let code = loop {
        if let Some(status) = rig.client.0.try_wait().unwrap() {
            break status.code();
        }
        assert!(begun.elapsed() < Duration::from_secs(420), "{:#?}", rig.said.try_iter().collect::<Vec<_>>());
        std::thread::sleep(Duration::from_millis(200));
    };
    let said: Vec<String> = rig.said.iter().collect();
    eprintln!("the session ended {:?} after the restart: {said:#?}", begun.elapsed());
    assert_eq!(code, Some(255));
    assert!(begun.elapsed() > Duration::from_secs(120));
    assert!(said.iter().any(|line| line.contains("does not take the session (unknown session")));
    assert!(said.iter().any(|line| line.contains("could not go on") && line.contains("unknown session")));
    drop(rig.lab.runtime);
}
