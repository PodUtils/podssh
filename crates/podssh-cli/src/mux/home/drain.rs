//! `drain` in the process of a home: the end of one machine here and in the
//! process before this one, which still ends its commands after it gave its
//! name away. The stream between the two, on which the new one said `taken`,
//! carries it: a request has a number, and its answer the same. The one that
//! leaves says at its end what it cannot say the end of (`left`), so that the
//! new one can name it later. An older podssh reads no request there: then
//! nobody can name its commands, only that it still has some.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use pod_core::lock::{FileLock, Mode};
use serde_json::{json, Value};
use tokio::sync::{mpsc, oneshot};
use tokio::time::Instant;

use super::host::{Client, Host};
use super::status::ProcessStatus;
use super::wire::{self, Talk};
use crate::mux::engine::sent::Left;
use crate::mux::frame::Kind;

/// How long after its time a drain of another process may answer: it ends the
/// connection first.
pub const LATER: Duration = Duration::from_secs(6);
/// How long the last word to the new process may take.
const LAST_WORD: Duration = Duration::from_secs(2);
/// How long a process that said its last word may still be there.
const ENDS: Duration = Duration::from_millis(500);
const STEP: Duration = Duration::from_millis(50);

/// The request that ends the machine `name` within `bound`.
pub fn request(name: &str, bound: Duration) -> Value {
    wire::request("drain", json!({"name": name, "within_ms": u64::try_from(bound.as_millis()).unwrap_or(u64::MAX)}))
}

/// Whether the other end knows `drain`; it does nothing else.
pub fn known() -> Value {
    wire::request("drain", Value::Null)
}

/// End the machine that `request` names: `remaining` and `unnamed`.
pub async fn run(host: &Arc<Host>, request: &Value) -> Value {
    let Some(name) = request["name"].as_str() else { return json!({"ok": true}) };
    let until = Instant::now() + Duration::from_millis(wire::number(request, "within_ms").min(86_400_000));
    let (mut left, before) = tokio::join!(host.machines.drain(name, until), before(host, name, until));
    // An unreachable predecessor can have pending opens as well as commands.
    // Report the known IDs even when that group cannot answer.
    left.add(before.unwrap_or_else(|| Left::unnamed(1)));
    left.add(host.machines.inherited(name));
    // A raw caller or an older client has no write-ahead stop record.
    // Preserve its reply before the first wait at which it could be lost.
    if request["journaled"] != true && !left.is_empty() {
        host.machines.inherit(name, left.clone());
    }
    if host.has_name() {
        // Somebody may have started it again meanwhile.
        host.reload().await;
    }
    let mut answer = left.value();
    answer["ok"] = true.into();
    answer
}

/// The same in the process before this one.
async fn before(host: &Host, name: &str, until: Instant) -> Option<Left> {
    let one = Left::unnamed(1);
    let line = host.before.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone();
    if let Some(line) = line.filter(|line| line.knows && !line.is_over()) {
        let (reply, answer) = oneshot::channel();
        let bound = until.saturating_duration_since(Instant::now());
        let mut ask = request(name, bound);
        ask["journaled"] = true.into();
        let sent = line.asks.send((ask, reply)).is_ok();
        return match tokio::time::timeout_at(until + LATER, answer).await {
            Ok(Ok(answer)) if sent && wire::yes(&answer) => Some(Left::of(&answer)),
            Ok(Ok(_)) => None,
            // It ended: what it could not name is inherited by now.
            Ok(_) if line.said_left.load(Ordering::SeqCst) => Some(Left::default()),
            _ if !older(host) => Some(one),
            _ => None,
        };
    }
    let until = until.max(Instant::now() + ENDS);
    while older(host) {
        if Instant::now() >= until {
            return None;
        }
        tokio::time::sleep(STEP).await;
    }
    Some(Left::default())
}

/// Whether a process lives that gave its name away and takes no request.
fn older(host: &Host) -> bool {
    // One that retires holds the lock itself.
    host.before_ends.load(Ordering::SeqCst)
        || !host.retiring.load(Ordering::SeqCst)
            && matches!(FileLock::try_lock_existing(&leaving(host), Mode::Exclusive), Ok(None))
}

/// Held by each process that has given its name away, until it ends.
fn leaving(host: &Host) -> PathBuf {
    host.home.leaving(host.who())
}

type Asked = (Value, oneshot::Sender<Value>);

/// The stream to the process before this one.
#[derive(Clone)]
pub(super) struct Before {
    /// It, and those before it.
    pub(super) processes: Vec<ProcessStatus>,
    asks: mpsc::UnboundedSender<Asked>,
    knows: bool,
    /// It said what it leaves.
    said_left: Arc<AtomicBool>,
}

impl Before {
    fn is_over(&self) -> bool {
        self.asks.is_closed()
    }
}

/// In the new process: the old one is there until its stream ends. `knows`:
/// it reads requests there.
pub(super) fn watch_before(host: &Arc<Host>, talk: Talk, answer: &Value) {
    let knows = answer["drains"] == true;
    let (asks, asked) = mpsc::unbounded_channel();
    let said_left = Arc::<AtomicBool>::default();
    let processes = ProcessStatus::of_retired(answer, host.only.clone());
    let line = Before { processes, asks, knows, said_left: said_left.clone() };
    *host.before.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(line);
    host.before_ends.store(true, Ordering::SeqCst);
    let host = host.clone();
    tokio::spawn(async move {
        carry(&host, talk, asked, &said_left).await;
        if knows && !said_left.load(Ordering::SeqCst) {
            host.log.say("the process before this one ended with no word of its commands");
            host.machines.inherit_unnamed();
        }
        host.before_ends.store(false, Ordering::SeqCst);
    });
}

async fn carry(host: &Host, mut talk: Talk, mut asked: mpsc::UnboundedReceiver<Asked>, said_left: &AtomicBool) {
    let (mut waits, mut next) = (HashMap::new(), 0u64);
    loop {
        tokio::select! {
            biased;
            got = talk.frames.next(&mut talk.stream) => match got {
                Ok(Some((Kind::Reply, body))) => {
                    let answer: Value = serde_json::from_slice(&body).unwrap_or_default();
                    let reply: Option<oneshot::Sender<Value>> = waits.remove(&wire::number(&answer, "ask"));
                    let _ = reply.map(|reply| reply.send(answer));
                }
                Ok(Some((Kind::Request, body))) => {
                    let said: Value = serde_json::from_slice(&body).unwrap_or_default();
                    if said["op"] == "left" {
                        for machine in said["machines"].as_array().into_iter().flatten() {
                            host.machines.inherit(machine["name"].as_str().unwrap_or_default(), Left::of(machine));
                        }
                        said_left.store(true, Ordering::SeqCst);
                    }
                }
                Ok(Some(_)) => {}
                Ok(None) | Err(_) => return,
            },
            Some((mut ask, reply)) = asked.recv() => {
                next += 1;
                ask["ask"] = next.into();
                waits.insert(next, reply);
                if talk.send(Kind::Request, &ask).await.is_err() {
                    return;
                }
            }
        }
    }
}

/// The stream of the old process to the new one: its last word goes here.
pub(super) struct ToNew {
    words: mpsc::UnboundedSender<(Value, oneshot::Sender<()>)>,
}

/// In the old process: answer the new one until this process ends.
pub(super) fn answer_new(host: &Arc<Host>, talk: Talk) {
    let (words, said) = mpsc::unbounded_channel();
    let line = ToNew { words };
    *host.to_new.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(line);
    tokio::spawn(answers(host.clone(), talk, said));
}

async fn answers(host: Arc<Host>, mut talk: Talk, mut said: mpsc::UnboundedReceiver<(Value, oneshot::Sender<()>)>) {
    let (done, mut ready) = mpsc::unbounded_channel::<(Client, Value)>();
    loop {
        tokio::select! {
            got = talk.next(Kind::Request) => {
                let Ok(Some(ask)) = got else { return };
                if ask["op"] == "drain" {
                    // Two machines can end at once, and this process stays
                    // until it has answered.
                    let (counted, host, done) = (Client::of(&host), host.clone(), done.clone());
                    tokio::spawn(async move {
                        let mut answer = run(&host, &ask).await;
                        answer["ask"] = ask["ask"].clone();
                        let _ = done.send((counted, answer));
                    });
                }
            }
            Some((_counted, answer)) = ready.recv() => talk.reply(&answer).await,
            Some((word, written)) = said.recv() => {
                let _ = talk.send(Kind::Request, &word).await;
                let _ = written.send(());
            }
        }
    }
}

/// The last word of the old process: what it cannot say the end of.
pub(super) async fn say_left(host: &Host) {
    let row = |(name, left): (String, Left)| {
        let mut row = left.value();
        row["name"] = name.into();
        row
    };
    let machines: Vec<Value> = host.machines.left().into_iter().map(row).collect();
    let word = wire::request("left", json!({"machines": machines}));
    let (written, wrote) = oneshot::channel();
    let sent = {
        let line = host.to_new.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        line.as_ref().is_some_and(|line| line.words.send((word, written)).is_ok())
    };
    if sent {
        let _ = tokio::time::timeout(LAST_WORD, wrote).await;
    }
}
