//! A session channel: a shell, a command or a subsystem, with or without a
//! pty, until the server closes it. Returns the exit code podssh should exit
//! with.

use std::sync::Arc;
use std::time::Duration;

use russh::client::{Handle, Msg};
use russh::{Channel, ChannelMsg};

use crate::escape::Escapes;
use crate::handler::Client;
use crate::io;
use crate::keep::Ask;
use crate::log::Log;
use crate::options::{Agent, Elevate, Options, Request, RequestTty};
use crate::terminal;

/// The exit code when the session ends without an exit status (OpenSSH: 255).
const NO_STATUS: i32 = 255;
/// The exit code when the session's output could not be written here:
/// sysexits' `EX_IOERR`, pod-core's `Class::IoErr`, as for each command of
/// podssh (T-1047, T-1120); the test below holds it to the class.
pub const UNWRITTEN: i32 = 74;
/// How long to wait for the server to answer a pty or session request.
const REPLY_WAIT: Duration = Duration::from_secs(30);

/// Run `opts.request` on a new session channel.
pub async fn run(handle: &Handle<Client>, opts: &Options, host: &str, log: &Arc<Log>) -> Result<i32, String> {
    let mut input = opts.feed.clone().map_or_else(|| io::Input::new(opts.stdin_null), io::Input::fed);
    let end = attach(handle, opts, host, log, &mut input).await?;
    // russh tells the handler why the connection failed, before the channel
    // ends: a lost session says it.
    code(end, host).map_err(|lost| match crate::handler::take_last_error() {
        Some(cause) => format!("{lost}: {cause}"),
        None => lost,
    })
}

/// The exit code of a session that ended so, or the words of a lost link.
/// An output that could not be written here ends a run that would have
/// been a success, or that has no status as its output stopped, with 74
/// (T-1047); a status of the command's own failure stays.
pub fn code(end: io::End, host: &str) -> Result<i32, String> {
    crate::outcome::ended(&end);
    let unwritten = crate::outcome::unwritten_why().is_some();
    match end {
        io::End::Status(0) | io::End::NoStatus if unwritten => Ok(UNWRITTEN),
        io::End::Status(code) => Ok(code),
        io::End::NoStatus | io::End::Escaped(_) | io::End::Terminated => Ok(NO_STATUS),
        io::End::Lost => Err(format!("the connection to {host} was lost before the session ended")),
        io::End::Cut(status) => Err(cut(host, status)),
        // The far end keeps the shell, as the user asked (T-158).
        io::End::Detached(_) => Ok(0),
        // Ctrl-C ended podssh before the command ended (T-293).
        io::End::Interrupted => Ok(terminal::interrupt::INTERRUPTED),
    }
}

/// The words of a session whose link went after the remote command's exit
/// status and before the end of its output (T-461): the status is said, and
/// is not the run's, as the output may be cut.
pub fn cut(host: &str, status: i32) -> String {
    format!("the connection to {host} was lost before the output ended (the remote command had exited with {status})")
}

/// `opts.request` on a new session channel with `input`, until the session
/// ends: how it ended. `--persist` reads a lost link in it, and keeps the
/// input for the next session.
pub async fn attach(
    handle: &Handle<Client>,
    opts: &Options,
    host: &str,
    log: &Arc<Log>,
    input: &mut io::Input,
) -> Result<io::End, String> {
    // `--attach` needs a far end that keeps shells (T-158).
    opts.keep.check(host)?;
    // The offset of a kept shell's output that this client has (T-895): the
    // list's, read before the session's channel opens, where none is kept.
    let counting = crate::keep_count::Counting::of(handle, opts);
    let count = match (&counting, &opts.keep.ask) {
        (Some(counting), Some(Ask::Attach { reset, .. })) => counting.to_give(handle, *reset, log).await,
        _ => None,
    };
    let mut channel = open_session(handle, opts.connect_timeout).await?;
    for (name, value) in environment(opts) {
        // No reply asked for: servers refuse unlisted variables silently.
        let _ = channel.set_env(false, name, value).await;
    }

    let stdin_tty = terminal::stdin_is_terminal();
    if opts.request_tty == RequestTty::Yes && !stdin_tty {
        log.info("Pseudo-terminal will not be allocated because stdin is not a terminal.");
    }
    let want_pty = wants_pty(opts, stdin_tty);
    let mut early = Vec::new();
    let mut pty = false;
    // The modes of the pty also give the keys that end su's read (T-501).
    let modes = if want_pty { terminal::pty_modes() } else { Vec::new() };
    // The pty's answer read after the session's request is sent (T-664).
    let together = want_pty && requests_together(opts);
    if want_pty {
        let size = terminal::size().unwrap_or_else(terminal::fallback_size);
        channel
            .request_pty(true, &terminal::term_name(), size.cols, size.rows, size.px_width, size.px_height, &modes)
            .await
            .map_err(|e| format!("could not request a pseudo-terminal: {}", podssh_ws::text::said(&e)))?;
        if !together {
            pty = granted(&mut channel, &mut early, log).await?;
        }
    }
    // `--expect` (T-191): its rules read what a pty shows, before the request
    // goes out, so that a session with none runs nothing.
    if opts.expect.is_some() && !pty {
        return Err("--expect needs a session with a pseudo-terminal, and this one has none; -tt asks for one \
                    when this side has no terminal"
            .into());
    }

    // Before the shell or the command, as OpenSSH asks (T-036, T-037).
    if opts.forward_agent != Agent::Off {
        crate::agent_forward::request(&mut channel, &mut early, log).await?;
    }
    if let Some(x11) = &opts.forward_x11 {
        crate::x11::request(&mut channel, &mut early, x11, log).await?;
    }

    // From here a drop is no failure to try again: the server may run it.
    crate::retry::reached(crate::retry::Phase::Requested);
    // `--attach NAME` (T-158): the shell request joins the kept shell.
    if let Some(Ask::Attach { name, take, reset }) = &opts.keep.ask {
        let joining = crate::keep::Joining { take: *take, reset: *reset, count };
        let counted = crate::keep::ask_attach(&mut channel, &mut early, name, joining).await?;
        if let (false, Some(counting)) = (counted, &counting) {
            counting.counter.unknown();
        }
    }
    // `--frames` (T-303): asked before local echo, so that a serve that
    // takes only one of the two (one older than their overlay) takes the
    // frames. A session that cannot show frames says why, and carries each
    // byte.
    if let Some(why) = crate::frames::not_asked(opts, want_pty, stdin_tty) {
        log.info(why);
    }
    let scroll = opts.frames_scroll;
    let frames_asked =
        if crate::frames::wanted(opts, want_pty, stdin_tty) { crate::frames::ask(&channel, scroll).await } else { 0 };
    // `--predict` (T-160): asked last before the session's request, so that
    // its answer comes after the pty's, which may wait as long.
    let wanted = crate::predict::wanted(opts, want_pty, stdin_tty);
    let predict_at = if wanted { crate::predict::ask(&channel).await } else { None };
    let mut elevated = None;
    let what = match &opts.request {
        Request::Shell => {
            channel.request_shell(true).await.map_err(|e| podssh_ws::text::said(&e))?;
            "a shell".to_string()
        }
        Request::Exec(command) => {
            let line = match opts.elevate {
                Some(how) => {
                    let markers = crate::elevate::Markers::new();
                    let line = crate::elevate::command(how, command, &markers);
                    let may_ask = !opts.batch_mode && crate::prompt::can_ask();
                    let end = crate::elevate::end_keys(how, pty, &modes);
                    let words = question(how, opts, host);
                    elevated = Some(crate::elevate::Elevated::new(how, markers, words, may_ask, end));
                    line
                }
                None => command.clone(),
            };
            channel.exec(true, line.as_bytes()).await.map_err(|e| podssh_ws::text::said(&e))?;
            "the command".to_string()
        }
        Request::Subsystem(name) => {
            channel.request_subsystem(true, name.as_str()).await.map_err(|e| podssh_ws::text::said(&e))?;
            format!("the subsystem '{name}'")
        }
        Request::StdioForward(_) | Request::Nothing => unreachable!("not a session request"),
    };
    // The replies come in the order of the requests: the pty's first.
    if together {
        pty = granted(&mut channel, &mut early, log).await?;
    }
    let frames = crate::frames::answered(&mut channel, &mut early, (frames_asked, scroll), log).await?;
    let rtt = crate::predict::answered(&mut channel, &mut early, predict_at, log).await?;
    if !wait_reply(&mut channel, &mut early).await? {
        return Err(format!("the server refused to start {what}"));
    }

    // Raw mode only when the server runs the line discipline (a pty) and the
    // local side is a terminal; otherwise the local terminal keeps its own.
    let raw = if pty && stdin_tty {
        match terminal::RawMode::enter() {
            Ok(r) => Some(r),
            Err(e) => {
                log.info(&format!("could not put the terminal in raw mode: {}", podssh_ws::text::said(&e)));
                None
            }
        }
    } else {
        None
    };
    // A frame is drawn with VT sequences, which an old Windows console
    // shows as text, and the far end sends nothing else now (T-303).
    if frames.is_some() && !terminal::vt_output() {
        return Err("--frames: this console takes no VT sequences, which a frame is drawn with; run again \
                    without --frames"
            .into());
    }
    // `~d` keeps a shell on a far end that keeps shells (T-158).
    let detach = opts.keep.detach_name(pty && stdin_tty && opts.request == Request::Shell);
    // `~C` where the caller can add forwards (T-291).
    let escapes = match (pty && stdin_tty, opts.escape_char) {
        (true, Some(c)) => {
            Some(Escapes::new(c).with_detach(detach.is_some()).with_command_line(opts.command_line.is_some()))
        }
        _ => None,
    };
    // `--record` (T-033): the output from here on, with the size of now.
    let record = opts.record.as_ref().and_then(|target| target.take()).and_then(|file| {
        let size = terminal::size().unwrap_or_else(terminal::fallback_size);
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        crate::record::Recorder::start(file, size, &terminal::term_name(), now)
            .map_err(|e| log.info(&format!("--record: the file could not be written: {}", podssh_ws::text::said(&e))))
            .ok()
    });
    // ZMODEM (T-148) only with a raw terminal and a terminal on stdout: with
    // no terminal, nothing is ever received; nor with frames, which carry
    // the screen and none of a transfer's bytes (T-303).
    let zmodem =
        crate::zmodem::Zmodem::for_session(raw.is_some() && terminal::stdout_is_terminal() && frames.is_none());
    let detaching = crate::keep::Detaching::new(detach);
    // The first rule's time starts with the session.
    let expect = opts.expect.as_ref().map(crate::expect::Expect::new);
    // A road that tells no silence (`--direct`): SSH's own question (T-332).
    let asked = (!opts.silence.told_by_road()).then(|| {
        let asked = Arc::new(crate::notice::Asked::default());
        let read = asked.clone();
        opts.silence.attach_own(move || read.silent(tokio::time::Instant::now(), crate::notice::asked::WAIT));
        asked
    });
    // A notice while the far end is silent, where anything tells it (T-302).
    let notice = crate::notice::Notice::for_session(opts, host, raw.is_some(), pty);
    // Local echo, on a raw terminal that the far end's pty serves (T-160)
    // and that reads the VT moves of its drawing (T-896).
    let drawn = |_: &Duration| pty && raw.is_some() && crate::predict::drawable(log);
    let predict = rtt.filter(drawn).map(crate::predict::Predict::for_terminal);
    // What the last frame leaves on the terminal, for the session's end.
    let leave = frames.as_ref().map(crate::frames::Frames::leave);
    // `podssh open` of the host (T-1169): where ZMODEM is watched, and only when asked for.
    let open = opts
        .open
        .as_ref()
        .filter(|_| raw.is_some() && terminal::stdout_is_terminal() && frames.is_none())
        .map(|opener| crate::open_serve::Watch::new(opener, opts.command_line.clone()));
    let through = io::Through {
        elevated,
        zmodem,
        record,
        detaching,
        sink: opts.output.clone(),
        command_line: opts.command_line.clone(),
        expect,
        notice,
        asked,
        // Where the road tells no silence, nothing resumes its link (T-598).
        window_stall: !opts.silence.told_by_road(),
        count: counting.as_ref().map(|counting| counting.counter.clone()),
        predict,
        frames,
        open,
    };
    // With no remote pty, Ctrl-C sends `signal INT` to a command or a shell
    // (T-293); a subsystem gets none, as sshd refuses it for one.
    let runs = matches!(opts.request, Request::Shell | Request::Exec(_));
    let interrupt = terminal::interrupt::Interrupt::for_session(!pty && runs && opts.interrupt_signal);
    let end = io::pump(handle, channel, early, escapes, pty, input, through, interrupt, log).await;
    // The modes of the keys that the last frame set go back, however the
    // session ended (T-303).
    if let Some(leave) = &leave {
        leave.restore();
    }
    drop(raw);
    if let Some(counting) = &counting {
        counting.ended(&end);
    }
    if let io::End::Detached(name) = &end {
        log.info(&crate::keep::kept_line(name, host));
    }
    if pty && stdin_tty {
        log.info(&format!("Connection to {host} closed."));
    }
    Ok(end)
}

/// A session channel, within `limit` (ConnectTimeout), as the exec's and
/// SFTP's opens have theirs: a refusal in the server's reason, and a
/// connection that ended first in its cause, never read as a refusal
/// (T-464, GitHub #104).
/// Whether the session gets a pty, by what the user asked and whether stdin is
/// a terminal.
pub fn wants_pty(opts: &Options, stdin_tty: bool) -> bool {
    match opts.request_tty {
        RequestTty::No => false,
        RequestTty::Force => true,
        RequestTty::Yes => stdin_tty,
        RequestTty::Auto => stdin_tty && opts.request == Request::Shell,
    }
}

/// What the connection of `opts` carries, for the size of its messages.
pub fn load(opts: &Options) -> crate::pace::Load {
    match wants_pty(opts, terminal::stdin_is_terminal()) {
        true => crate::pace::Load::Keys,
        false => crate::pace::Load::Bulk,
    }
}

async fn open_session(handle: &Handle<Client>, limit: Duration) -> Result<Channel<Msg>, String> {
    match tokio::time::timeout(limit, handle.channel_open_session()).await {
        Err(_) => Err(format!("the server did not answer the open of a session within {} s", limit.as_secs())),
        Ok(Err(e)) => Err(crate::unopened::read(&e, handle).await.words("a session", true)),
        Ok(Ok(channel)) => Ok(channel),
    }
}

/// Whether the session's request goes before the pty's answer (T-664), as
/// OpenSSH sends its requests: a round trip fewer before a shell. Not when
/// anything reads that answer first: `--expect` runs nothing without a pty,
/// `--sudo` and `--su` take their keys from it, and `-A`, `-X` and `--attach`
/// wait for answers of their own between the two.
fn requests_together(opts: &Options) -> bool {
    opts.expect.is_none()
        && opts.elevate.is_none()
        && opts.forward_agent == Agent::Off
        && opts.forward_x11.is_none()
        && opts.keep.ask.is_none()
}

/// The answer to the pty's request: whether the server granted one, said
/// when it did not.
async fn granted(channel: &mut Channel<Msg>, early: &mut Vec<ChannelMsg>, log: &Log) -> Result<bool, String> {
    let pty = wait_reply(channel, early).await?;
    if !pty {
        log.info("the server did not grant a pseudo-terminal; continuing without one");
    }
    Ok(pty)
}

/// The question for the password of `--sudo` or `--su` (T-032).
fn question(how: Elevate, opts: &Options, host: &str) -> String {
    match how {
        Elevate::Sudo => {
            let user = opts.destination.user.as_deref().unwrap_or(&opts.user);
            format!("[sudo] password for {user}@{host}: ")
        }
        Elevate::Su => format!("[su] password of root@{host}: "),
    }
}

/// Wait for the reply to a request sent with `want_reply`. Messages that
/// arrive first are kept for the pump. Silence for [`REPLY_WAIT`] counts as a
/// refusal (RFC 4254 gives the reply no reason, and a server may never send
/// one). The `sftp` subsystem of [`crate::sftp`] waits the same way.
pub(crate) async fn wait_reply(channel: &mut Channel<Msg>, early: &mut Vec<ChannelMsg>) -> Result<bool, String> {
    let deadline = tokio::time::Instant::now() + REPLY_WAIT;
    loop {
        match tokio::time::timeout_at(deadline, channel.wait()).await {
            Err(_) => return Ok(false),
            Ok(None) => return Err("the server closed the session".into()),
            Ok(Some(ChannelMsg::Success)) => return Ok(true),
            Ok(Some(ChannelMsg::Failure)) => return Ok(false),
            Ok(Some(ChannelMsg::WindowAdjusted { .. })) => {}
            Ok(Some(other)) => early.push(other),
        }
    }
}

/// `SetEnv` pairs, then local variables matching a `SendEnv` pattern.
/// The variables of `SetEnv` and `SendEnv`, as a session sends them; a
/// client of a control master sends them too (T-039).
pub fn environment(opts: &Options) -> Vec<(String, String)> {
    let mut out = opts.set_env.clone();
    if opts.send_env.is_empty() {
        return out;
    }
    for (name, value) in std::env::vars() {
        let wanted = opts.send_env.iter().any(|p| {
            let (negated, pattern) = match p.strip_prefix('-') {
                Some(rest) => (true, rest),
                None => (false, p.as_str()),
            };
            !negated && crate::known_hosts::wildcard(pattern.as_bytes(), name.as_bytes())
        });
        if wanted && !out.iter().any(|(n, _)| *n == name) {
            out.push((name, value));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each end of a session gives its code, and none with no status gives 0
    /// (T-026).
    #[test]
    fn exit_code_of_end_is_never_a_success_with_no_status() {
        assert_eq!(code(io::End::Status(0), "h"), Ok(0));
        assert_eq!(code(io::End::Status(7), "h"), Ok(7));
        assert_eq!(code(io::End::Status(141), "h"), Ok(141));
        assert_eq!(code(io::End::NoStatus, "h"), Ok(NO_STATUS));
        assert_eq!(code(io::End::Terminated, "h"), Ok(NO_STATUS));
        assert_eq!(code(io::End::Escaped(crate::escape::Command::Disconnect), "h"), Ok(NO_STATUS));
        assert!(code(io::End::Lost, "h").unwrap_err().contains("was lost before the session ended"));
        assert_eq!(NO_STATUS, 255);
    }

    /// Ctrl-C that ended podssh before the command ended gives 130, as a
    /// shell reports a process that SIGINT ended (T-293).
    #[test]
    fn exit_code_of_end_after_ctrl_c_is_130() {
        assert_eq!(code(io::End::Interrupted, "h"), Ok(130));
    }

    /// A status above 255 is no success: OpenSSH's 256 would read as 0.
    #[test]
    fn exit_code_of_end_with_a_status_above_255() {
        assert_eq!(io::status_code(0), 0);
        assert_eq!(io::status_code(255), 255);
        assert_eq!(io::status_code(256), 255);
        assert_eq!(io::status_code(u32::MAX), 255);
        assert_eq!(code(io::End::Status(io::status_code(256)), "h"), Ok(255));
    }

    /// A closed stdout ends with the status that came before or after it,
    /// within the wait, and with 255 when none came.
    #[test]
    fn exit_code_of_end_after_a_closed_stdout() {
        assert_eq!(code(io::end_with(Some(0)), "h"), Ok(0));
        assert_eq!(code(io::end_with(Some(7)), "h"), Ok(7));
        assert_eq!(code(io::end_with(None), "h"), Ok(NO_STATUS));
    }

    /// An output that could not be written here ends a run of 0, or of no
    /// status, with 74; a failure of the command's own, a loss and a run
    /// whose output was written keep theirs (T-1047). In a record of its
    /// own, so that no other test reads the failed write.
    #[test]
    fn exit_code_of_end_after_an_output_that_could_not_be_written() {
        let runtime = tokio::runtime::Builder::new_current_thread().build().unwrap();
        for (unwritten, end, want) in [
            (true, io::End::Status(0), Ok::<i32, String>(UNWRITTEN)),
            (true, io::End::NoStatus, Ok(UNWRITTEN)),
            (true, io::End::Status(7), Ok(7)),
            (true, io::End::Interrupted, Ok(130)),
            (false, io::End::Status(0), Ok(0)),
            (false, io::End::NoStatus, Ok(NO_STATUS)),
        ] {
            let (got, _) = runtime.block_on(crate::outcome::scoped(async move {
                if unwritten {
                    crate::outcome::unwritten("No space left on device".into());
                }
                code(end, "h")
            }));
            assert_eq!(got, want, "{unwritten}");
        }
        assert!(runtime
            .block_on(crate::outcome::scoped(async {
                crate::outcome::unwritten("No space left on device".into());
                code(io::End::Lost, "h")
            }))
            .0
            .is_err());
        assert_eq!(UNWRITTEN, i32::from(pod_core::failure::Class::IoErr.exit_code()));
    }

    /// A link that ends after the status and the output's end gives the
    /// status; after the status alone it is a cut, never the status
    /// (GitHub #84: 0 with 67010560 bytes of 70000000); with none, a loss.
    #[test]
    fn exit_code_of_end_when_the_link_ends_after_the_status() {
        assert_eq!(code(io::link_ended(Some(0), true), "h"), Ok(0));
        assert_eq!(code(io::link_ended(Some(3), true), "h"), Ok(3));
        let cut = code(io::link_ended(Some(0), false), "h").unwrap_err();
        assert_eq!(cut, "the connection to h was lost before the output ended (the remote command had exited with 0)");
        assert!(code(io::link_ended(Some(7), false), "h").unwrap_err().contains("had exited with 7"));
        assert!(code(io::link_ended(None, true), "h").unwrap_err().contains("was lost before the session ended"));
        assert!(code(io::link_ended(None, false), "h").unwrap_err().contains("was lost before the session ended"));
    }
}
