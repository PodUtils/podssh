//! A run of this program in the background for one whose own streams belong
//! to somebody else: `podssh mux connect`, which stock ssh started, starts a
//! mux. The run shares nothing with its starter: no terminal, no stdin, and
//! pipes of its own for its lines, which are read here and never copied to a
//! stream of this process. It leaves them at ready, as each run of
//! [`super::start`] does.

use std::ffi::OsString;
use std::io::{BufRead, BufReader, PipeReader};
use std::process::Command;
use std::sync::mpsc;
use std::time::Duration;

use super::{binaries, child, code_of, hazards, lock, log, starter, supervise, CHILD_FLAG, READY};

/// The last lines of a run's stderr that are kept.
const KEPT: usize = 64;
/// How long the stderr of a run that ended may still be open: a program that
/// it started can hold it.
const LAST: Duration = Duration::from_secs(1);

/// How a run went until it was ready.
pub(crate) enum Came {
    /// It serves; what the starter should hear of the way it was started.
    Ready(Vec<String>),
    /// It ended first: its exit code, and its lines on stderr.
    Ended(i32, Vec<String>),
    /// Neither within the limit. It ends by itself, as its starter goes.
    Late,
}

/// Start `podssh WORDS` in the background, with `env` too, and wait `limit`
/// for it.
pub(crate) fn start(words: &[OsString], env: &[(&str, String)], limit: Duration) -> Result<Came, String> {
    if let Some(why) = hazards::refusal() {
        return Err(why);
    }
    log::sweep();
    let mut tried = vec!["this program could not start itself again".to_string()];
    for program in binaries() {
        let mut cmd = Command::new(&program);
        child::name_it(&mut cmd);
        cmd.arg(CHILD_FLAG).args(words);
        for name in [lock::NAME_VARIABLE, lock::SUPERVISOR_VARIABLE, supervise::LOG_VARIABLE] {
            cmd.env_remove(name);
        }
        cmd.envs(env.iter().map(|(name, value)| (name, value)));
        child::keep_own_handles();
        let mut notes = Vec::new();
        match child::start_apart(&mut cmd, &mut |note| notes.push(note.to_string())) {
            Ok((out, err, end)) => return Ok(wait(out, err, end, limit, notes)),
            Err(e) => tried.push(format!("{}: {}", program.display(), podssh_ws::text::said(&e))),
        }
    }
    Err(tried.join("; "))
}

fn wait(out: PipeReader, err: PipeReader, end: child::End, limit: Duration, notes: Vec<String>) -> Came {
    let (tell, told) = mpsc::channel();
    let lines = std::thread::spawn(move || {
        let mut kept = std::collections::VecDeque::new();
        for line in BufReader::new(err).split(b'\n').map_while(Result::ok) {
            kept.push_back(podssh_ws::text::one_line(&String::from_utf8_lossy(&line)));
            if kept.len() > KEPT {
                kept.pop_front();
            }
        }
        let _ = tell.send(Vec::from(kept));
    });
    drop(lines);
    let (ready, is_ready) = mpsc::channel();
    std::thread::spawn(move || {
        // Each other line is the run's sign that it lives, or nobody's.
        let read = BufReader::new(out).lines().map_while(Result::ok);
        let _ = ready.send(read.filter(|line| line != starter::WAITS).any(|line| line.starts_with(READY)));
    });
    match is_ready.recv_timeout(limit) {
        Ok(true) => Came::Ready(notes),
        Ok(false) => {
            let code = end().map_or(podssh_ssh::EXIT_FAILURE, code_of);
            Came::Ended(code, told.recv_timeout(LAST).unwrap_or_default())
        }
        Err(_) => Came::Late,
    }
}
