//! A line between a mux and its server that a test makes slow or silent. What
//! the mux wrote before it closed still arrives, as on a real one: only the
//! server's own file tells which command ran.

use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::Arc;
use std::time::Duration;

use podssh_cli::mux::frame::{self, Kind};
use podssh_cli::mux::home::{client, place::Home, wire};
use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::tcp::{OwnedReadHalf, OwnedWriteHalf};
use tokio::net::{TcpListener, TcpStream};
use tokio::runtime::Runtime;
use tokio::time::{sleep, sleep_until, Instant};

use crate::mux_home_kit::Lab;

/// The slow line, each way.
pub const SLOW: Duration = Duration::from_millis(400);

#[derive(Default)]
pub struct Line {
    /// Nothing passes, and nothing is lost.
    pub held: AtomicBool,
    pub slow: AtomicBool,
    delay: Duration,
    /// Each connection ends, and what is under way with it.
    pub cut: AtomicBool,
}

impl Line {
    /// The line of the machine `name` of `lab`.
    pub fn of(lab: &Lab, name: &str, rt: &Runtime) -> (Arc<Line>, u16) {
        Self::with_delay(lab, name, rt, SLOW)
    }

    pub fn with_delay(lab: &Lab, name: &str, rt: &Runtime, delay: Duration) -> (Arc<Line>, u16) {
        let line = Arc::new(Line { delay, ..Line::default() });
        let listener = rt.block_on(TcpListener::bind("127.0.0.1:0")).unwrap();
        let (at, port, own) = (listener.local_addr().unwrap().port(), lab.port(), line.clone());
        rt.spawn(async move {
            while let Ok((near, _)) = listener.accept().await {
                let Ok(far) = TcpStream::connect(("127.0.0.1", port)).await else { continue };
                near.set_nodelay(true).unwrap();
                far.set_nodelay(true).unwrap();
                let ((a, b), (c, d)) = (near.into_split(), far.into_split());
                tokio::spawn(own.clone().copy(a, d));
                tokio::spawn(own.clone().copy(c, b));
            }
        });
        lab.put(&["change", name], &lab.words(at));
        (line, at)
    }

    async fn copy(self: Arc<Self>, mut rd: OwnedReadHalf, mut wr: OwnedWriteHalf) {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let own = self.clone();
        let reader = tokio::spawn(async move {
            let mut buf = vec![0; 16384];
            while let Ok(n @ 1..) = rd.read(&mut buf).await {
                let late = if own.slow.load(SeqCst) { own.delay } else { Duration::ZERO };
                if tx.send((Instant::now() + late, buf[..n].to_vec())).is_err() {
                    break;
                }
            }
        });
        let passed = async {
            while let Some((at, data)) = rx.recv().await {
                sleep_until(at).await;
                while self.held.load(SeqCst) {
                    sleep(Duration::from_millis(2)).await;
                }
                if wr.write_all(&data).await.is_err() {
                    return;
                }
            }
        };
        let cut = async {
            while !self.cut.load(SeqCst) {
                sleep(Duration::from_millis(5)).await;
            }
        };
        tokio::select! {
            () = passed => {}
            () = cut => {}
        }
        reader.abort();
    }
}

/// How a client of `mux exec` heard of its command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Heard {
    /// Surely never sent, with the exit code and the reason.
    NotSent(i32, String),
    Ended(i32),
    /// It was sent, and nobody said how it ended.
    Unknown,
}

/// Run `command` as `id` once, as `mux exec` does.
pub async fn exec(home: Home, name: &'static str, id: String, command: String) -> Heard {
    tokio::time::timeout(Duration::from_secs(60), async {
        let mut talk = match client::reach(&home, name, Duration::from_secs(30)).await {
            Ok(talk) => talk,
            Err(fail) => return Heard::NotSent(fail.exit, fail.code.into()),
        };
        let request = wire::request("exec", json!({"command": command, "told": true, "id": id}));
        let _ = talk.send(Kind::Request, &request).await;
        let _ = frame::write(&mut talk.stream, Kind::StdinEof, &[]).await;
        while let Ok(Some((kind, body))) = talk.frames.next(&mut talk.stream).await {
            match kind {
                Kind::Sent => {}
                Kind::Reply => {
                    let reply: Value = serde_json::from_slice(&body).unwrap();
                    if reply["ok"] != true {
                        let why = reply["reason_code"].as_str().unwrap_or_default();
                        // As the client of a home gives it.
                        let code = if why == "not_running" { 69 } else { reply["code"].as_i64().unwrap() as i32 };
                        return Heard::NotSent(code, why.into());
                    }
                }
                Kind::Exit => {
                    let ended = frame::Ended::parse(&body).unwrap();
                    return if ended.why.is_some() { Heard::Unknown } else { Heard::Ended(ended.code) };
                }
                _ => {}
            }
        }
        Heard::Unknown
    })
    .await
    .expect("the mux answered")
}

/// The command `id`, which writes its name to the server's file.
pub fn writes(lab: &Lab, id: &str, then: &str) -> String {
    format!("echo {id} $(date +%s%N) >>{}; {then}", lab.dir.join("ran").display())
}

/// What ran by now.
pub fn ran(lab: &Lab) -> Vec<String> {
    starts(lab).into_iter().map(|(id, _)| id).collect()
}

/// The sshd and the client use the same clock on loopback.
pub fn starts(lab: &Lab) -> Vec<(String, u128)> {
    let text = match std::fs::read_to_string(lab.dir.join("ran")) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Vec::new(),
        Err(e) => panic!("{e}"),
    };
    text.lines()
        .map(|line| {
            let (id, time) = line.split_once(' ').unwrap();
            (id.to_string(), time.parse().unwrap())
        })
        .collect()
}

/// The ids of `remaining`.
pub fn named(value: &Value) -> Vec<String> {
    let rows = value["remaining"].as_array().cloned().unwrap_or_default();
    rows.iter().map(|row| row["id"].as_str().unwrap().to_string()).collect()
}
