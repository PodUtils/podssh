//! The engine of a mux: `podssh mux start` itself, sent into the background
//! as `-f` sends `podssh ssh` (T-380, T-383), the same on each system. In
//! order: the local listener, whose bind is the probe and the lock of the
//! name; the listeners of `-L` and `-D`; the machine that is kept warm
//! ([`warm`]), on the roads and the SSH client of `podssh ssh`; the line of
//! ready, once it is connected; and from the start on each client: `check`,
//! `status`, `stop`, `forward`, and `exec`, each command on a
//! session of the machine's connection. A lost connection is made again
//! ([`link`], #458). It ends at `stop`, after `--control-persist` with no
//! client, at a signal, and as [`Judge`] says.
//!
//! Its parts: `link/` (the connection), `pool.rs` (its sessions, some open
//! before they are asked for), `gate.rs` (the lock file), `inner.rs` (more of
//! them, over connections inside the first), `exec.rs` (one command),
//! `tunnels.rs` (`-R`, `-L` and `-D`), `status.rs` (what `status` answers).
//! All that they know is in [`Warm`], and in no variable of the process.

mod exec;
pub(in crate::mux) mod gate;
pub(in crate::mux) mod host_watch;
mod inner;
mod inner_way;
pub(in crate::mux) mod link;
mod places;
mod pool;
mod replayed;
pub(in crate::mux) mod sent;
mod silent;
mod status;
pub(in crate::mux) mod told;
mod tunnels;
mod up;
pub(in crate::mux) mod warm;

use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use podssh_ssh::russh::keys::PrivateKey;
use podssh_ssh::{Log, EXIT_FAILURE};
use serde_json::json;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::{mpsc, watch};
use tokio::task::JoinSet;

use self::link::{Phase, Settings, State};
use self::warm::Warm;
use super::binding::{self, Binding};
use super::frame::{self, Frames, Kind, Op};
use super::home::deleted::Kept;
use super::local::Listener;
use crate::detach::starter;
use crate::exitmap::sysexits::{EX_CONFIG, EX_NOPERM, EX_TEMPFAIL};
use crate::ssh::resolve::Resolved;

/// How long the clients have to hear that the connection ended.
const LAST_WORDS: Duration = Duration::from_secs(2);

/// What the engine needs.
pub(super) struct Plan {
    pub beside: super::beside::Beside,
    pub resolved: Resolved,
    pub log: Arc<Log>,
    /// Where it listens: a socket or a pipe.
    pub place: String,
    pub host: String,
    /// `--mux-key`: the login that the handle, which is `host`, stands for.
    pub binding: Option<Binding>,
    /// `--control-persist TIME`: the end after that long with no client.
    pub idle: Option<Duration>,
    /// How many sessions wait open for the next commands.
    pub ahead: usize,
    /// `--no-reconnect`: it ends with its connection.
    pub once: bool,
    /// It is a mux of a home, which waits for a machine that is away.
    pub home: bool,
    /// The directory of that home.
    pub kept: Option<Kept>,
    /// The dial places that it shares with the other muxes of its home.
    pub slots: Arc<dyn link::Slots>,
    /// `--lock-file`: no new work while it is there.
    pub lock_file: Option<PathBuf>,
    /// The key of its SSH server, for stock `ssh`; none closes such a client.
    pub ssh_key: Option<PrivateKey>,
    /// `--wait`: it ends where it has no connection by then.
    pub wait: Option<Duration>,
    /// True once the `start` that waits for it is gone.
    pub starter: watch::Receiver<bool>,
}

/// Serve the mux of `plan`; the exit code.
pub(super) async fn serve(plan: Plan, err: &mut dyn Write) -> i32 {
    let Plan {
        beside,
        mut resolved,
        log,
        place,
        host,
        binding,
        idle,
        ahead,
        once,
        home,
        kept,
        slots,
        lock_file,
        ssh_key,
        wait,
        starter,
    } = plan;
    let mut listener = match Listener::first(&place, &host) {
        Ok(listener) => listener,
        Err((code, why)) => {
            let _ = writeln!(err, "podssh mux: {why}");
            return code;
        }
    };
    // Once bound, a later stop can reach this listener. An earlier stop
    // wins here, before any connection or tunnel starts.
    if beside.is_stopped() {
        let _ = writeln!(err, "podssh mux: the mux of {host} was stopped");
        return crate::exitmap::sysexits::EX_UNAVAILABLE;
    }
    let (gateway_ports, unlink) = (resolved.gateway_ports, resolved.stream_local_unlink);
    let listening = match resolved.local.is_empty() {
        true => Ok(Vec::new()),
        false => crate::ssh::local_bind::listeners(&resolved.local, gateway_ports, unlink, &log).await,
    };
    let bound = match listening {
        Ok(listening) => resolved.local.iter().cloned().zip(listening).collect(),
        Err((code, line)) => {
            log.error(&line);
            return code;
        }
    };
    // The tunnels ask for these, on each connection, and not the login.
    let remote = std::mem::take(&mut resolved.options.remote_forwards);
    log.verbose(&format!("mux: listening on {place}, for this user's programs only"));
    let mut settings = Settings::new(&host);
    settings.once = once;
    // As long as `podssh ssh` keeps a connection that does not answer, where
    // the user said how long, or where no other connection follows.
    if once || !resolved.alive_default {
        let every = resolved.options.keepalive_interval.unwrap_or_default();
        settings.silent_given = !resolved.alive_default;
        settings.silent_limit = every * u32::try_from(resolved.options.keepalive_max).unwrap_or(0);
    }
    let port = resolved.options.destination.port;
    if let (Some(limit), crate::ssh::resolve::Transport::Node { derp, .. }) = (wait, &mut resolved.transport) {
        derp.connect = Some(derp.connect.map_or(limit, |connect| connect.min(limit)));
    }
    let judge = Judge { once, home, ready: false, away: false };
    let ends = Ends { idle, kept };
    let warm = Warm::start(vec![resolved], settings, ahead, !home, slots, Arc::default(), log.clone());
    warm.keep_to(lock_file, None);
    if let Some(key) = ssh_key {
        warm.serve_ssh(key);
    }
    warm.tunnels().serve(bound, remote);
    let about = Arc::new(About { binding, port, ready: AtomicBool::new(false) });
    let first = First { wait, starter };
    let code = tokio::select! {
        code = turn(&warm, &about, &mut listener, judge, first, ends, &log) => code,
        never = host_watch::follow(|| warm.woke()) => match never {},
    };
    warm.end().await;
    code
}

/// What a client hears of the mux itself.
struct About {
    binding: Option<Binding>,
    /// The port of its start, for the line of the next one.
    port: u16,
    /// Its `start` has returned: until then it can end with that one.
    ready: AtomicBool,
}

/// What ends a mux before its first connection.
struct First {
    wait: Option<Duration>,
    starter: watch::Receiver<bool>,
}

/// What ends a mux later, beside its connection.
struct Ends {
    /// So long with no client.
    idle: Option<Duration>,
    /// The home was deleted: nobody reaches this mux any more.
    kept: Option<Kept>,
}

/// What a change of the connection means for the mux around it.
struct Judge {
    once: bool,
    home: bool,
    /// The first connection was made, and `start` has returned.
    ready: bool,
    /// The line of a machine that is away was said.
    away: bool,
}

/// What [`Judge`] says.
#[derive(Debug, PartialEq, Eq)]
enum Verdict {
    Nothing,
    Ready,
    /// A mux of a home goes on trying: a line for the one who waits.
    Away,
    /// The end: its code, and its line where the log has none yet.
    End(i32, Option<String>),
}

impl Judge {
    /// - Before the first connection, `start` ends with the reason once the
    ///   machine refused for good. A machine that is away ends it too, but
    ///   not in a home: that one waits for it.
    /// - After it, a loss ends only a mux of `--no-reconnect`. A refusal ends
    ///   a mux with no home, whose login may need a person: the next `start`
    ///   asks. In a home the machine stays, and says why it is refused.
    fn judge(&mut self, state: &State) -> Verdict {
        let reason = || state.waiting_reason.clone().unwrap_or_default();
        let refused = state.phase == Phase::Refused;
        if !self.ready {
            if state.connected() {
                self.ready = true;
                return Verdict::Ready;
            }
            let code = match state.reason_code {
                _ if !self.home => EXIT_FAILURE,
                Some("config_bad") => EX_CONFIG,
                _ => EX_NOPERM,
            };
            if refused || !self.home && state.failed_tries > 0 {
                return Verdict::End(code, None);
            }
            if state.failed_tries > 0 && !std::mem::replace(&mut self.away, true) {
                return Verdict::Away;
            }
            return Verdict::Nothing;
        }
        if self.once && !state.connected() {
            return Verdict::End(
                EXIT_FAILURE,
                Some(format!("the connection ended: {}; the mux ends with it", reason())),
            );
        }
        if refused && !self.home {
            let line = format!("the connection was lost, and a new one is refused: {}; the mux ends", reason());
            return Verdict::End(EXIT_FAILURE, Some(line));
        }
        Verdict::Nothing
    }
}

/// The loop of the engine: until `stop`, what [`Judge`] ends it for,
/// `idle_for` with no client, or a signal.
async fn turn(
    warm: &Arc<Warm>,
    about: &Arc<About>,
    listener: &mut Listener,
    mut judge: Judge,
    mut first: First,
    Ends { idle: idle_for, kept }: Ends,
    log: &Arc<Log>,
) -> i32 {
    let (stop, mut stopped) = mpsc::channel::<()>(1);
    let mut clients = JoinSet::new();
    let idle = tokio::time::sleep(idle_for.unwrap_or(Duration::MAX / 4));
    tokio::pin!(idle);
    let late = tokio::time::sleep(first.wait.unwrap_or(Duration::MAX / 4));
    tokio::pin!(late);
    let mut signals = crate::agent::serve::Stop::new();
    let mut say = |line: &str| log.info(&format!("mux: {line}"));
    let mut state = warm.watch();
    let deleted = async {
        match &kept {
            Some(kept) => kept.deleted().await,
            None => std::future::pending().await,
        }
    };
    tokio::pin!(deleted);
    loop {
        tokio::select! {
            () = &mut deleted => {
                log.info("mux: its home was deleted; it ends once its commands ended");
                warm.finish().await;
                return 0;
            }
            accepted = listener.accept(&mut say) => match accepted {
                Ok(stream) => {
                    clients.spawn(client(stream, warm.clone(), about.clone(), stop.clone()));
                }
                Err(e) => {
                    log.info(&format!("mux: the local listener: {}", podssh_ws::text::said(&e)));
                    tokio::time::sleep(Duration::from_millis(100)).await;
                }
            },
            Some(_) = clients.join_next() => {
                if let (true, Some(d)) = (clients.is_empty(), idle_for) {
                    idle.as_mut().reset(tokio::time::Instant::now() + d);
                }
            }
            Some(()) = stopped.recv() => return 0,
            Ok(()) = state.changed() => {
                let now = state.borrow_and_update().clone();
                match judge.judge(&now) {
                    Verdict::Nothing => {}
                    Verdict::Ready => {
                        crate::detach::ready("mux");
                        about.ready.store(true, Ordering::SeqCst);
                        if let Some(d) = idle_for {
                            idle.as_mut().reset(tokio::time::Instant::now() + d);
                        }
                    }
                    Verdict::Away => log.info("mux: the machine is away; this start tries again until it answers"),
                    Verdict::End(code, line) => {
                        if let Some(line) = line {
                            log.error(&format!("mux: {line}"));
                        }
                        warm.end().await;
                        let last = async { while clients.join_next().await.is_some() {} };
                        let _ = tokio::time::timeout(LAST_WORDS, last).await;
                        return code;
                    }
                }
            }
            () = &mut idle, if judge.ready && idle_for.is_some() && clients.is_empty() => {
                log.verbose("mux: no client for the time of --control-persist; the mux ends");
                return 0;
            }
            () = &mut late, if !judge.ready && first.wait.is_some() => {
                let seconds = first.wait.unwrap_or_default().as_secs_f64().round();
                let (host, why) = (warm.name(), warm.state().why(std::time::SystemTime::now()));
                log.error(&format!("mux: no connection to {host} within {seconds} s, and none is tried any more: {why}"));
                return EX_TEMPFAIL;
            }
            () = starter::gone(&mut first.starter), if !judge.ready => {
                log.info("mux: the start that waited for this connection is gone, and the mux with it");
                return EX_TEMPFAIL;
            }
            code = signals.next() => return code,
        }
    }
}

/// One client: its request, answered here where it is of the mux; the
/// machine takes each other.
async fn client<S>(mut stream: S, warm: Arc<Warm>, about: Arc<About>, stop: mpsc::Sender<()>)
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let mut frames = Frames::default();
    match tokio::time::timeout(super::ASK_WAIT, frames.first(&mut stream)).await {
        Ok(Ok(Some(b'S'))) => return warm.client(stream, frames, None).await,
        Ok(Ok(Some(_))) => {}
        _ => return,
    }
    let body = match tokio::time::timeout(super::ASK_WAIT, frames.next(&mut stream)).await {
        Ok(Ok(Some((Kind::Request, body)))) => body,
        _ => return,
    };
    let host = warm.name();
    let answer = match binding::opened(&body, host, about.binding.as_ref()) {
        Err((code, why)) => frame::refused(code, &why),
        Ok(Op::Check | Op::Status) => {
            let mut fields = warm.status().await;
            fields.insert("host".into(), json!(host));
            fields.insert("port".into(), json!(about.port));
            fields.insert("ready".into(), json!(about.ready.load(Ordering::SeqCst)));
            if let Some(binding) = &about.binding {
                fields.insert("binding".into(), json!(binding));
            }
            frame::ok(fields)
        }
        Ok(Op::Stop) => {
            // Before the answer: whoever has it relies on this.
            warm.shut().await;
            let fields = super::home::answer::fields(warm.remaining());
            let _ = frame::write(&mut stream, Kind::Reply, &frame::ok(fields)).await;
            let _ = stop.send(()).await;
            return;
        }
        Ok(op @ (Op::Exec(_) | Op::Forward { .. } | Op::Tunnel { .. } | Op::Tunnels | Op::Up { .. })) => {
            return warm.client(stream, frames, Some(frame::request(&op))).await;
        }
    };
    let _ = frame::write(&mut stream, Kind::Reply, &answer).await;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// When a mux is ready, waits on, or ends, by the state of its
    /// connection.
    #[test]
    fn a_mux_ends_with_its_connection_only_where_it_was_asked_to() {
        let up = State { phase: Phase::Up, generation: 1, ..State::default() };
        let down = State { phase: Phase::Down, failed_tries: 1, drops: 1, ..State::default() };
        let refused =
            |code| State { phase: Phase::Refused, failed_tries: 1, reason_code: Some(code), ..State::default() };
        let silent = State { phase: Phase::Silent, ..up.clone() };
        let ends = |code| Some(code);
        // Whether it was ready before, --no-reconnect, a home, the state, and
        // the code of the end.
        #[rustfmt::skip]
        let rows = [
            (false, false, false, &down, ends(EXIT_FAILURE)),
            (false, false, true, &down, None),
            (false, false, false, &refused("login_refused"), ends(EXIT_FAILURE)),
            (false, false, true, &refused("login_refused"), ends(EX_NOPERM)),
            (false, false, true, &refused("host_key_changed"), ends(EX_NOPERM)),
            (false, false, true, &refused("config_bad"), ends(EX_CONFIG)),
            (true, false, false, &down, None),
            (true, false, true, &down, None),
            (true, false, false, &silent, None),
            (true, true, false, &silent, None),
            (true, true, false, &down, ends(EXIT_FAILURE)),
            (true, true, true, &down, ends(EXIT_FAILURE)),
            (true, false, false, &refused("login_refused"), ends(EXIT_FAILURE)),
            (true, false, true, &refused("login_refused"), None),
        ];
        for (ready, once, home, state, want) in rows {
            let mut judge = Judge { once, home, ready, away: false };
            let got = match judge.judge(state) {
                Verdict::End(code, _) => Some(code),
                _ => None,
            };
            assert_eq!(got, want, "ready {ready}, once {once}, home {home}: {state:?}");
        }
        let mut judge = Judge { once: false, home: true, ready: false, away: false };
        let said: Vec<Verdict> = [&down, &down, &up, &up].map(|state| judge.judge(state)).into();
        assert_eq!(said, [Verdict::Away, Verdict::Nothing, Verdict::Ready, Verdict::Nothing]);
    }
}
