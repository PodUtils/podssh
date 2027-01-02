//! What happens between the word that a command can go and the client's answer
//! to it (`src/mux/engine/exec.rs`): the command runs at most once, and never
//! for a client that gave no answer.
use std::time::{Duration, Instant};

use podssh_cli::mux::frame::{self, Kind};
use podssh_cli::mux::home::{client, wire};
use serde_json::{json, Value};

use super::{ran, runtime, wait, writes, Lab, Line, SeqCst, LIMIT};

/// A client of `exec` in the hand of a test.
struct Asker(wire::Talk);

impl Asker {
    /// Ask for `command` with `input`, up to the word that it can go.
    async fn sent(lab: &Lab, name: &str, command: String, input: &[u8]) -> Asker {
        let mut talk = client::reach(&lab.home, name, LIMIT).await.unwrap();
        let ask = json!({"command": command, "told": true, "answers": true, "id": "asked"});
        talk.send(Kind::Request, &wire::request("exec", ask)).await.unwrap();
        for piece in input.chunks(8192) {
            frame::write(&mut talk.stream, Kind::Stdin, piece).await.unwrap();
        }
        frame::write(&mut talk.stream, Kind::StdinEof, b"").await.unwrap();
        let mut asker = Asker(talk);
        assert_eq!(asker.next().await.unwrap().0, Kind::Asks, "the first word of all");
        assert_eq!(asker.next().await.unwrap().0, Kind::Sent);
        asker
    }

    async fn next(&mut self) -> Option<(Kind, Vec<u8>)> {
        loop {
            let got = tokio::time::timeout(LIMIT, self.0.frames.next(&mut self.0.stream)).await;
            match got.expect("a word of the mux").ok()? {
                Some((Kind::Message, _)) => {}
                got => return got,
            }
        }
    }

    async fn go(&mut self) {
        frame::write(&mut self.0.stream, Kind::Go, b"").await.unwrap();
    }

    async fn reply(&mut self) -> Value {
        let (kind, body) = self.next().await.expect("a reply");
        assert_eq!(kind, Kind::Reply);
        serde_json::from_slice(&body).unwrap()
    }

    /// The rest of a command that ran: its output and its code.
    async fn end(&mut self) -> (Vec<u8>, i32) {
        assert_eq!(self.reply().await["ok"], true);
        let mut out = Vec::new();
        loop {
            match self.next().await.expect("the status") {
                (Kind::Stdout, data) => out.extend(data),
                (Kind::Exit, data) => return (out, frame::Ended::parse(&data).unwrap().code),
                _ => {}
            }
        }
    }
}

/// The client went, or stands still: nothing ran, and its place at the server
/// is free again.
#[test]
fn with_no_answer_nothing_runs_and_the_place_is_free() {
    let Some(lab) = Lab::with_server(1, "MaxSessions 1\n") else { return };
    lab.start();
    runtime().block_on(async {
        drop(Asker::sent(&lab, "m1", writes(&lab, "gone", "true"), b"").await);
        let began = Instant::now();
        let mut still = Asker::sent(&lab, "m1", writes(&lab, "still", "true"), b"").await;
        assert!(began.elapsed() < Duration::from_secs(5), "the place of a client that went: {:?}", began.elapsed());
        let why = still.reply().await;
        assert_eq!((&why["code"], &why["reason_code"]), (&75.into(), &"no_answer".into()), "{why}");
        // Too late: it is over.
        let _ = frame::write(&mut still.0.stream, Kind::Go, b"").await;
        let mut next = Asker::sent(&lab, "m1", writes(&lab, "next", "exit 4"), b"").await;
        next.go().await;
        assert_eq!(next.end().await.1, 4);
    });
    assert_eq!(ran(&lab), ["next"]);
    lab.good(&["stop", "m1", "--drain", "5"]);
}

/// The lock file and the stop come while the client thinks: its answer changes
/// nothing, and it hears that nothing was sent.
#[test]
fn a_lock_and_a_stop_before_the_answer_win() {
    let Some(lab) = Lab::new(1) else { return };
    let lock = lab.dir.join("lock");
    lab.add("guarded", &["--lock-file", lock.to_str().unwrap()]);
    lab.start();
    runtime().block_on(async {
        let mut locked = Asker::sent(&lab, "guarded", writes(&lab, "locked", "true"), b"").await;
        std::fs::write(&lock, "kept for a repair").unwrap();
        locked.go().await;
        let why = locked.reply().await;
        assert_eq!((&why["code"], &why["error"]), (&77.into(), &"locked: kept for a repair".into()), "{why}");

        let mut stopped = Asker::sent(&lab, "m1", writes(&lab, "stopped", "true"), b"").await;
        let (code, report) = lab.ask(&["stop", "m1", "--drain", "5"]);
        assert_eq!((code, report["remaining"].as_array().unwrap().len()), (0, 0), "{report}");
        let _ = frame::write(&mut stopped.0.stream, Kind::Go, b"").await;
        if let Some((kind, body)) = stopped.next().await {
            let why: Value = serde_json::from_slice(&body).unwrap();
            assert_eq!((kind, &why["ok"], &why["reason_code"]), (Kind::Reply, &false.into(), &"not_running".into()));
        }
    });
    std::thread::sleep(Duration::from_millis(500));
    assert!(ran(&lab).is_empty(), "{:?}", ran(&lab));
}

/// The connection breaks under a command that has its answer and was not
/// written: the next connection takes it, once, with all of its input.
#[test]
fn a_line_lost_before_the_answer_costs_a_new_connection_and_no_command() {
    let Some(lab) = Lab::new(1) else { return };
    let rt = runtime();
    let (line, _) = Line::of(&lab, "m1", &rt);
    lab.start();
    let input = vec![b'x'; 900_000];
    rt.block_on(async {
        let mut asker = Asker::sent(&lab, "m1", writes(&lab, "once", "wc -c"), &input).await;
        line.cut.store(true, SeqCst);
        wait("the loss is seen", LIMIT, || (lab.machine("m1")["connected"] == false).then_some(()));
        line.cut.store(false, SeqCst);
        asker.go().await;
        let (out, code) = asker.end().await;
        assert_eq!((String::from_utf8_lossy(&out).trim(), code), ("900000", 0));
    });
    assert_eq!(ran(&lab), ["once"]);
}

/// A client of an older podssh says nothing of an answer, and waits for none.
#[test]
fn a_client_that_does_not_answer_is_served_as_before() {
    let Some(lab) = Lab::new(1) else { return };
    lab.start();
    runtime().block_on(async {
        for told in [false, true] {
            let mut talk = client::reach(&lab.home, "m1", LIMIT).await.unwrap();
            let ask = json!({"command": "echo old", "told": told});
            talk.send(Kind::Request, &wire::request("exec", ask)).await.unwrap();
            let (mut asker, mut kinds) = (Asker(talk), Vec::new());
            while let Some((kind, _)) = asker.next().await {
                kinds.push(kind);
            }
            let want = [Kind::Sent, Kind::Reply, Kind::Stdout, Kind::Exit];
            assert_eq!(kinds, want[usize::from(!told)..], "told {told}");
        }
    });
}

/// A held session can still write to the old sshd after a settings change.
/// Only the new connection may receive a command that was waiting for Go.
#[test]
fn a_replaced_connection_gets_no_command_after_go() {
    let Some(lab) = Lab::new(1) else { return };
    lab.start();
    let connection = "echo \"$SSH_CONNECTION\"";
    let current = || {
        let out = lab.typed(&["exec", "-n", "m1", connection], b"");
        assert!(out.status.success());
        out.stdout
    };
    let first = current();
    runtime().block_on(async {
        let mut asker = Asker::sent(&lab, "m1", writes(&lab, "once", connection), b"").await;
        lab.good(&["change", "m1", "--ahead", "1"]);
        let next = current();
        assert!(next != first, "the mux must have changed connections");
        asker.go().await;
        let (out, code) = asker.end().await;
        assert_eq!(code, 0);
        assert!(out == next, "Go dispatched on the replaced connection");
    });
    assert_eq!(ran(&lab), ["once"]);
}
