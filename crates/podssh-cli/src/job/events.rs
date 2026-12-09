//! `podssh job events HOST ID` (T-1170): a job's states as JSON lines, for
//! an agent that waits for one. Each line is one object with `schema`,
//! `event`, `job`, `host` and `time_ms`; the events are `status` (each
//! change of the job's state, the first read too), `started` (the job ran:
//! once, before the `status` that shows it), `child_exited` with
//! `exit_code` (once), and `end` last, with the state and the exit code of
//! `job wait`. No output line goes here: `log` has those. The state is read
//! each [`POLL`] over one connection, and a connection that broke is made
//! again; the [`Tracker`] outlives it, so no event is given twice.

use std::io::{self, IsTerminal, Write};
use std::sync::Arc;
use std::time::Duration;

use podssh_ssh::{Connection, Log, EXIT_FAILURE};
use podssh_ws::ProxyChoice;
use serde_json::{json, Value};

use super::{far, first_line, now_ms, queue, unexpected};
use crate::ssh::resolve::Resolved;

/// The version of an event's shape.
pub const SCHEMA: u32 = 1;
/// How often the state is read: an agent that waits wants it soon.
pub const POLL: Duration = Duration::from_secs(1);

/// What `--status-protocol` and `--notify-url` ask of the stream (T-1171).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Asked {
    /// Read OSC 7501 in the job's output, on the far host, and tell a
    /// terminal on stderr when the state is or stops being `blocked`.
    pub osc: bool,
    /// The URL that gets a POST for each `blocked`.
    pub notify: Option<String>,
}

/// The sequence for a terminal on stderr: OSC 7501, the Program Status
/// Protocol, for `event` if it shows the job entering or leaving `blocked`.
fn terminal_sequence(event: &Value, was_blocked: bool) -> Option<&'static str> {
    if event["event"] != "status" {
        return None;
    }
    match (event["state"].as_str(), was_blocked) {
        (Some("blocked"), _) => Some("\x1b]7501;state=blocked\x07"),
        (Some("running"), true) => Some("\x1b]7501;state=running\x07"),
        _ => None,
    }
}

/// What the stream has said of one job: so that a state is said once, and
/// each of `started`, `child_exited` and `end` once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tracker {
    host: String,
    id: String,
    last: Option<String>,
    ran: bool,
    exited: bool,
    ended: bool,
}

impl Tracker {
    pub fn new(host: &str, id: &str) -> Tracker {
        Tracker { host: host.into(), id: id.into(), last: None, ran: false, exited: false, ended: false }
    }

    /// Whether the `end` event was given.
    pub fn ended(&self) -> bool {
        self.ended
    }

    fn event(&self, name: &str, now: u64, more: Value) -> Value {
        let mut object = json!({
            "schema": SCHEMA, "event": name, "job": self.id, "host": self.host, "time_ms": now,
        });
        if let (Some(into), Some(from)) = (object.as_object_mut(), more.as_object()) {
            into.extend(from.iter().map(|(k, v)| (k.clone(), v.clone())));
        }
        object
    }

    /// The events that a read of `state` and `status` adds, in order; none
    /// for a state that was said and has no news.
    pub fn observe(&mut self, state: &str, status: Option<i32>, now: u64) -> Vec<Value> {
        let mut events = Vec::new();
        if self.ended {
            return events;
        }
        let ran = matches!(state, "running" | "blocked" | "done");
        if ran && !self.ran {
            self.ran = true;
            events.push(self.event("started", now, json!({})));
        }
        if self.last.as_deref() != Some(state) {
            self.last = Some(state.to_string());
            events.push(self.event("status", now, json!({ "state": state, "status": status })));
        }
        match (state, status) {
            // A job that is done has its status a moment later at most: the
            // exit is said when it is there.
            ("done", Some(code)) if !self.exited => {
                self.exited = true;
                events.push(self.event("child_exited", now, json!({ "exit_code": code })));
                events.push(self.event("end", now, json!({ "state": "done", "exit_code": code })));
                self.ended = true;
            }
            ("lost", _) => {
                events.push(self.event("end", now, json!({ "state": "lost", "exit_code": null })));
                self.ended = true;
            }
            _ => {}
        }
        events
    }
}

/// Write each event as one line. A reader that went away is `Ok(false)`.
fn write(out: &mut dyn Write, events: &[Value]) -> Result<bool, io::Error> {
    for event in events {
        let wrote = writeln!(out, "{event}").and_then(|()| out.flush());
        match wrote {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::BrokenPipe => return Ok(false),
            Err(e) => return Err(e),
        }
    }
    Ok(true)
}

/// Follow the job `id` into `out`: the exit code of `job wait` (the job's
/// status; 255 for a job that is lost or not there, or a host that does not
/// answer), 0 for a reader that went away. After a connection broke, a new
/// one, [`queue::TRIES`] in a row at most with no answer.
pub(crate) async fn events(
    resolved: &Resolved,
    (host, id): (&str, &str),
    asked: &Asked,
    out: &mut dyn Write,
    log: &Arc<Log>,
) -> i32 {
    let mut tracker = Tracker::new(host, id);
    let (mut tries, mut reached) = (0u32, false);
    loop {
        if let Some(handles) = far::connect(resolved, log).await {
            reached = true;
            let handle = handles.last().expect("the destination's connection");
            let end = watch(handle, &mut tracker, asked, out, log, &mut tries).await;
            podssh_ssh::run::disconnect_all(&handles).await;
            if let Some(code) = end {
                return code;
            }
        }
        if !reached {
            return EXIT_FAILURE;
        }
        tries += 1;
        if tries > queue::TRIES {
            log.error(&format!(
                "job {id} on {host}: no answer after {} new connections; the job may still run",
                queue::TRIES
            ));
            return EXIT_FAILURE;
        }
        let pause = podssh_relay::open::backoff(tries);
        log.info(&format!("a new connection to {host} in {:.1} s ({tries} of {})", pause.as_secs_f64(), queue::TRIES));
        tokio::time::sleep(pause).await;
    }
}

/// Read the state over `handle` each [`POLL`] until the job ends:
/// `Some(exit code)`; `None` when a call broke, for a new connection.
async fn watch(
    handle: &Connection,
    tracker: &mut Tracker,
    asked: &Asked,
    out: &mut dyn Write,
    log: &Log,
    tries: &mut u32,
) -> Option<i32> {
    let (host, id) = (tracker.host.clone(), tracker.id.clone());
    // Only a terminal gets the sequence; a pipe's bytes are the program's.
    let tty = asked.osc && io::stderr().is_terminal();
    let proxy = ProxyChoice::FromEnvironment;
    let mut words = vec!["state", id.as_str()];
    if asked.osc {
        words.push("osc");
    }
    let mut was_blocked = false;
    loop {
        let lines = match far::lines(handle, &host, &words).await {
            Ok(lines) => lines,
            Err(why) => {
                log.info(&why);
                return None;
            }
        };
        *tries = 0;
        let first = match first_line(&host, &lines) {
            Ok(first) => first,
            Err(why) => {
                log.error(&why);
                return Some(EXIT_FAILURE);
            }
        };
        let Some((state, status)) = queue::parse_state(first) else {
            log.error(&unexpected(&host, first));
            return Some(EXIT_FAILURE);
        };
        let events = tracker.observe(&state, status, now_ms());
        match write(out, &events) {
            Ok(true) => {}
            Ok(false) => return Some(0),
            Err(e) => {
                let why = podssh_ws::text::said(&e);
                log.error(&format!("job {id} on {host}: the events could not be written here: {why}"));
                return Some(crate::exitmap::ioerr());
            }
        }
        for event in &events {
            if tty && let Some(sequence) = terminal_sequence(event, was_blocked) {
                let mut err = io::stderr();
                let _ = err.write_all(sequence.as_bytes()).and_then(|()| err.flush());
            }
            if event["event"] != "status" {
                continue;
            }
            was_blocked = event["state"] == "blocked";
            if was_blocked && let Some(url) = &asked.notify {
                // The job goes on whatever the hook does: one line.
                if let Err(why) = super::notify::fire(url, event, &proxy).await {
                    let to = super::notify::shown(url);
                    log.warning(&format!("job {id} on {host}: the notification to {to} failed: {why}"));
                }
            }
        }
        if tracker.ended() {
            return Some(match (state.as_str(), status) {
                ("done", Some(code)) => code.clamp(0, 255),
                _ => {
                    log.error(&queue::lost_line(&id, &host));
                    EXIT_FAILURE
                }
            });
        }
        tokio::time::sleep(POLL).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The names, and for each its state or exit code, of the events that
    /// the reads give, in order.
    fn said(reads: &[(&str, Option<i32>)], tracker: &mut Tracker) -> Vec<String> {
        let mut said = Vec::new();
        for (at, (state, status)) in reads.iter().enumerate() {
            for event in tracker.observe(state, *status, at as u64) {
                assert_eq!(event["schema"], SCHEMA);
                assert_eq!((event["job"].as_str(), event["host"].as_str()), (Some("abcd1234"), Some("web1")));
                let more = event.get("state").or_else(|| event.get("exit_code")).map(Value::to_string);
                let name = event["event"].as_str().unwrap();
                said.push(format!("{name}{}", more.map_or_else(String::new, |m| format!(" {m}"))));
            }
        }
        said
    }

    /// A job that queues, runs and exits with 3: the lines in order, the
    /// code in `child_exited` and in `end`, and each once, though a state is
    /// read again and the status comes after `done`.
    #[test]
    fn a_job_that_runs_and_exits_with_3_gives_its_events_in_order() {
        let mut tracker = Tracker::new("web1", "abcd1234");
        let reads = [
            ("queued", None),
            ("queued", None),
            ("running", None),
            ("running", None),
            ("done", None),
            ("done", Some(3)),
            ("done", Some(3)),
        ];
        let want =
            ["status \"queued\"", "started", "status \"running\"", "status \"done\"", "child_exited 3", "end \"done\""];
        assert_eq!(said(&reads, &mut tracker), want);
        assert!(tracker.ended());
    }

    /// A stream that goes on after a connection broke keeps its tracker: the
    /// reads that repeat give nothing, and a job seen first as done gives
    /// `started` before its `status`.
    #[test]
    fn a_stream_that_goes_on_repeats_no_event() {
        let mut tracker = Tracker::new("web1", "abcd1234");
        assert_eq!(said(&[("running", None)], &mut tracker), ["started", "status \"running\""]);
        assert!(said(&[("running", None), ("running", None)], &mut tracker).is_empty());
        let mut late = Tracker::new("web1", "abcd1234");
        let got = said(&[("done", Some(0))], &mut late);
        assert_eq!(got, ["started", "status \"done\"", "child_exited 0", "end \"done\""]);
    }

    /// A job that blocks and goes on gives a `status` for each change (with
    /// `--status-protocol`, the far script says `blocked`), and a terminal
    /// gets a sequence only when the job enters or leaves `blocked`.
    #[test]
    fn a_blocked_job_is_a_state_and_a_terminal_hears_each_change() {
        let mut tracker = Tracker::new("web1", "abcd1234");
        let reads = [("running", None), ("blocked", None), ("blocked", None), ("running", None), ("blocked", None)];
        let want = ["started", "status \"running\"", "status \"blocked\"", "status \"running\"", "status \"blocked\""];
        assert_eq!(said(&reads, &mut tracker), want);
        let mut was = false;
        let mut heard = Vec::new();
        for state in ["running", "blocked", "blocked", "running", "done"] {
            let event = json!({ "event": "status", "state": state });
            if let Some(sequence) = terminal_sequence(&event, was) {
                heard.push(sequence.trim_start_matches('\x1b').trim_end_matches('\x07'));
            }
            was = state == "blocked";
        }
        assert_eq!(heard, ["]7501;state=blocked", "]7501;state=blocked", "]7501;state=running"]);
        let other = json!({ "event": "started", "state": "blocked" });
        assert_eq!(terminal_sequence(&other, false), None, "only a status event");
    }

    /// A lost job ends the stream with no exit code, and no `started`.
    #[test]
    fn a_lost_job_ends_with_no_exit_code() {
        let mut tracker = Tracker::new("web1", "abcd1234");
        let mut events = tracker.observe("lost", None, 7);
        let end = events.pop().unwrap();
        assert_eq!(events.len(), 1, "the status of lost, no started");
        assert_eq!((end["event"].as_str(), end["state"].as_str()), (Some("end"), Some("lost")));
        assert!(end["exit_code"].is_null());
        assert!(tracker.observe("lost", None, 8).is_empty(), "nothing after the end");
    }

    /// A reader that went away is not a failure; another write error is.
    #[test]
    fn a_reader_that_went_is_told_from_a_write_that_failed() {
        struct Fails(io::ErrorKind);
        impl Write for Fails {
            fn write(&mut self, _: &[u8]) -> io::Result<usize> {
                Err(io::Error::from(self.0))
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        let events = [json!({ "event": "status" })];
        assert!(matches!(write(&mut Fails(io::ErrorKind::BrokenPipe), &events), Ok(false)));
        assert!(write(&mut Fails(io::ErrorKind::WouldBlock), &events).is_err());
        let mut text = Vec::new();
        assert!(matches!(write(&mut text, &events), Ok(true)));
        assert_eq!(text, b"{\"event\":\"status\"}\n");
    }
}
