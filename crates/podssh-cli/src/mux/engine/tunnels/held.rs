//! Who has a port on the machine, and an old session of ours that still has
//! one (GitHub #460). After a break the far sshd can keep the dead session,
//! and each port that it listened on, for minutes or for ever. This ends that
//! session, and nothing else.
//!
//! **The proof.** Each connection asks once, in a session of its own, which
//! process the parent of its shell is ([`Mark`]): the pid, when it started,
//! and the boot. No later process has all three. It is taken only for a
//! process of this user that is a session of sshd and not the server. A mark
//! counts once its connection has ended here: then that session serves
//! nobody. The script (`held.sh`) checks the mark again just before it ends
//! the process, and only where that process has the listening socket of a port
//! that its connection asked for, and is a session of sshd or our helper by
//! its name. The session that a helper runs in goes with the helper.
//!
//! A session of a server that root runs does not show its files to its user.
//! There the socket is one of this user that no process which shows its files
//! has: a session has it, and one of our own that ended here is all that can
//! be lost.
//!
//! So a program that is no session of ours, another user's session, another
//! mux of this user, and a pid that belongs to somebody else by now are never
//! ended: no mark names them. Between the last check and the signal are a few
//! milliseconds; a stranger can get the pid in them only after each other pid
//! was given out. A session with no mark (no `/proc`, a forced command, no
//! sshd) is left alone, and the port waits for its server.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use podssh_ssh::russh::client::Msg;
use podssh_ssh::russh::{Channel, ChannelMsg};
use tokio::sync::watch;

/// What runs on the machine.
const SCRIPT: &str = include_str!("held.sh");
/// The most that is read of its answer.
const ANSWER_MOST: usize = 64 * 1024;
/// How long it may take: a session that does not end by TERM gets 2 s.
pub(super) const LIMIT: Duration = Duration::from_secs(20);
/// The connections that are remembered.
const KEEP: usize = 64;

/// One process for ever: PID:START:BOOT.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Mark(String);

impl Mark {
    /// `text`, where it is one: it becomes a word of a command line.
    pub(super) fn read(text: &str) -> Option<Mark> {
        let mut parts = text.splitn(3, ':');
        let (pid, start, boot) = (parts.next()?, parts.next()?, parts.next()?);
        let number = |text: &str| !text.is_empty() && text.len() < 20 && text.bytes().all(|b| b.is_ascii_digit());
        let id = (8..=64).contains(&boot.len()) && boot.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-');
        (number(pid) && pid != "0" && pid != "1" && number(start) && id).then(|| Mark(text.to_string()))
    }
}

struct Entry {
    number: u64,
    ports: BTreeSet<u32>,
    marks: Vec<Mark>,
    /// The connection has ended here.
    ended: bool,
}

/// The connections of one machine, as their far processes.
pub(in crate::mux::engine) struct Marks {
    known: Mutex<Vec<Entry>>,
    /// A connection ended: who waits for a port may get it now.
    pub(super) changed: watch::Sender<u64>,
}

impl Default for Marks {
    fn default() -> Self {
        Marks { known: Mutex::default(), changed: watch::channel(0).0 }
    }
}

impl Marks {
    fn known(&self) -> MutexGuard<'_, Vec<Entry>> {
        self.known.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn with(&self, number: u64, change: impl FnOnce(&mut Entry)) {
        let mut known = self.known();
        if let Some(entry) = known.iter_mut().find(|e| e.number == number) {
            return change(entry);
        }
        if known.len() == KEEP {
            known.remove(0);
        }
        let mut entry = Entry { number, ports: BTreeSet::new(), marks: Vec::new(), ended: false };
        change(&mut entry);
        known.push(entry);
    }

    /// Connection `number` asks for `port` now: from here on it may have it.
    pub(super) fn asks(&self, number: u64, port: u32) {
        self.with(number, |e| {
            e.ports.insert(port);
        });
    }

    pub(super) fn is(&self, number: u64, mark: Mark) {
        self.with(number, |e| e.marks.push(mark));
    }

    /// Connection `number` has ended here.
    pub(super) fn ended(&self, number: u64) {
        self.with(number, |e| e.ended = true);
        self.changed.send_modify(|n| *n += 1);
    }

    /// The processes of connections that ended here and that may have one of
    /// `ports`, each with those that it may have.
    fn dead(&self, ports: &[u32]) -> Vec<(Mark, Vec<u32>)> {
        let known = self.known();
        let dead = known.iter().filter(|e| e.ended).flat_map(|e| {
            let has: Vec<u32> = ports.iter().copied().filter(|port| e.ports.contains(port)).collect();
            e.marks.iter().filter(|_| !has.is_empty()).map(|mark| (mark.clone(), has.clone())).collect::<Vec<_>>()
        });
        dead.collect()
    }

    /// Whether a dead session of ours may still have `port`.
    pub(super) fn left(&self, port: u32) -> bool {
        !self.dead(&[port]).is_empty()
    }

    /// Whether a connection that lives here beside `number` may have `port`.
    pub(super) fn lives(&self, number: u64, port: u32) -> bool {
        self.known().iter().any(|e| e.number != number && !e.ended && e.ports.contains(&port))
    }

    fn gone(&self, marks: &[Mark]) {
        let mut known = self.known();
        known.iter_mut().for_each(|e| e.marks.retain(|m| !marks.contains(m)));
        known.retain(|e| !e.ended || !e.marks.is_empty());
    }
}

/// What a port of the machine is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Port {
    Free,
    /// Somebody listens: a program, where its name can be read.
    Held {
        ours: bool,
        name: Option<String>,
    },
    /// This machine does not tell.
    Unknown,
}

/// The answer of `look`.
#[derive(Debug, Default, PartialEq, Eq)]
struct Answer {
    /// Ended by the script, or gone before.
    gone: Vec<Mark>,
    ports: BTreeMap<u32, Port>,
}

/// Read what `look` said; `dead` are the marks that it was given.
fn read(text: &str, dead: &[Mark]) -> Answer {
    let mut answer = Answer::default();
    for line in text.lines() {
        let words: Vec<&str> = line.splitn(7, ' ').collect();
        match words.as_slice() {
            ["ended" | "gone", mark] => answer.gone.extend(Mark::read(mark).filter(|m| dead.contains(m))),
            ["port", port, rest @ ..] => {
                let Ok(port) = port.parse() else { continue };
                let what = match rest {
                    ["free"] => Port::Free,
                    ["held", _, user, pid, name] => held(user, pid, name, dead),
                    _ => Port::Unknown,
                };
                answer.ports.insert(port, what);
            }
            _ => {}
        }
    }
    answer
}

fn held(user: &str, pid: &str, name: &str, dead: &[Mark]) -> Port {
    let ours = dead.iter().any(|mark| mark.0.split(':').next() == Some(pid));
    let user = podssh_ws::text::one_line(user);
    let name = match podssh_ws::text::one_line(name) {
        // An sshd session shows its files to root alone.
        _ if pid == "-" => format!("another session or program of user {user}"),
        name => format!("{name} (pid {pid}, user {user})"),
    };
    Port::Held { ours, name: Some(name) }
}

/// The command that runs the script with `words`. `exec`: the parent of the
/// script's shell is then the parent of the login shell. The text goes on
/// stdin, as not each login shell takes one of more lines as an argument.
fn command(words: &str) -> String {
    format!("exec sh -s {words}")
}

/// Run the script with `words` on `channel`, a session with nothing asked on
/// it; what it said.
async fn run(mut channel: Channel<Msg>, words: &str) -> Option<String> {
    channel.exec(false, command(words)).await.ok()?;
    channel.data_bytes(SCRIPT.as_bytes()).await.ok()?;
    channel.eof().await.ok()?;
    let mut said = Vec::new();
    while let Some(message) = channel.wait().await {
        match message {
            ChannelMsg::Data { data } if said.len() < ANSWER_MOST => said.extend_from_slice(&data),
            ChannelMsg::Close => break,
            _ => {}
        }
    }
    let _ = channel.close().await;
    Some(String::from_utf8_lossy(&said).into_owned())
}

/// The mark of the connection of `channel`; the reason where it has none.
pub(super) async fn mark(channel: Channel<Msg>) -> Result<Mark, String> {
    let said = run(channel, "mark").await.ok_or("the connection ended")?;
    let mut lines = said.lines();
    if let Some(mark) = lines.find_map(|line| Mark::read(line.strip_prefix("mark ")?)) {
        return Ok(mark);
    }
    match said.lines().find_map(|line| line.strip_prefix("none ")) {
        Some(parent) => Err(format!("its server is no sshd of this user ({})", podssh_ws::text::one_line(parent))),
        None => Err("it does not run a plain sh".into()),
    }
}

/// The words of `look` for the script.
fn asking(ports: &[u32], dead: &[(Mark, Vec<u32>)]) -> String {
    let list = |ports: &[u32]| ports.iter().map(u32::to_string).collect::<Vec<_>>().join(",");
    let mut words = format!("look {}", list(ports));
    dead.iter().for_each(|(mark, has)| words.push_str(&format!(" {}@{}", list(has), mark.0)));
    words
}

/// End our dead sessions that have one of `ports`, then who has each.
pub(super) async fn look(channel: Channel<Msg>, ports: &[u32], marks: &Marks) -> BTreeMap<u32, Port> {
    let dead = marks.dead(ports);
    let words = asking(ports, &dead);
    let dead: Vec<Mark> = dead.into_iter().map(|(mark, _)| mark).collect();
    let answer = run(channel, &words).await.map(|said| read(&said, &dead)).unwrap_or_default();
    marks.gone(&answer.gone);
    answer.ports
}

#[cfg(test)]
#[path = "held_tests.rs"]
mod tests;
