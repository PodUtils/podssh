//! What a run of `cp`, `mv` or `scp` ended with: each file done, each item
//! skipped by design or by `--no-clobber` and `--update` (T-473), and its
//! failures. Each failure is said once (T-476): the first keeps the run's
//! exit code, in the order of the sources (T-297). Where the run ends with a
//! summary, the first waits for it and is the last line, as a failure before
//! any file is (T-1129); each later one is said when it comes.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use podssh_ssh::Log;

use super::dry;
use super::mirror;
use super::resume::Before;
use super::transfer::{Done, Failed};

/// What a run ended with: each file done, and the first failure.
#[derive(Default)]
pub(super) struct Outcome {
    pub(super) done: Vec<Done>,
    /// The first failure: its code is the run's.
    pub(super) failed: Option<(String, Failed)>,
    /// The first failure was said when it came.
    pub(super) said: bool,
    /// Each failure after the first, said when it came: with `--jsonl`,
    /// an `error` object each.
    pub(super) more: Vec<(String, Failed)>,
    /// Each device, FIFO or socket of a tree, not copied and no failure
    /// (T-476), with its kind; and each file whose destination stays, as
    /// `--no-clobber` or `--update` asks (T-473), with why.
    pub(super) skipped: Vec<(String, &'static str)>,
    /// The first leg of a move between servers: each source as it was.
    pub(super) recorded: Vec<Before>,
    /// The actions of a dry run (T-143), in their order.
    pub(super) planned: Vec<dry::Planned>,
    /// `mv -r`: each link and directory of a tree that the move removed; a
    /// file says it in its own `done` (T-925).
    pub(super) removed: Vec<String>,
    /// What `--delete` removed (T-144), and what waits for the end of the
    /// run.
    pub(super) deleted: Vec<String>,
    pub(super) pending: Vec<mirror::Pending>,
    /// The files that `podssh run` did not send again (T-192).
    pub(super) unchanged: usize,
    /// The paths of a tree's source that the excludes left out, each the
    /// top of what it left out (T-475).
    pub(super) left_out: usize,
    /// A copy between servers came down to this host and went up again,
    /// so its bytes went both ways (T-486).
    pub(super) through: bool,
}

/// The run ends with a summary, so its first failure waits for it: set
/// once by `run_cp`, before the run, for one run in each process.
static HOLD: AtomicBool = AtomicBool::new(false);

/// The words of the first failure that waits for the summary, for an end
/// that drops the outcome (an interruption, the `--timeout`).
static HELD: Mutex<Option<String>> = Mutex::new(None);

/// Whether the run's first failure waits for the summary (T-1129); no
/// failure of an earlier run waits.
pub(super) fn hold_first(on: bool) {
    HOLD.store(on, Ordering::SeqCst);
    take_held();
}

/// The first failure that waits and that nothing said: said by the caller.
pub(super) fn take_held() -> Option<String> {
    HELD.lock().unwrap_or_else(|e| e.into_inner()).take()
}

/// Whether a run's first failure waits: with a summary, and when no other
/// waits already (an outcome of a second connection of the run).
fn holds(on: bool, waiting: bool) -> bool {
    on && !waiting
}

impl Outcome {
    /// A failure of `name`: the first is kept for the exit code, each later
    /// one for `--jsonl`. Each is said now, but the run's first where a
    /// summary comes, which says it after the summary.
    pub(super) fn fail(&mut self, log: &Log, name: String, mut failed: Failed) {
        // One sentence in the system's words, however the failure was made
        // (T-929).
        failed.message = super::words::named_once(&super::words::plain(&failed.message));
        if self.failed.is_none() {
            let mut held = HELD.lock().unwrap_or_else(|e| e.into_inner());
            let wait = holds(HOLD.load(Ordering::SeqCst), held.is_some());
            if wait {
                *held = Some(failed.message.clone());
            } else {
                log.error(&failed.message);
            }
            self.failed = Some((name, failed));
            self.said = !wait;
        } else {
            log.error(&failed.message);
            self.more.push((name, failed));
        }
    }

    /// Each failure, the first first.
    pub(super) fn failures(&self) -> impl Iterator<Item = &(String, Failed)> {
        self.failed.iter().chain(&self.more)
    }

    /// A file's answer: copied, or left out as the run asked (T-473), which
    /// the look said when it came and the summary counts as a skip.
    pub(super) fn add(&mut self, done: Done) {
        match done.skipped {
            Some(skip) => self.skipped.push((done.source, skip.why())),
            None => self.done.push(done),
        }
    }

    /// `mv -r`: the paths of a tree that its move removed (T-925). A file
    /// that the run copied says so in its `done`; each other path (a link, a
    /// directory) is kept apart for the record.
    pub(super) fn removed_in_tree(&mut self, gone: Vec<String>) {
        for path in gone {
            match self.done.iter_mut().find(|done| done.source == path) {
                Some(done) => done.removed = Some(true),
                None => self.removed.push(path),
            }
        }
    }

    /// The sources that the run left out, by their names.
    pub(super) fn left(&self) -> std::collections::HashSet<&str> {
        self.skipped.iter().map(|(source, _)| source.as_str()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exitmap::Fault;

    #[test]
    fn each_failure_is_kept_and_the_first_gives_the_code() {
        let log = Log::new(podssh_ssh::LogLevel::Quiet);
        let mut outcome = Outcome::default();
        outcome.fail(&log, "a".into(), Failed::new(Fault::NoInput, "a: missing".into()));
        outcome.fail(&log, "b".into(), Failed::new(Fault::CantCreate, "b: not written".into()));
        assert!(outcome.said, "said when it came");
        assert_eq!(outcome.failed.as_ref().map(|(_, f)| f.fault), Some(Fault::NoInput));
        let names: Vec<&str> = outcome.failures().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, ["a", "b"]);
    }

    /// One table: the first failure waits only with a summary, and only
    /// when no other waits (T-1129).
    #[test]
    fn the_first_failure_waits_for_the_summary_alone() {
        for (on, waiting, holds_it) in [(true, false, true), (true, true, false), (false, false, false)] {
            assert_eq!(holds(on, waiting), holds_it, "summary {on}, another waits {waiting}");
        }
    }

    #[test]
    fn a_tree_s_move_names_each_path_that_it_removed() {
        let mut outcome = Outcome::default();
        outcome.add(Done { source: "t/a".into(), bytes: 1, ..Done::default() });
        outcome.add(Done { source: "t/b".into(), bytes: 1, ..Done::default() });
        outcome.removed_in_tree(vec!["t/a".into(), "t/l".into(), "t".into()]);
        let flags: Vec<Option<bool>> = outcome.done.iter().map(|d| d.removed).collect();
        assert_eq!(flags, [Some(true), None], "the file removed says so, the other stays");
        assert_eq!(outcome.removed, ["t/l", "t"], "a link and a directory, apart");
    }

    #[test]
    fn a_failure_is_said_in_the_system_s_words() {
        let log = Log::new(podssh_ssh::LogLevel::Quiet);
        let mut outcome = Outcome::default();
        let raw =
            Failed { fault: Fault::NoInput, message: "f: No such file (os error 2)".into(), cause: Default::default() };
        outcome.fail(&log, "f".into(), raw);
        assert_eq!(outcome.failed.map(|(_, f)| f.message), Some("f: No such file".to_string()));
    }

    #[test]
    fn a_path_said_twice_at_the_start_is_said_once() {
        for (said, want) in [
            ("/t/big: /t/big: the command's channel broke: x", "/t/big: the command's channel broke: x"),
            ("/t/big: /t/big: /t/big: a", "/t/big: a"),
            ("/t/big: the command's channel broke: x", "/t/big: the command's channel broke: x"),
            ("/t/big: /t/bigger: a", "/t/big: /t/bigger: a"),
            ("a: b: a: c", "a: b: a: c"),
            ("no colon", "no colon"),
            ("", ""),
        ] {
            assert_eq!(crate::cp::words::named_once(said), want, "{said}");
        }
        let log = Log::new(podssh_ssh::LogLevel::Quiet);
        let mut outcome = Outcome::default();
        outcome.fail(&log, "f".into(), Failed::new(Fault::SessionFault, "f: f: the command's channel broke".into()));
        assert_eq!(outcome.failed.map(|(_, f)| f.message), Some("f: the command's channel broke".to_string()));
    }

    #[test]
    fn a_file_left_out_is_a_skip_and_no_copy() {
        let mut outcome = Outcome::default();
        outcome.add(Done { source: "a".into(), bytes: 3, ..Done::default() });
        outcome.add(crate::cp::clobber::skipped("b", "far/b", crate::cp::clobber::Skip::Exists));
        assert_eq!(outcome.done.len(), 1);
        assert_eq!(outcome.skipped, [("b".to_string(), "exists")]);
        assert!(outcome.left().contains("b") && !outcome.left().contains("a"));
    }
}
