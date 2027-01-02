//! How a client reaches a mux and waits for its answer. A mux that is there
//! and says nothing (its process is stopped, or the host is very busy) is
//! waited for, with a line that says so, and is never taken for one that does
//! not run: whoever starts another one then has two.

use std::io::{self, Write};
use std::time::Duration;

use podssh_ssh::EXIT_FAILURE;
use serde_json::{Map, Value};
use tokio::io::AsyncRead;
use tokio::time::Instant;

use super::super::frame::{self, Frames, Kind, Op, Why};
use super::super::home::answer::Kind::Retry;
use super::super::{local, runtime, MuxArgs, NO_RUNTIME};
use super::{find, no_protocol, request, said_no, unreached, Failed, Found, Stream};
use crate::exitmap::sysexits::EX_TEMPFAIL;

/// How long a client waits for a mux that says nothing.
pub(in crate::mux) const STILL: Duration = Duration::from_secs(60);
/// A mux that makes a command wait says why within 5 s: one that said nothing
/// for this long stands still.
const SAY_FIRST: Duration = Duration::from_secs(6);
const SAY_EVERY: Duration = Duration::from_secs(5);
/// How often a place whose queue is full is tried again.
const STEP: Duration = Duration::from_millis(50);
/// The longest wait that a clock can be asked for: a year.
const MOST: Duration = Duration::from_secs(frame::WITHIN_MOST);
/// What a mux has to say itself that a wait is over, before its client does.
const GRACE: Duration = Duration::from_secs(2);

/// The wait for a mux: from its last word, or from the start.
pub(in crate::mux) struct Patience {
    host: String,
    began: Instant,
    heard: Instant,
    line: Instant,
    limit: Duration,
    /// The end of the whole wait, whatever the mux says.
    end: Option<Instant>,
    /// The same for a next try, once `end` was taken away.
    first_end: Option<Instant>,
}

impl Patience {
    /// `within`: how long this client may wait in all.
    pub(in crate::mux) fn new(host: &str, within: Option<Duration>) -> Patience {
        let now = Instant::now();
        let end = within.map(|within| now + within.min(MOST) + GRACE);
        Patience {
            host: host.to_string(),
            began: now,
            heard: now,
            line: now + SAY_FIRST,
            limit: STILL,
            end,
            first_end: end,
        }
    }

    pub(in crate::mux) fn for_exec(host: &str, within: Option<Duration>) -> Self {
        let mut patience = Self::new(host, within);
        if let Some(wait) = within {
            // The result still needs time to reach the caller's stderr.
            patience.end = Some(patience.began + wait.min(MOST) - crate::mux::given::report_time(wait));
            patience.first_end = patience.end;
            if wait >= Duration::from_secs(2) {
                patience.line = patience.line.min(patience.began + wait / 2);
            }
        }
        patience
    }

    /// What was asked runs, and nothing but its own end is waited for.
    pub(in crate::mux) fn unbounded(&mut self) {
        self.end = None;
    }

    /// Nothing ran after all: the next try has what is left of the wait.
    pub(in crate::mux) fn bounded_again(&mut self) {
        self.end = self.first_end;
    }

    /// An engine of an older podssh, which has the whole wait for itself, is
    /// heard out: it alone knows whether the command went.
    pub(in crate::mux) fn hears_out(&mut self) -> bool {
        let later = self.first_end.map(|end| end + GRACE);
        let more = self.end.is_some() && self.end < later && Instant::now() < self.heard + self.limit;
        if more {
            self.end = later;
        }
        more
    }

    pub(in crate::mux) fn deadline(&self) -> Option<Instant> {
        self.end
    }

    pub(in crate::mux) fn bounded(&self) -> bool {
        self.end.is_some()
    }

    /// The mux said something.
    pub(in crate::mux) fn heard(&mut self) {
        self.heard = Instant::now();
        self.line = self.heard + SAY_FIRST;
    }

    pub(in crate::mux) fn heard_if(&mut self, it: bool) {
        if it {
            self.heard();
        }
    }

    /// Whether a mux that said nothing just now is still waited for.
    pub(in crate::mux) fn lasts(&self) -> bool {
        let now = Instant::now();
        now < self.heard + self.limit && self.end.is_none_or(|end| now < end)
    }

    /// When something is due, if the mux says nothing until then.
    pub(in crate::mux) fn next(&self) -> Instant {
        let end = self.heard + self.limit;
        self.line.min(self.end.map_or(end, |at| at.min(end)))
    }

    /// Its time came: a line for the person who waits, or the end.
    pub(in crate::mux) fn due(&mut self) -> Result<Option<String>, Failed> {
        let now = Instant::now();
        let quiet = (now - self.heard).as_secs();
        if self.end.is_some_and(|end| now >= end) || now >= self.heard + self.limit {
            return Err(self.still(quiet));
        }
        if now < self.line {
            return Ok(None);
        }
        self.line = now + SAY_EVERY;
        Ok(Some(format!("the mux of {} runs and gives no answer for {quiet} s, still waiting", self.host)))
    }

    /// 75, and a word of its own: the mux is there.
    fn still(&self, quiet: u64) -> Failed {
        let waited = self.began.elapsed().as_secs().max(quiet);
        let line = format!(
            "the mux of {} is there and gave no answer within {waited} s: its process is stopped, or this host is \
             very busy",
            self.host
        );
        Failed { code: EX_TEMPFAIL, why: Why::new(line.clone(), "no_answer", "retry"), line }
    }
}

/// Whether the place is served, by one who does not take clients now.
fn is_still(e: &io::Error) -> bool {
    /// `ERROR_PIPE_BUSY`: each instance of the pipe has a client.
    const PIPE_BUSY: i32 = 231;
    e.kind() == io::ErrorKind::WouldBlock || cfg!(windows) && e.raw_os_error() == Some(PIPE_BUSY)
}

/// The local stream to `found`, whose server must run as this user.
pub(in crate::mux) async fn reach(
    found: &Found,
    host: &str,
    patience: &mut Patience,
    say: &mut dyn FnMut(String),
) -> Result<Stream, Failed> {
    let at = match found {
        Found::At(at) => at,
        Found::Machine(home, name) => loop {
            let bound = patience.next().saturating_duration_since(Instant::now());
            match super::super::home::client::reach(home, name, bound).await {
                Ok(talk) => return Ok(talk.stream),
                Err(fail) if fail.code == "busy_elsewhere" && fail.kind == Retry => {
                    patience.due()?.into_iter().for_each(&mut *say);
                }
                Err(fail) => return Err(Failed::of_home(fail)),
            }
        },
    };
    loop {
        match tokio::time::timeout_at(patience.next(), local::connect(at)).await {
            Ok(Ok(stream)) => return Ok(Box::new(stream)),
            Ok(Err(e)) if is_still(&e) => tokio::time::sleep(STEP).await,
            Ok(Err(e)) => return Err(unreached(at, host, &e)),
            Err(_) => {}
        }
        if Instant::now() >= patience.next() {
            patience.due()?.into_iter().for_each(&mut *say);
        }
    }
}

/// The next frame of a mux that owes one.
async fn owed<R: AsyncRead + Unpin>(
    frames: &mut Frames,
    rd: &mut R,
    patience: &mut Patience,
    say: &mut dyn FnMut(String),
) -> Result<io::Result<Option<(Kind, Vec<u8>)>>, Failed> {
    loop {
        match tokio::time::timeout_at(patience.next(), frames.next(rd)).await {
            Ok(got) => return Ok(got),
            Err(_) => patience.due()?.into_iter().for_each(&mut *say),
        }
    }
}

/// A short request and its reply; `within` bounds the whole of it.
pub(in crate::mux) async fn ask(
    at: &Found,
    host: &str,
    request: &[u8],
    within: Option<Duration>,
    say: &mut dyn FnMut(String),
) -> Result<Map<String, Value>, Failed> {
    ask_before(at, host, request, &mut Patience::new(host, within), say).await
}

/// A control request sharing its caller's deadline with the work that follows.
pub(in crate::mux) async fn ask_before(
    at: &Found,
    host: &str,
    request: &[u8],
    patience: &mut Patience,
    say: &mut dyn FnMut(String),
) -> Result<Map<String, Value>, Failed> {
    let mut stream = reach(at, host, patience, say).await?;
    let wrote = {
        let writing = frame::write(&mut stream, Kind::Request, request);
        tokio::pin!(writing);
        loop {
            match tokio::time::timeout_at(patience.next(), &mut writing).await {
                Ok(wrote) => break wrote,
                Err(_) => patience.due()?.into_iter().for_each(&mut *say),
            }
        }
    };
    if let Err(e) = wrote {
        return Err(Failed::none(host, &format!("{at}: {}", podssh_ws::text::said(&e))));
    }
    let mut frames = Frames::default();
    loop {
        let got = owed(&mut frames, &mut stream, patience, say).await?;
        patience.heard();
        match got {
            Ok(Some((Kind::Reply, body))) => {
                return frame::parse_reply(&body).map_err(|(code, why)| said_no(&body, host, code, &why));
            }
            Ok(Some((Kind::Message, line))) => say(podssh_ws::text::one_line(&String::from_utf8_lossy(&line))),
            _ => return Err(Failed::of(no_protocol(host, at), EXIT_FAILURE)),
        }
    }
}

/// `op` of the mux of `args`, waited for with the lines of the wait on `err`:
/// its place and its reply.
pub(in crate::mux) fn asked(
    args: &MuxArgs,
    op: &Op,
    err: &mut dyn Write,
) -> Result<(Found, Map<String, Value>), Failed> {
    let Some(runtime) = runtime(err) else { return Err(Failed::of("no runtime".into(), NO_RUNTIME)) };
    let at = find(args)?;
    // A question starts nothing.
    if let (Found::Machine(home, _), Op::Check) = (&at, op) {
        super::super::home::client::must_run(home).map_err(Failed::of_home)?;
    }
    let within = args.wait.map(Duration::from_secs);
    let mut say = |line: String| drop(writeln!(err, "podssh mux: {line}"));
    let reply = runtime.block_on(ask(&at, args.host(), &request(args, op), within, &mut say))?;
    Ok((at, reply))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The lines of a wait for a mux that says nothing, and its end, which is
    /// neither "none runs" nor the code of a command.
    #[tokio::test(start_paused = true)]
    async fn a_mux_that_stands_still_is_waited_for_and_then_75() {
        for (within, ends, lines) in [(None, 60, 11), (Some(7), 9, 1), (Some(1), 3, 0)] {
            let (mut near, _far) = tokio::io::duplex(64);
            let started = Instant::now();
            let mut patience = Patience::new("box1", within.map(Duration::from_secs));
            let mut said = Vec::new();
            let mut say = |line: String| said.push(line);
            let failed = owed(&mut Frames::default(), &mut near, &mut patience, &mut say).await.err().unwrap();
            assert_eq!((started.elapsed().as_secs(), said.len()), (ends, lines), "{within:?}: {said:?}");
            assert_eq!((failed.code, &*failed.why.code, &*failed.why.kind), (75, "no_answer", "retry"));
            assert!(!failed.line.contains("start"), "{}", failed.line);
            assert!(said.iter().all(|line| line.contains("no answer for")), "{said:?}");
        }
    }

    /// A mux that says why it waits stands never still.
    #[tokio::test(start_paused = true)]
    async fn a_mux_that_speaks_is_waited_for_as_long_as_it_takes() {
        let mut patience = Patience::new("box1", None);
        for _ in 0..100 {
            tokio::time::sleep(Duration::from_secs(5)).await;
            assert!(Instant::now() < patience.next());
            patience.heard();
        }
    }
}
