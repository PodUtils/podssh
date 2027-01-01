//! The terminal of `exec -t` and of the login shell of an `exec` with no
//! command (T-1352): the pty that the request asks for, as OpenSSH's client
//! decides it, and what this side does while the session runs. [`Keys`] is on
//! the thread of the stream: the escapes in what is typed, each change of the
//! window's size, and the signals that end a session on a raw terminal.
//! [`Screen`] is on the thread that writes: raw mode from the reply on until
//! the session is over, the text of a Windows console, and the recording.
//!
//! Raw mode ends with the value that holds it, on each way out. A kill that
//! nobody can catch (`kill -9`) leaves the terminal raw, as with OpenSSH.

use std::io::{Read, Write};
use std::path::Path;
use std::sync::mpsc as sync;
use std::time::Duration;

use podssh_ssh::escape::{Command, Escapes};
use podssh_ssh::notice::title;
use podssh_ssh::record::{Recorder, Target};
use podssh_ssh::terminal::text::Consoles;
use podssh_ssh::terminal::watch::Resize;
use podssh_ssh::terminal::{self, RawMode, Size};
use tokio::sync::mpsc;

use crate::mux::frame;
use crate::ssh::args::SshArgs;
use crate::ssh::recording;

pub(super) use signals::Signals;

/// The size of each read of stdin.
pub(super) const CHUNK: usize = 32 * 1024;
/// What the thread that writes gets to end by itself after a signal, before
/// this process ends under a terminal that takes no output.
const LAST_WORDS: Duration = Duration::from_secs(2);

/// Whether a session gets a pty, by OpenSSH's rules: `-tt` always, `-t` and a
/// shell where stdin is a terminal, `-T` never. The second: `-t` was given and
/// there is none, which is said.
pub(in crate::mux) fn wanted(ssh: &SshArgs, shell: bool) -> (bool, bool) {
    decide(ssh, shell, terminal::stdin_is_terminal())
}

fn decide(ssh: &SshArgs, shell: bool, stdin_is_terminal: bool) -> (bool, bool) {
    let has = stdin_is_terminal && !ssh.stdin_null;
    match ssh.tty {
        _ if ssh.no_tty => (false, false),
        0 => (shell && has, false),
        1 => (has, !has),
        _ => (true, false),
    }
}

/// The line of a `-t` that gets no pty, in OpenSSH's words.
pub(in crate::mux) const NO_TERMINAL: &str = "Pseudo-terminal will not be allocated because stdin is not a terminal.";

/// Both halves for one run, and the pty of its request.
pub(super) fn plan(ssh: &SshArgs, shell: bool, err: &mut dyn Write) -> Result<(Keys, Screen), String> {
    let (pty, say) = wanted(ssh, shell);
    if say {
        let _ = writeln!(err, "{NO_TERMINAL}");
    }
    let local = pty && terminal::stdin_is_terminal() && !ssh.stdin_null;
    let escape = match &ssh.escape_char {
        Some(text) => podssh_ssh::escape::parse_escape_char(text).flatten(),
        None => Some(b'~'),
    };
    let record = ssh.record.as_deref().map(Recording::new).transpose()?;
    // The change of a size that comes after this is a frame of its own.
    let resize = pty.then(|| Resize::new(true));
    let pty = pty.then(|| {
        let modes = terminal::pty_modes().into_iter().map(|(op, value)| (op as u8, value)).collect();
        frame::Pty { term: terminal::term_name(), size: numbers(size()), modes }
    });
    let (go, gate) = sync::channel();
    let keys = Keys {
        pty,
        gate: local.then_some(gate),
        escapes: escape.filter(|_| local).map(|c| Escapes::new(c).carried()),
        resize,
        signals: None,
        local,
        session: shell || wanted(ssh, shell).0,
    };
    let screen = Screen {
        local,
        go: Some(go),
        raw: None,
        began: false,
        consoles: Consoles::of_this_process(),
        record,
        titled: false,
    };
    Ok((keys, screen))
}

fn size() -> Size {
    terminal::size().unwrap_or_else(terminal::fallback_size)
}

fn numbers(size: Size) -> [u32; 4] {
    [size.cols, size.rows, size.px_width, size.px_height]
}

/// Why a session ends from this side.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Stop {
    /// `~.`
    Escape,
    /// SIGTERM, SIGHUP, SIGINT or SIGQUIT from another process.
    Signal,
}

/// What a piece of the keys comes to.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Typed {
    pub data: Vec<u8>,
    /// What `~?` shows.
    pub help: Option<String>,
    pub stop: bool,
}

/// The input's side of a session.
pub(super) struct Keys {
    pub pty: Option<frame::Pty>,
    /// The read of the keys waits for raw mode: a read that a Windows console
    /// began before it gives a whole line, with its echo.
    pub gate: Option<sync::Receiver<()>>,
    escapes: Option<Escapes>,
    resize: Option<Resize>,
    signals: Option<Signals>,
    /// The terminal goes raw once the session runs.
    pub local: bool,
    /// Its end is the user's: no wait for the start bounds it.
    pub session: bool,
}

impl Keys {
    /// Those of a command with no terminal.
    #[cfg(test)]
    pub(super) fn none() -> Keys {
        Keys { pty: None, gate: None, escapes: None, resize: None, signals: None, local: false, session: false }
    }

    /// The session runs. `signals` were caught before the terminal went raw.
    pub(super) fn began(&mut self, signals: Signals) {
        self.signals = Some(signals);
    }

    /// The server gave no pty: the terminal keeps its own mode.
    pub(super) fn no_pty(&mut self) {
        self.escapes = None;
        self.resize = None;
    }

    pub(super) fn typed(&mut self, data: Vec<u8>) -> Typed {
        let Some(escapes) = self.escapes.as_mut() else { return Typed { data, ..Typed::default() } };
        let (data, commands) = escapes.feed(&data);
        let help = commands.contains(&Command::Help).then(|| escapes.help());
        Typed { data, help, stop: commands.contains(&Command::Disconnect) }
    }

    /// The next size of the window, as its frame has it.
    async fn resized(resize: &mut Option<Resize>) -> Size {
        match resize.as_mut() {
            Some(resize) => match resize.next().await {
                Some(size) => size,
                None => std::future::pending().await,
            },
            None => std::future::pending().await,
        }
    }

    /// The next change: another size of the window, or a signal.
    pub(super) async fn changed(&mut self) -> Result<Size, Stop> {
        tokio::select! {
            size = Self::resized(&mut self.resize) => Ok(size),
            () = signals::next(&mut self.signals) => Err(Stop::Signal),
        }
    }

    /// Until a signal ends the session.
    pub(super) async fn signalled(&mut self) -> Stop {
        signals::next(&mut self.signals).await;
        Stop::Signal
    }
}

/// The payload of a frame that tells `size`.
pub(super) fn winch(size: Size) -> Vec<u8> {
    frame::winch(numbers(size))
}

/// A signal came: the thread that writes ends this run, unless the terminal
/// takes no output. Then the terminal is put back and the process ends.
pub(super) fn end_soon() {
    let _ = std::thread::Builder::new().name("mux-end".into()).spawn(|| {
        std::thread::sleep(LAST_WORDS);
        terminal::restore_now();
        std::process::exit(podssh_ssh::EXIT_FAILURE);
    });
}

/// `--record FILE`, made before anything is asked and never over a file; one
/// in which no session began goes again.
struct Recording {
    target: Target,
    recorder: Option<Recorder>,
    _discard: recording::Discard,
}

impl Recording {
    fn new(file: &str) -> Result<Recording, String> {
        let path = Path::new(file);
        let target = recording::create(path)?;
        Ok(Recording { target, recorder: None, _discard: recording::Discard::new(path.into()) })
    }
}

/// The output's side of a session.
pub(super) struct Screen {
    local: bool,
    go: Option<sync::Sender<()>>,
    raw: Option<RawMode>,
    began: bool,
    consoles: Consoles,
    record: Option<Recording>,
    /// The window's title holds a line of the mux.
    titled: bool,
}

impl Screen {
    /// The session runs: the terminal is raw, and then the keys are read.
    pub(super) fn began(&mut self, err: &mut dyn Write) {
        if self.local {
            self.began = true;
            match RawMode::enter() {
                Ok(raw) => self.raw = Some(raw),
                Err(e) => {
                    let why = podssh_ws::text::said(&e);
                    self.line(err, &format!("could not put the terminal in raw mode: {why}"));
                }
            }
        }
        if let Some(go) = self.go.take() {
            let _ = go.send(());
        }
        let Some(record) = &mut self.record else { return };
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        if let Some(file) = record.target.take() {
            let started = Recorder::start(file, size(), &terminal::term_name(), now);
            self.kept(started.map(Some), err);
        }
    }

    /// A recording that cannot be written ends, and the session goes on.
    fn kept(&mut self, wrote: std::io::Result<Option<Recorder>>, err: &mut dyn Write) {
        let Some(record) = &mut self.record else { return };
        match wrote {
            Ok(Some(recorder)) => record.recorder = Some(recorder),
            Ok(None) => {}
            Err(e) => {
                record.recorder = None;
                self.line(err, &format!("--record stopped: {}", podssh_ws::text::said(&e)));
            }
        }
    }

    pub(super) fn resized(&mut self, size: Size, err: &mut dyn Write) {
        let wrote = self.recorder().map_or(Ok(()), |recorder| recorder.resize(size));
        self.kept(wrote.map(|()| None), err);
    }

    fn recorder(&mut self) -> Option<&mut Recorder> {
        self.record.as_mut()?.recorder.as_mut()
    }

    /// `data` as this process's stdout or stderr takes it.
    pub(super) fn output(&mut self, stderr: bool, data: Vec<u8>, err: &mut dyn Write) -> Vec<u8> {
        let wrote = self.recorder().map_or(Ok(()), |recorder| recorder.output(&data));
        self.kept(wrote.map(|()| None), err);
        let data = self.consoles.text(stderr, data);
        // The user's title is back before a program can set one.
        if !stderr && std::mem::take(&mut self.titled) {
            [title::POP, &data].concat()
        } else {
            data
        }
    }

    /// A line of the mux on its wait. On a raw terminal it would go into the
    /// screen of a program there: it goes into the window's title, where the
    /// terminal keeps a stack of titles, as in `podssh ssh`, and else nowhere.
    pub(super) fn said(&mut self, out: &mut dyn Write, err: &mut dyn Write, text: &str) {
        if self.raw.is_none() {
            return self.line(err, text);
        }
        if terminal::stdout_is_terminal() && title::known_stack(|name| std::env::var(name).ok()).is_some() {
            let first = if std::mem::replace(&mut self.titled, true) { &b""[..] } else { title::PUSH };
            let _ =
                out.write_all(&[first, &title::set(&format!("podssh: {text}"))].concat()).and_then(|()| out.flush());
        }
    }

    /// What a console still waits for of a character that never ended.
    pub(super) fn rest(&mut self, stderr: bool) -> Vec<u8> {
        self.consoles.finish(stderr)
    }

    /// The server gave no pty.
    pub(super) fn no_pty(&mut self) {
        self.raw = None;
        self.local = false;
    }

    /// A line of podssh's own; a raw terminal needs the return.
    pub(super) fn line(&self, err: &mut dyn Write, text: &str) {
        let end = if terminal::raw_active() { "\r\n" } else { "\n" };
        let _ = write!(err, "podssh mux: {text}{end}");
        let _ = err.flush();
    }

    /// The words of `~?`, after the keys that asked for them.
    pub(super) fn help(&self, err: &mut dyn Write, text: &str) {
        let _ = write!(err, "~?\r\n{}", text.replace('\n', "\r\n"));
        let _ = err.flush();
    }

    /// The end: the terminal as it was. True where a session had it.
    pub(super) fn close(mut self, out: &mut dyn Write) -> bool {
        if self.titled {
            let _ = out.write_all(title::POP).and_then(|()| out.flush());
        }
        self.raw = None;
        self.began
    }
}

/// The next piece of the input; never where there is none.
pub(super) async fn next(input: &mut Option<mpsc::Receiver<Vec<u8>>>) -> Option<Vec<u8>> {
    match input.as_mut() {
        Some(pieces) => pieces.recv().await,
        None => std::future::pending().await,
    }
}

/// stdin, read on a thread of its own, as a console, a pipe of Windows or a
/// file cannot be waited on; `None` when no thread starts. With a `gate` the
/// first read waits for its word.
pub(super) fn stdin_reader(gate: Option<sync::Receiver<()>>) -> Option<mpsc::Receiver<Vec<u8>>> {
    let (tx, rx) = mpsc::channel::<Vec<u8>>(4);
    let reader = move || {
        if gate.is_some_and(|gate| gate.recv().is_err()) {
            return;
        }
        let mut stdin = terminal::Stdin::new();
        let mut buf = vec![0u8; CHUNK];
        loop {
            match stdin.read(&mut buf) {
                Ok(0) => return,
                Ok(n) => {
                    if tx.blocking_send(buf[..n].to_vec()).is_err() {
                        return;
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(_) => return,
            }
        }
    };
    std::thread::Builder::new().name("mux-stdin".into()).spawn(reader).ok().map(|_| rx)
}

#[cfg(unix)]
mod signals {
    use std::task::Poll;

    use tokio::signal::unix::{signal, Signal, SignalKind};

    /// The signals that end a session, each but one that this process was
    /// started to ignore (`nohup`).
    pub(in crate::mux::client_exec) struct Signals(Vec<Signal>);

    impl Signals {
        pub(in crate::mux::client_exec) fn new() -> Signals {
            let kinds = [SignalKind::terminate(), SignalKind::hangup(), SignalKind::interrupt(), SignalKind::quit()];
            Signals(kinds.into_iter().filter(|kind| !ignored(*kind)).filter_map(|kind| signal(kind).ok()).collect())
        }
    }

    pub(super) async fn next(signals: &mut Option<Signals>) {
        let Some(Signals(all)) = signals.as_mut() else { return std::future::pending().await };
        std::future::poll_fn(|cx| {
            // Each is asked, so that each one wakes this.
            let came = all.iter_mut().filter_map(|one| one.poll_recv(cx).is_ready().then_some(())).count();
            if came > 0 {
                Poll::Ready(())
            } else {
                Poll::Pending
            }
        })
        .await
    }

    fn ignored(kind: SignalKind) -> bool {
        // SAFETY: a plain C struct, whose zero is a valid value.
        let mut old: libc::sigaction = unsafe { std::mem::zeroed() };
        // SAFETY: a query: no action is set, and `old` is only written.
        let read = unsafe { libc::sigaction(kind.as_raw_value(), std::ptr::null(), &mut old) };
        read == 0 && old.sa_sigaction == libc::SIG_IGN
    }
}

/// Windows: the console's own handler puts the modes back (`terminal`).
#[cfg(not(unix))]
mod signals {
    pub(in crate::mux::client_exec) struct Signals;

    impl Signals {
        pub(in crate::mux::client_exec) fn new() -> Signals {
            Signals
        }
    }

    pub(super) async fn next(_: &mut Option<Signals>) {
        std::future::pending().await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Who gets a pty, and who is told that there is none: OpenSSH's table.
    #[test]
    fn a_pty_is_given_as_openssh_gives_it() {
        let args = |tty, no_tty, stdin_null| SshArgs { tty, no_tty, stdin_null, ..SshArgs::default() };
        #[rustfmt::skip]
        let rows = [
            // -t, -T, -n; a shell, stdin a terminal; a pty, the line.
            (args(0, false, false), false, true, (false, false)),
            (args(0, false, false), true, true, (true, false)),
            (args(0, false, false), true, false, (false, false)),
            (args(0, false, true), true, true, (false, false)),
            (args(0, true, false), true, true, (false, false)),
            (args(1, false, false), false, true, (true, false)),
            (args(1, false, false), false, false, (false, true)),
            (args(1, false, true), false, true, (false, true)),
            (args(1, true, false), false, true, (false, false)),
            (args(2, false, false), false, false, (true, false)),
            (args(2, false, true), true, false, (true, false)),
        ];
        for (ssh, shell, terminal, want) in rows {
            let said = (ssh.tty, ssh.no_tty, ssh.stdin_null, shell, terminal);
            assert_eq!(decide(&ssh, shell, terminal), want, "{said:?}");
        }
    }

    /// The escapes of a session that another process carries: the end and the
    /// help; each other pair of keys goes to the host as it was typed.
    #[test]
    fn only_the_end_and_the_help_are_escapes_here() {
        let keys = || Keys { escapes: Some(Escapes::new(b'~').carried()), ..Keys::none() };
        assert_eq!(keys().typed(b"ls\r~.x".to_vec()), Typed { data: b"ls\r".to_vec(), help: None, stop: true });
        let help = keys().typed(b"~?".to_vec()).help.unwrap();
        assert!(help.contains("~.") && !help.contains("~R") && !help.contains("~#") && !help.contains("~Z"), "{help}");
        for sent in [&b"~R"[..], b"~#", b"~Z", b"~C", b"~d", b"echo ~.\r"] {
            assert_eq!(keys().typed(sent.to_vec()), Typed { data: sent.to_vec(), help: None, stop: false });
        }
        let mut none = keys();
        none.no_pty();
        assert_eq!(none.typed(b"~.".to_vec()), Typed { data: b"~.".to_vec(), help: None, stop: false });
    }
}
