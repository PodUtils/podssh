//! One session channel of a client of the endpoint. What the client asks
//! before its command (`env`, `pty-req`) is answered on this machine and goes
//! out with the command, in one flight: one round trip for a command. The
//! client's stdin, and its end, follow the command on the same queue, so an
//! end never overtakes it. While the session waits for its place, or its
//! connection answers nothing, a line on stderr says so.
//!
//! The wait reads the client's channel beside it (`approve/held.rs`), and the
//! gateway's pump carries the bytes after it.

use std::collections::VecDeque;
use std::sync::Arc;
use std::time::Duration;

use russh::server::{Handle, Msg};
use russh::{client, Channel, ChannelMsg, ChannelReadHalf, ChannelWriteHalf};
use tokio::sync::mpsc;
use tokio::time::{Instant, MissedTickBehavior};

use super::endpoint::Settings;
use super::hang_up::{hang_up, Runs};
use super::upstream::{Lease, Place, Say, Upstream};
use crate::server::gateway::approve::{beside, Begin, Early, PtyAsk};
use crate::server::gateway::pump::{self, Answers, Heard};

/// How often the silence of a connection is read.
const LOOK_EVERY: Duration = Duration::from_secs(1);

/// How many connections in a row may end between the grant of a session and
/// its command: nothing was sent, so the next one takes it.
const TRIES: usize = 5;

/// A client's channel before its command runs.
struct Waiting {
    read: ChannelReadHalf,
    write: Arc<ChannelWriteHalf<Msg>>,
    handle: Handle,
    early: Early,
}

impl Waiting {
    /// The end of a line: a terminal in raw mode needs the return.
    fn end(&self) -> &'static str {
        end_of(self.early.pty.is_some())
    }

    /// Say `line` on the channel's stderr; None once the client closed it.
    async fn say(&mut self, line: &str) -> Option<()> {
        let text = format!("podssh: {line}{}", self.end());
        beside(self.write.extended_data_bytes(1, text), &mut self.read, &mut self.early).await?.ok()
    }

    /// Refuse the client's command with `why`, and close the channel.
    async fn refuse(mut self, why: &str) {
        if self.say(why).await.is_none() {
            return;
        }
        let _ = beside(pump::refused(&self.write, &self.handle), &mut self.read, &mut self.early).await;
        let _ = beside(self.write.close(), &mut self.read, &mut self.early).await;
    }

    /// A session of the upstream; None once the client closed its channel,
    /// or was told why there is none: at the end of `limit` the last reason
    /// that it heard.
    async fn lease(mut self, upstream: &dyn Upstream, limit: Option<Duration>) -> Option<(Waiting, Lease)> {
        let over = async {
            match limit {
                Some(limit) => tokio::time::sleep(limit).await,
                None => std::future::pending().await,
            }
        };
        tokio::pin!(over);
        let (tell, mut told) = mpsc::unbounded_channel::<String>();
        let say: Say = Arc::new(move |line: &str| {
            let _ = tell.send(line.to_string());
        });
        let asked = upstream.session(say);
        tokio::pin!(asked);
        loop {
            tokio::select! {
                biased;
                got = &mut asked => match got {
                    Ok(lease) => return Some((self, lease)),
                    Err(refused) => {
                        self.refuse(&refused.text).await;
                        return None;
                    }
                },
                Some(line) = told.recv() => self.say(&line).await?,
                () = &mut over => {
                    let limit = limit.unwrap_or_default().as_secs();
                    self.refuse(&format!("no session within {limit} s, the --wait of this connection")).await;
                    return None;
                }
                msg = self.read.wait() => if !self.early.take(msg) { return None },
            }
        }
    }
}

fn end_of(pty: bool) -> &'static str {
    if pty {
        "\r\n"
    } else {
        "\n"
    }
}

/// Everything that a client asked before its command, and the command.
struct Ask {
    env: Vec<(String, String)>,
    begin: Begin,
}

impl Ask {
    /// What a client that goes leaves behind. A subsystem ends with its
    /// input, once it took what was sent to it.
    fn runs(&self, pty: bool) -> Runs {
        match self.begin {
            Begin::Subsystem(_) => Runs::Nothing,
            _ if pty => Runs::Terminal,
            _ => Runs::Command,
        }
    }
}

/// The most of an environment that is kept for a command: more of it goes
/// nowhere, as with a variable that sshd does not accept.
const ENV_MOST: usize = 256;
const ENV_BYTES: usize = 64 * 1024;

/// The client's requests until its command; None once it closed the channel.
async fn gather(waiting: &mut Waiting) -> Option<Ask> {
    let (mut env, mut bytes) = (Vec::new(), 0);
    loop {
        let begin = match waiting.read.wait().await {
            Some(ChannelMsg::RequestPty {
                term, col_width, row_height, pix_width, pix_height, terminal_modes, ..
            }) => {
                let size = (col_width, row_height, pix_width, pix_height);
                waiting.early.pty = Some(PtyAsk { term, size, modes: terminal_modes });
                continue;
            }
            Some(ChannelMsg::SetEnv { variable_name, variable_value, .. }) => {
                bytes += variable_name.len() + variable_value.len();
                if env.len() < ENV_MOST && bytes <= ENV_BYTES {
                    env.push((variable_name, variable_value));
                }
                continue;
            }
            Some(ChannelMsg::Exec { command, .. }) => Begin::Exec(command),
            Some(ChannelMsg::RequestShell { .. }) => Begin::Shell,
            Some(ChannelMsg::RequestSubsystem { name, .. }) => Begin::Subsystem(name),
            other => match waiting.early.take(other) {
                true => continue,
                false => return None,
            },
        };
        return Some(Ask { env, begin });
    }
}

/// Send `pty`, the environment and the command on `up`, and wait for none of
/// the replies. An error means that the command did not go.
async fn prepare(up: &Channel<client::Msg>, pty: Option<&PtyAsk>, ask: &Ask) -> Result<(), russh::Error> {
    if let Some(pty) = pty {
        let (cols, rows, pix_width, pix_height) = pty.size;
        up.request_pty(true, &pty.term, cols, rows, pix_width, pix_height, &pty.modes).await?;
    }
    for (name, value) in &ask.env {
        up.set_env(false, name.as_str(), value.as_str()).await?;
    }
    Ok(())
}

/// The requests of one flight that the far side answers, in their order.
struct Flight {
    waits: VecDeque<Asked>,
    place: Arc<dyn Place>,
    name: String,
    end: &'static str,
}

#[derive(Debug, Clone, Copy)]
enum Asked {
    Pty,
    Start(&'static str),
}

impl Answers for Flight {
    fn upload_meter(&self) -> Option<super::upstream::Meter> {
        self.place.upload_meter()
    }

    fn answer(&mut self, yes: bool) -> Heard {
        let line = |text: String| Some(format!("podssh: {} {text}{}", self.name, self.end));
        let asked = self.waits.pop_front();
        if let Some(Asked::Start(_)) = asked {
            if yes {
                self.place.started()
            } else {
                self.place.over()
            }
        }
        match (asked, yes) {
            (Some(Asked::Pty), false) => Heard { line: line("gave no terminal".into()), started: None },
            (Some(Asked::Start(_)), true) => Heard { line: None, started: Some(true) },
            (Some(Asked::Start(word)), false) => {
                Heard { line: line(format!("refused the {word} request")), started: Some(false) }
            }
            // An answer to nothing that was asked is the far side's fault.
            (Some(Asked::Pty), true) | (None, _) => Heard::default(),
        }
    }
}

/// Carry one session channel of a client, from its open to its end, and
/// close it, however it ended: russh leaves the answer to a client's close to
/// this task.
pub(super) async fn run(upstream: Arc<dyn Upstream>, settings: Arc<Settings>, channel: Channel<Msg>, handle: Handle) {
    let (read, write) = channel.split();
    let write = Arc::new(write);
    serve(upstream, settings, Waiting { read, write: write.clone(), handle, early: Early::new(None) }).await;
    let _ = write.close().await;
}

async fn serve(upstream: Arc<dyn Upstream>, settings: Arc<Settings>, mut waiting: Waiting) {
    let Some(ask) = gather(&mut waiting).await else { return };
    for _ in 0..TRIES {
        let Some((ready, lease)) = waiting.lease(&*upstream, settings.session_limit).await else { return };
        waiting = ready;
        let (up, mut place) = match lease.take_checked().await {
            Ok(taken) => taken,
            Err(refused) => return waiting.refuse(&refused.text).await,
        };
        let pty = waiting.early.pty.clone();
        match beside(prepare(&up, pty.as_ref(), &ask), &mut waiting.read, &mut waiting.early).await {
            Some(Ok(())) => {
                let msg = match &ask.begin {
                    Begin::Shell => ChannelMsg::RequestShell { want_reply: true },
                    Begin::Exec(command) => ChannelMsg::Exec { want_reply: true, command: command.clone() },
                    Begin::Subsystem(name) => ChannelMsg::RequestSubsystem { want_reply: true, name: name.clone() },
                };
                match beside(super::upstream::submit(&up, &mut *place, msg), &mut waiting.read, &mut waiting.early)
                    .await
                {
                    Some(Ok(())) => return carry(waiting, &settings, &ask, pty, up, place).await,
                    refused => {
                        let _ = up.close().await;
                        if let Some(Err(why)) = refused {
                            waiting.refuse(&why.text).await
                        }
                        return;
                    }
                }
            }
            // The connection ended before the command went on it.
            Some(Err(_)) => place.over(),
            None => {
                let (mut reader, writer) = up.split();
                if hang_up(&writer, &mut reader, ask.runs(pty.is_some())).await {
                    place.over();
                }
                return;
            }
        }
    }
    let why = format!("the connection to {} ended before the command could go, {TRIES} times in a row", settings.name);
    waiting.refuse(&why).await;
}

async fn carry(
    waiting: Waiting,
    settings: &Settings,
    ask: &Ask,
    pty: Option<PtyAsk>,
    up: Channel<client::Msg>,
    place: Box<dyn Place>,
) {
    let end = waiting.end();
    let Waiting { read, write, handle, early } = waiting;
    let mut msgs = early.msgs;
    // The window changed size while the requests went.
    if let (Some(sent), Some(now)) = (&pty, &early.pty) {
        if sent.size != now.size {
            let (col_width, row_height, pix_width, pix_height) = now.size;
            msgs.insert(0, ChannelMsg::WindowChange { col_width, row_height, pix_width, pix_height });
        }
    }
    let name = settings.name.clone();
    let waits = pty.iter().map(|_| Asked::Pty).chain([Asked::Start(ask.begin.word())]).collect();
    let place: Arc<dyn Place> = place.into();
    let flight = Flight { waits, place: place.clone(), name: name.clone(), end };
    let begun = Instant::now();
    let lost = Box::new(move |closed: bool| lost(&name, closed, begun.elapsed(), end));
    let tasks =
        pump::session_warm((read, write.clone()), up, handle, msgs, Box::new(flight), lost, ask.runs(pty.is_some()));
    let ended = async {
        if let (_, Ok(true)) = tokio::join!(tasks.0, tasks.1) {
            place.over();
        }
    };
    tokio::pin!(ended);
    let mut look = tokio::time::interval_at(begun + LOOK_EVERY, LOOK_EVERY);
    look.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut told = 0;
    loop {
        tokio::select! {
            _ = &mut ended => return,
            _ = look.tick() => {}
        }
        let silent = place.silence().unwrap_or_default();
        let due = silent.as_nanos() / settings.say_every.as_nanos().max(1);
        if due > told {
            let kept = place.kept().map(|why| format!("; {why}")).unwrap_or_default();
            let text = format!(
                "podssh: no answer from {} for {} s, still waiting{kept}{end}",
                settings.name,
                silent.as_secs()
            );
            tokio::select! {
                _ = &mut ended => return,
                _ = write.extended_data_bytes(1, text) => {}
            }
        }
        told = due;
    }
}

/// What the client hears when its session ended with no exit status.
fn lost(name: &str, closed: bool, ran: Duration, end: &str) -> String {
    if closed {
        return format!("podssh: {name} closed the session and gave no exit status{end}");
    }
    format!(
        "podssh: the connection to {name} was lost {} s after the start of the command, which may still run there; \
         it is not started again{end}",
        ran.as_secs()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each reply is matched to its request, in the order they went.
    #[test]
    fn the_replies_of_one_flight_are_told_apart() {
        let flight = |waits: &[Asked]| Flight {
            waits: waits.iter().copied().collect(),
            place: Arc::new(()),
            name: "box1".into(),
            end: "\n",
        };
        let heard = |line: Option<&str>, started| Heard { line: line.map(str::to_string), started };
        let no_pty = Some("podssh: box1 gave no terminal\n");
        let no_exec = Some("podssh: box1 refused the exec request\n");
        let both = [Asked::Pty, Asked::Start("exec")];
        let start = [Asked::Start("exec")];
        let cases: [(&[Asked], &[bool], Vec<Heard>); 5] = [
            (&start, &[true], vec![heard(None, Some(true))]),
            (&start, &[false], vec![heard(no_exec, Some(false))]),
            (&both, &[true, true], vec![heard(None, None), heard(None, Some(true))]),
            (&both, &[false, true], vec![heard(no_pty, None), heard(None, Some(true))]),
            (&start, &[true, false], vec![heard(None, Some(true)), heard(None, None)]),
        ];
        for (asked, replies, want) in cases {
            let mut flight = flight(asked);
            let got: Vec<Heard> = replies.iter().map(|yes| flight.answer(*yes)).collect();
            assert_eq!(got, want, "{asked:?} {replies:?}");
        }
    }

    #[test]
    fn a_lost_session_is_told_as_lost_and_never_as_repeated() {
        let line = lost("box1", false, Duration::from_millis(3900), "\n");
        assert!(
            line.contains("lost 3 s after") && line.contains("may still run") && line.ends_with("again\n"),
            "{line}"
        );
        assert!(lost("box1", true, Duration::ZERO, "\r\n").ends_with("no exit status\r\n"));
    }
}
