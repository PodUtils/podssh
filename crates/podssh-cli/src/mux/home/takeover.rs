//! A new process takes the place of an old one, with all its machines at
//! once. In order: the new one connects each machine; it asks the old one to
//! retire; the old one frees its tunnels' ports and lets go of the lock of
//! the name, and still serves each client; the new one takes the lock,
//! publishes its own stream over the old address and says `taken`; the old
//! one takes no more clients, ends its running commands and streams, and
//! ends.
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
use super::host::{Ctl, Host};
use super::listen::Door;
use super::log::Log;
use super::machines::{Machines, Reach};
use super::place::{self, Home, Who};
use super::registry::Registry;
use super::wire::{self, Talk};
use crate::mux::frame::Kind;

/// How long the tunnels have to free their ports.
const PORTS: Duration = Duration::from_secs(5);
/// How long the new process looks for the one that has the name, while the
/// one before that leaves.
const LEAVES: Duration = Duration::from_secs(5);
/// How long the old process waits for `taken` with a new one that lives.
const TAKEN: Duration = Duration::from_secs(15);
const STEP: Duration = Duration::from_millis(50);

/// The version of the messages; a test build may say another.
fn version() -> u64 {
    #[cfg(debug_assertions)]
    if let Some(other) = std::env::var(super::names_tests::TAKEOVER).ok().and_then(|v| v.parse().ok()) {
        return other;
    }
    wire::TAKEOVER
}

/// In a test build, die here once when the file that
/// a variable names holds this step.
pub fn crash_at(step: &str) {
    #[cfg(debug_assertions)]
    if let Some(file) = std::env::var_os(super::names_tests::CRASH).map(std::path::PathBuf::from) {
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

/// The new process.
pub struct New<'a> {
    pub home: &'a Home,
    pub who: Who<'a>,
    pub log: &'a Log,
    pub registry: &'a Registry,
    pub machines: &'a Machines,
}

impl New<'_> {
    fn try_lock(&self) -> Option<FileLock> {
        FileLock::try_lock(&self.home.lock(self.who), Mode::Exclusive).ok().flatten()
    }

    /// The name's lock, with the address published and the record written;
    /// the stream to the old process where it still lives, and whether that one
    /// reads requests there; and when.
    pub async fn take_name(&self, door: &mut Door, address: &Path) -> Done<(FileLock, Option<(Talk, Value)>, u64)> {
        let (lock, mut before) = match self.ready().await? {
            Some(lock) => (lock, None),
            None => self.ask_old(address).await?,
        };
        crash_at("new:locked");
        door.publish(address).map_err(|e| Fail::no_stream(&e))?;
        crash_at("new:published");
        let taken = place::now_ms();
        // With no record nobody could see that this process has the name: the
        // old one goes on.
        self.home
            .write_record(self.who, taken)
            .map_err(|e| Fail::config(format!("the record of the new process: {}", place::said(&e))))?;
        crash_at("new:recorded");
        if let Some((old, _)) = &mut before {
            let _ = old.send(Kind::Request, &wire::request("taken", Value::Null)).await;
        }
        crash_at("new:taken");
        self.log.say("has the name");
        Ok((lock, before, taken))
    }

    /// Wait until each machine that the old process serves is connected here
    /// too. One that is away from the old one has nothing to lose, and holds
    /// nobody up. An old process that died gives its lock at once.
    async fn ready(&self) -> Done<Option<FileLock>> {
        let longest = self.registry.machines.iter().map(|m| m.settings.dial_limit_s).max().unwrap_or(0);
        // The dials, four at a time at the least.
        let turns = 1 + self.registry.machines.len() as u64 / super::slots::MOST as u64;
        let limit = if longest == 0 { 240 } else { longest };
        let until = Instant::now() + Duration::from_secs(limit.saturating_mul(turns).clamp(60, 1800));
        let mut old = self.old_serves().await;
        let mut asked = Instant::now();
        loop {
            if let Some(lock) = self.try_lock() {
                self.log.say("the old process is gone; the new one takes the name");
                return Ok(Some(lock));
            }
            let mine = self.machines.reach();
            let missing = |state: Reach| -> Vec<&str> {
                old.iter().filter(|name| mine.get(*name) == Some(&state)).map(String::as_str).collect()
            };
            let (refused, away) = (missing(Reach::Refused), missing(Reach::Away));
            if refused.is_empty() && away.is_empty() {
                crash_at("new:connected");
                return Ok(None);
            }
            // The state of the old one may have changed since it was asked.
            if asked.elapsed() > Duration::from_secs(1) {
                asked = Instant::now();
                old = self.old_serves().await;
                continue;
            }
            if !refused.is_empty() || Instant::now() > until {
                let which = if refused.is_empty() { away } else { refused }.join(", ");
                return Err(Fail::busy(format!(
                    "the new process got no connection to {which}, and the old one has one: the old one goes on"
                )));
            }
            tokio::time::sleep(STEP).await;
        }
    }

    /// The machines that the old process has a connection to that answers.
    async fn old_serves(&self) -> Vec<String> {
        let ask = wire::request("status", Value::Null);
        let Ok(answer) = wire::ask(self.home, self.who, &ask, Duration::from_secs(3)).await else { return Vec::new() };
        let rows = answer["rows"].as_array().cloned().unwrap_or_default();
        let up = rows.iter().filter(|row| row["state"] == "up");
        up.filter_map(|row| row["name"].as_str().map(String::from)).collect()
    }

    /// Ask the old process for the name.
    async fn ask_old(&self, address: &Path) -> Done<(FileLock, Option<(Talk, Value)>)> {
        let mut request = wire::request("retire", json!({"version": super::version()}));
        request["takeover"] = json!(version());
        let until = Instant::now() + LEAVES;
        let (talk, answer) = loop {
            let asked = async {
                let mut talk = Talk::connect(address).await?;
                talk.send(Kind::Request, &request).await?;
                crash_at("new:asked");
                let gone = || std::io::Error::from(std::io::ErrorKind::UnexpectedEof);
                let answer = talk.next(Kind::Reply).await?.ok_or_else(gone)?;
                Ok::<_, std::io::Error>((talk, answer))
            };
            match timeout(PORTS + PORTS, asked).await {
                Err(_) => {
                    let line = "the old process does not answer; podssh mux stop, then start, replaces it";
                    return Err(Fail::busy(line));
                }
                // It died, or it is gone already: its lock is free. Or it was
                // the one before the old one, which closed its last stream.
                Ok(Err(e)) => {
                    if let Some(lock) = self.wait_lock(Duration::from_millis(500)).await {
                        self.log.say("the old process ended in the change; the new one takes the name");
                        return Ok((lock, None));
                    }
                    if Instant::now() > until {
                        return Err(Fail::busy(format!("the old process: {}", place::said(&e))));
                    }
                }
                Ok(Ok((_, answer))) if wire::is_left(&answer) && Instant::now() < until => {
                    tokio::time::sleep(STEP).await;
                }
                Ok(Ok(got)) => break got,
            }
        };
        crash_at("new:released");
        if wire::unknown(&answer) {
            return Ok((self.stop_old().await?, None));
        }
        if !wire::yes(&answer) {
            return Err(Fail::busy(format!("the old process does not retire: {}", answer["error"])));
        }
        let ends = self.registry.machines.iter().any(|machine| machine.settings.valid_until.is_some());
        if answer["checks_registry"] != true || ends && answer["checks_expiry"] != true {
            return Err(Fail::busy(
                "the old process cannot check the current lock for existing clients; stop its machines before updating",
            ));
        }
        match self.wait_lock(Duration::from_secs(5)).await {
            Some(lock) => Ok((lock, Some((talk, answer)))),
            None => Err(Fail::busy("the old process took its name back")),
        }
    }

    async fn wait_lock(&self, bound: Duration) -> Option<FileLock> {
        place::take(&self.home.lock(self.who), bound).await.ok().flatten()
    }

    /// The old process speaks another version of these messages: it is
    /// stopped, which each version knows, and what ran there ends.
    async fn stop_old(&self) -> Done<FileLock> {
        let line = "the running process has another version of the take-over: it was stopped, and what ran on it ended";
        self.log.say(line);
        let _ = place::replace(&self.home.why(self.who), line.as_bytes());
        let _ = wire::ask(self.home, self.who, &wire::request("stop", Value::Null), Duration::from_secs(5)).await;
        self.wait_lock(Duration::from_secs(15))
            .await
            .ok_or_else(|| Fail::busy("the running process has another version and did not stop"))
    }
}

/// In the old process: the request of a new one for the name.
pub(super) async fn retire(host: Arc<Host>, mut talk: Talk, first: &Value) {
    if wire::number(first, "takeover") != version() {
        let text = format!("this process has the version {} of the take-over", version());
        talk.reply(&wire::no("unknown_version", &text)).await;
        return;
    }
    if !host.has_name() {
        talk.reply(&wire::left()).await;
        return;
    }
    if host.retiring.swap(true, Ordering::SeqCst) {
        talk.reply(&wire::no("busy_elsewhere", "it retires already")).await;
        return;
    }
    let new = first["version"].as_str().unwrap_or("?").to_string();
    host.log.say(&format!("retires for a process of podssh {new}"));
    crash_at("old:asked");
    let _ = timeout(PORTS, host.machines.hold_tunnels()).await;
    crash_at("old:held");
    let Ok(Some(old)) = FileLock::try_lock(&host.home.leaving(host.who()), Mode::Shared) else {
        host.machines.serve_tunnels();
        host.retiring.store(false, Ordering::SeqCst);
        talk.reply(&wire::no("busy_elsewhere", "cannot keep the retiring process lock")).await;
        return;
    };
    *host.old.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(old);
    host.machines.retiring.send_replace(true);
    host.set_lock(None);
    crash_at("old:released");
    let answer = json!({"ok": true, "pid": std::process::id(), "drains": true, "checks_registry": true,
        "checks_expiry": true, "processes": host.processes()});
    talk.reply(&answer).await;
    crash_at("old:answered");
    let said = timeout(TAKEN, talk.next(Kind::Request)).await;
    let taken = matches!(&said, Ok(Ok(Some(v))) if v["op"] == "taken");
    if !taken {
        // A new process that is only slow finds this stream ended.
        drop(talk);
        if take_back(&host).await {
            return;
        }
    } else {
        super::drain::answer_new(&host, talk);
    }
    crash_at("old:taken");
    let _ = host.ctl.send(Ctl::Leave).await;
}

/// The new process is gone: take the name back and go on. False when
/// another process has the name and answers.
async fn take_back(host: &Host) -> bool {
    let who = host.who();
    loop {
        if let Ok(Some(lock)) = place::take(&host.home.lock(who), Duration::from_millis(100)).await {
            host.set_lock(Some(lock));
            host.old.lock().unwrap_or_else(std::sync::PoisonError::into_inner).take();
            host.machines.retiring.send_replace(false);
            let (reply, done) = tokio::sync::oneshot::channel();
            let _ = host.ctl.send(Ctl::Publish(reply)).await;
            let _ = done.await;
            let _ = host.home.write_record(who, host.taken);
            host.machines.serve_tunnels();
            host.retiring.store(false, Ordering::SeqCst);
            host.log.say("the new process did not take the name; this one goes on");
            return true;
        }
        let asked = wire::ask(&host.home, who, &wire::request("status", Value::Null), Duration::from_secs(1)).await;
        if asked.is_ok_and(|a| wire::number(&a, "pid") != u64::from(std::process::id())) {
            return false;
        }
    }
}
