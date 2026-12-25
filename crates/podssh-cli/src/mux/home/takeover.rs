//! A new process takes the place of an old one, for one machine. In order:
//! the new one connects; it asks the old one to retire; the old one frees
//! its tunnels' ports and lets go of the lock of the name, and still serves
//! each client; the new one takes the lock, publishes its own stream over
//! the old address and says `taken`; the old one takes no more clients,
//! ends its running commands and streams, and ends.
//!
//! The lock decides, at each step: a new process that dies before it has
//! the lock leaves it to the old one, which takes it back; an old one that
//! dies frees it, and the new one takes it at once.

use std::path::Path;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;

use pod_core::lock::{FileLock, Mode};
use serde_json::{json, Value};
use tokio::time::{timeout, Instant};

use super::answer::{Done, Fail};
use super::engine::Engine;
use super::life::{Ctl, Life};
use super::listen::Door;
use super::log::Log;
use super::place::{self, Home, Who};
use super::wire::{self, Talk};
use crate::mux::frame::Kind;

/// How long the tunnels have to free their ports.
const PORTS: Duration = Duration::from_secs(5);
/// How long the old process waits for `taken` with a new one that lives.
const TAKEN: Duration = Duration::from_secs(15);
const STEP: Duration = Duration::from_millis(50);

/// The version of the messages; a test build may say another.
fn version() -> u64 {
    #[cfg(debug_assertions)]
    if let Some(other) = std::env::var("PODSSH_MUX_TEST_TAKEOVER").ok().and_then(|v| v.parse().ok()) {
        return other;
    }
    wire::TAKEOVER
}

/// In a test build, die here once when the file that
/// `PODSSH_MUX_TEST_CRASH` names holds this step.
pub fn crash_at(step: &str) {
    #[cfg(debug_assertions)]
    if let Some(file) = std::env::var_os("PODSSH_MUX_TEST_CRASH").map(std::path::PathBuf::from) {
        if std::fs::read_to_string(&file).is_ok_and(|text| text.trim() == step) {
            let mut done = file.clone().into_os_string();
            done.push(".done");
            if std::fs::rename(&file, done).is_ok() {
                #[cfg(unix)]
                // SAFETY: a signal to this process.
                unsafe {
                    libc::kill(libc::getpid(), libc::SIGKILL)
                };
                std::process::abort();
            }
        }
    }
    let _ = step;
}

/// The new process of the machine `name`.
pub struct New<'a> {
    pub home: &'a Home,
    pub name: &'a str,
    pub log: &'a Log,
    pub dial_limit_s: u64,
}

impl New<'_> {
    fn try_lock(&self) -> Option<FileLock> {
        FileLock::try_lock(&self.home.lock(Who::Machine(self.name)), Mode::Exclusive).ok().flatten()
    }

    /// The name's lock, with the address published and the record written;
    /// and the stream to the old process where it still lives.
    pub async fn take_name(
        &self,
        engine: &dyn Engine,
        door: &mut Door,
        address: &Path,
    ) -> Done<(FileLock, Option<Talk>, u64)> {
        let who = Who::Machine(self.name);
        let (lock, before) = match self.ready(engine).await? {
            Some(lock) => (lock, None),
            None => self.ask_old(address).await?,
        };
        crash_at("new:locked");
        door.publish(address).map_err(|e| Fail::config(format!("no local stream: {}", place::said(&e))))?;
        crash_at("new:published");
        let taken = place::now_ms();
        let _ = self.home.write_record(who, taken);
        crash_at("new:recorded");
        let mut before = before;
        if let Some(old) = &mut before {
            let _ = old.send(Kind::Request, &wire::request("taken", Value::Null)).await;
        }
        crash_at("new:taken");
        self.log.say("has the name");
        Ok((lock, before, taken))
    }

    /// Wait for the new connection. An old process that died gives its lock
    /// at once; one that has no connection itself has nothing to lose.
    async fn ready(&self, engine: &dyn Engine) -> Done<Option<FileLock>> {
        // The dial, and the wait for a dial place behind the other machines.
        let limit = if self.dial_limit_s == 0 { 240 } else { self.dial_limit_s };
        let until = Instant::now() + Duration::from_secs(limit.saturating_mul(3).max(60));
        let connected = engine.connected();
        tokio::pin!(connected);
        let mut look = Instant::now();
        loop {
            match timeout(STEP, &mut connected).await {
                Ok(Ok(())) => break,
                Ok(Err(why)) if self.old_is_connected().await => {
                    return Err(Fail::busy(format!(
                        "the new process was refused ({why}), and the old one is connected: the old one goes on"
                    )));
                }
                Ok(Err(_)) => break,
                Err(_) => {}
            }
            if let Some(lock) = self.try_lock() {
                self.log.say("the old process is gone; the new one takes the name");
                return Ok(Some(lock));
            }
            if look.elapsed() > Duration::from_secs(1) {
                look = Instant::now();
                if !self.old_is_connected().await {
                    break;
                }
            }
            if Instant::now() > until {
                return Err(Fail::busy(
                    "the new process got no connection in time, and the old one is connected: the old one goes on",
                ));
            }
        }
        crash_at("new:connected");
        Ok(None)
    }

    async fn old_is_connected(&self) -> bool {
        let who = Who::Machine(self.name);
        let asked = wire::ask(self.home, who, &wire::request("status", Value::Null), Duration::from_secs(2)).await;
        // No answer is no proof that it holds nothing.
        asked.map_or(true, |a| a["status"]["connected"].as_bool().unwrap_or(true))
    }

    /// Ask the old process for the name.
    async fn ask_old(&self, address: &Path) -> Done<(FileLock, Option<Talk>)> {
        let mut request = wire::request("retire", json!({"version": super::version()}));
        request["takeover"] = json!(version());
        let asked = async {
            let mut talk = Talk::connect(address).await?;
            talk.send(Kind::Request, &request).await?;
            crash_at("new:asked");
            let gone = || std::io::Error::from(std::io::ErrorKind::UnexpectedEof);
            let answer = talk.next(Kind::Reply).await?.ok_or_else(gone)?;
            Ok::<_, std::io::Error>((talk, answer))
        };
        let (talk, answer) = match timeout(PORTS + PORTS, asked).await {
            Err(_) => {
                return Err(Fail::busy("the old process does not answer; podssh mux stop, then start, replaces it"));
            }
            // It died, or it is gone already: its lock is free.
            Ok(Err(e)) => {
                let Some(lock) = self.wait_lock(Duration::from_secs(3)).await else {
                    return Err(Fail::busy(format!("the old process: {}", place::said(&e))));
                };
                self.log.say("the old process ended in the change; the new one takes the name");
                return Ok((lock, None));
            }
            Ok(Ok(got)) => got,
        };
        crash_at("new:released");
        if wire::unknown(&answer) {
            return Ok((self.stop_old().await?, None));
        }
        if !wire::yes(&answer) {
            return Err(Fail::busy(format!("the old process does not retire: {}", answer["error"])));
        }
        match self.wait_lock(Duration::from_secs(5)).await {
            Some(lock) => Ok((lock, Some(talk))),
            None => Err(Fail::busy("the old process took its name back")),
        }
    }

    async fn wait_lock(&self, bound: Duration) -> Option<FileLock> {
        place::take(&self.home.lock(Who::Machine(self.name)), bound).await.ok().flatten()
    }

    /// The old process speaks another version of these messages: it is
    /// stopped, which each version knows, and what ran there ends.
    async fn stop_old(&self) -> Done<FileLock> {
        let line = "the running process has another version of the take-over: it was stopped, and what ran on it ended";
        self.log.say(line);
        let _ = place::replace(&self.home.why(self.name), line.as_bytes());
        let who = Who::Machine(self.name);
        let _ = wire::ask(self.home, who, &wire::request("stop", Value::Null), Duration::from_secs(5)).await;
        self.wait_lock(Duration::from_secs(15))
            .await
            .ok_or_else(|| Fail::busy("the running process has another version and did not stop"))
    }
}

/// In the new process: the old one is there until its stream ends.
pub(super) fn watch_before(life: Arc<Life>, mut before: Talk) {
    life.before_ends.store(true, Ordering::SeqCst);
    tokio::spawn(async move {
        while let Ok(Some(_)) = before.next(Kind::Request).await {}
        life.before_ends.store(false, Ordering::SeqCst);
    });
}

/// In the old process: the request of a new one for the name.
pub(super) async fn retire(life: Arc<Life>, mut talk: Talk, first: &Value) {
    if wire::number(first, "takeover") != version() {
        let text = format!("this process has the version {} of the take-over", version());
        talk.reply(&wire::no("unknown_version", &text)).await;
        return;
    }
    if !life.has_name() || life.retiring.swap(true, Ordering::SeqCst) {
        talk.reply(&wire::no("busy_elsewhere", "it retires already")).await;
        return;
    }
    let new = first["version"].as_str().unwrap_or("?").to_string();
    life.log.say(&format!("retires for a process of podssh {new}"));
    crash_at("old:asked");
    let _ = timeout(PORTS, life.engine.hold_tunnels()).await;
    crash_at("old:held");
    life.set_lock(None);
    crash_at("old:released");
    talk.reply(&json!({"ok": true, "pid": std::process::id()})).await;
    crash_at("old:answered");
    let said = timeout(TAKEN, talk.next(Kind::Request)).await;
    let taken = matches!(&said, Ok(Ok(Some(v))) if v["op"] == "taken");
    if !taken {
        // A new process that is only slow finds this stream ended.
        drop(talk);
        if take_back(&life).await {
            return;
        }
    } else {
        *life.to_new.lock().unwrap_or_else(|e| e.into_inner()) = Some(talk);
    }
    crash_at("old:taken");
    let _ = life.ctl.send(Ctl::Leave).await;
}

/// The new process is gone: take the name back and go on. False when
/// another process has the name and answers.
async fn take_back(life: &Life) -> bool {
    let who = Who::Machine(&life.name);
    loop {
        if let Ok(Some(lock)) = place::take(&life.home.lock(who), Duration::from_millis(100)).await {
            life.set_lock(Some(lock));
            let (reply, done) = tokio::sync::oneshot::channel();
            let _ = life.ctl.send(Ctl::Publish(reply)).await;
            let _ = done.await;
            let _ = life.home.write_record(who, life.taken);
            life.engine.serve_tunnels();
            life.retiring.store(false, Ordering::SeqCst);
            life.log.say("the new process did not take the name; this one goes on");
            return true;
        }
        let asked = wire::ask(&life.home, who, &wire::request("status", Value::Null), Duration::from_secs(1)).await;
        if asked.is_ok_and(|a| wire::number(&a, "pid") != u64::from(std::process::id())) {
            return false;
        }
    }
}
