//! The events of a connection for a log: one line for each change, never the
//! same again. A try that fails and the next one are no two events.

use super::link::{Phase, State};

/// The states that a log tells apart.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Seen {
    Start,
    Up(u64),
    Silent,
    Away,
    Refused,
}

/// What was said last.
pub(in crate::mux) struct Teller {
    last: Seen,
    /// The first connection is said too: a mux that says its own line of
    /// ready leaves it out.
    first: bool,
}

impl Teller {
    pub(in crate::mux) fn new(first: bool) -> Teller {
        Teller { last: Seen::Start, first }
    }

    /// The line for `state`, where it is an event.
    pub(in crate::mux) fn line(&mut self, state: &State) -> Option<String> {
        let now = match state.phase {
            Phase::Up => Seen::Up(state.generation),
            Phase::Silent => Seen::Silent,
            Phase::Refused => Seen::Refused,
            Phase::Down if self.last == Seen::Start && self.first => Seen::Away,
            Phase::Connecting | Phase::Down if self.last == Seen::Start => Seen::Start,
            // It is asked again each minute.
            Phase::Connecting if self.last == Seen::Refused => Seen::Refused,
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
        }
    }
}

#[cfg(test)]
mod tests {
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
            states.into_iter().chain(more).filter_map(|state| teller.line(state)).count()
        };
        // Not reached, connected, lost, refused, connected; with no home the
        // first two are the start's own.
        assert_eq!((run(true), run(false)), (5, 3));
    }
}
