//! The events of a connection for a log: one line for each change, never the
//! same again. A try that fails and the next one are no two events.

use super::link::{Phase, State, Waits};
use super::status::text_of;

/// The states that a log tells apart.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Seen {
    Start,
    Up(u64),
    Silent,
    Away,
    Refused,
    Idle,
    Expired,
}

/// What was said last.
pub(in crate::mux) struct Teller {
    last: Seen,
    /// The first connection is said too: a mux that says its own line of
    /// ready leaves it out.
    first: bool,
    /// The connections that waited for their road, and how many ended beside
    /// another one.
    waits: Vec<Waits>,
    ended: usize,
}

/// A connection that waits for its road, for a log and the status: `since` and
/// `until` in RFC 3339.
pub(in crate::mux) fn waits(connection: u64, since: &str, until: Option<&str>, work: usize) -> String {
    let until = until.map_or_else(String::new, |until| format!(", until {until} at most"));
    format!("connection {connection} waits for its road since {since}{until}, with {}", on_it(work))
}

fn on_it(work: usize) -> String {
    match work {
        0 => "nothing on it".into(),
        1 => "1 command or stream on it".into(),
        n => format!("{n} commands and streams on it"),
    }
}

impl Teller {
    pub(in crate::mux) fn new(first: bool) -> Teller {
        Teller { last: Seen::Start, first, waits: Vec::new(), ended: 0 }
    }

    /// The lines for `state`: what ended, the machine, and each connection that
    /// begins to wait for its road or has it again.
    pub(in crate::mux) fn lines(&mut self, state: &State) -> Vec<String> {
        // The last one is the first.
        let new = state.ended.saturating_sub(self.ended).min(state.ends.len());
        let ends = state.ends[..new].iter().rev();
        let mut lines: Vec<String> = ends
            .map(|end| format!("connection {} ended, with {}: {}", end.connection, on_it(end.work), end.why))
            .collect();
        self.ended = state.ended;
        lines.extend(self.line(state));
        let before = std::mem::replace(&mut self.waits, state.waits.clone());
        let is_in = |all: &[Waits], one: &Waits| {
            all.iter().any(|w| (w.connection, w.since, w.until) == (one.connection, one.since, one.until))
        };
        for now in state.waits.iter().filter(|now| !is_in(&before, now)) {
            let until = now.until.map(text_of);
            lines.push(waits(now.connection, &text_of(now.since), until.as_deref(), now.work));
        }
        for was in before.iter().filter(|was| !state.waits.iter().any(|w| w.connection == was.connection)) {
            if state.generations.contains(&was.connection) {
                lines.push(format!("connection {} has its road again, with {}", was.connection, on_it(was.work)));
            }
        }
        lines
    }

    /// The line for `state`, where it is an event.
    fn line(&mut self, state: &State) -> Option<String> {
        let now = match state.phase {
            Phase::Up => Seen::Up(state.generation),
            Phase::Silent => Seen::Silent,
            Phase::Refused => Seen::Refused,
            Phase::Down if self.last == Seen::Start && self.first => Seen::Away,
            Phase::Connecting | Phase::Down if self.last == Seen::Start => Seen::Start,
            Phase::Idle => Seen::Idle,
            Phase::Expired => Seen::Expired,
            // It is asked again each minute.
            Phase::Connecting if self.last == Seen::Refused => Seen::Refused,
            Phase::Connecting if self.last == Seen::Idle => Seen::Idle,
            Phase::Connecting | Phase::Down => Seen::Away,
        };
        let last = std::mem::replace(&mut self.last, now);
        if last == now {
            return None;
        }
        let reason = state.waiting_reason.as_deref().unwrap_or_default();
        match (last, now) {
            (Seen::Start, Seen::Up(_)) => self.first.then(|| "connected".to_string()),
            (_, Seen::Start) => None,
            (_, Seen::Up(generation)) => Some(format!("connected again (connection {generation})")),
            (_, Seen::Silent) => Some("the machine does not answer; its commands stay".into()),
            (Seen::Start, Seen::Away) => Some(format!("no connection yet: {reason}")),
            (_, Seen::Away) => Some(format!("the connection was lost: {reason}")),
            (_, Seen::Refused) => Some(format!("the machine refuses: {reason}")),
            (_, Seen::Idle) => Some("nobody uses it: no connection until the next command".into()),
            (_, Seen::Expired) => Some(format!("nothing new goes out: {reason}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::link::Ended;
    use super::*;

    #[test]
    fn each_event_is_one_line_however_often_a_machine_is_tried() {
        let state = |phase, generation| State { phase, generation, ..State::default() };
        let (up, down, connecting) = (state(Phase::Up, 1), state(Phase::Down, 0), state(Phase::Connecting, 0));
        let refused = state(Phase::Refused, 0);
        let run = |first| {
            let mut teller = Teller::new(first);
            let states = [&connecting, &down, &connecting, &down, &up, &up, &down, &connecting, &down, &refused];
            let more = [&connecting, &refused, &state(Phase::Up, 2)];
            states.into_iter().chain(more).map(|state| teller.lines(state).len()).sum::<usize>()
        };
        // Not reached, connected, lost, refused, connected; with no home the
        // first two are the start's own.
        assert_eq!((run(true), run(false)), (5, 3));
    }

    /// A connection that waits for its road is one line at its begin and one at
    /// its end, whatever else changes; and each that ended is one, also where
    /// the log missed a state.
    #[test]
    fn a_connection_that_waits_and_one_that_ended_are_lines_of_their_own() {
        let at = |seconds| std::time::UNIX_EPOCH + std::time::Duration::from_secs(seconds);
        let waits = |work| Waits { connection: 1, since: at(1_760_000_000), until: Some(at(1_760_000_600)), work };
        let ended = |connection| Ended { connection, work: 0, why: "gone".into() };
        let up = State { phase: Phase::Up, generation: 2, generations: vec![1, 2], ..State::default() };
        let mut teller = Teller::new(false);
        let mut said = |state: State| teller.lines(&state);
        assert_eq!(said(up.clone()), [""; 0]);
        let line = "connection 1 waits for its road since 2025-10-09T08:53:20Z, until 2025-10-09T09:03:20Z at most, \
                    with 2 commands and streams on it";
        assert_eq!(said(State { waits: vec![waits(2)], ..up.clone() }), [line]);
        assert_eq!(said(State { waits: vec![waits(1)], ..up.clone() }), [""; 0]);
        let revised = Waits { until: Some(at(1_760_000_610)), ..waits(1) };
        let lines = said(State { waits: vec![revised], ..up.clone() });
        assert!(lines[0].contains("until 2025-10-09T09:03:30Z"));
        assert_eq!(said(up.clone()), ["connection 1 has its road again, with 1 command or stream on it"]);
        let two = State { generations: vec![2], ends: vec![ended(3), ended(1)], ended: 2, ..up };
        let line = |n| format!("connection {n} ended, with nothing on it: gone");
        assert_eq!(said(two.clone()), [line(1), line(3)]);
        assert_eq!(said(two), [""; 0]);
    }
}
