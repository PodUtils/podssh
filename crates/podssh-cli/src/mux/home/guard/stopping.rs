//! The stop of processes by whoever asks for it.

use super::*;
use crate::mux::home::{lifetime, process};

/// Ask each of `units` to stop, all at once, and wait until each process has
/// ended, not only let go of its name; the ones that are left. `reap` is
/// called while it waits.
pub async fn stop_all(home: &Home, units: &[Option<String>], mut reap: impl FnMut() -> usize) -> Vec<String> {
    let request = wire::request("stop", Value::Null);
    let who = |unit: &'_ Unit| -> bool { home.held(Who::of(unit.as_deref())) };
    let held = units.iter().filter(|unit| who(unit));
    let mut left: Vec<(Unit, Value)> =
        held.map(|unit| (unit.clone(), home.read_record(Who::of(unit.as_deref())).unwrap_or(Value::Null))).collect();
    let asks = left.iter().map(|(unit, _)| wire::ask(home, Who::of(unit.as_deref()), &request, Duration::from_secs(2)));
    let _ = futures_util::future::join_all(asks).await;
    let (until, mut forced) = (Instant::now() + STOPS, false);
    loop {
        reap();
        left.retain(|(unit, record)| who(unit) || process::lives(record));
        if left.is_empty() || (forced && Instant::now() > until + Duration::from_secs(2)) {
            return left.iter().map(|(unit, _)| shown(unit)).collect();
        }
        if !forced && Instant::now() > until {
            forced = true;
            for (_, record) in &left {
                process::end_recorded(record);
            }
        }
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
}

impl Guard {
    /// The end of the home by itself: each process said that it takes nothing
    /// any more, and gives its name up. This process stays for its
    /// children, whose commands still run, and has no name either: a `start`
    /// that comes now has a guard of its own.
    pub(super) async fn ends_by_itself(&mut self, why: &str, turn: FileLock) {
        self.log.say(&format!("the home ends: {why}"));
        if let Err(e) = lifetime::mark(&self.home) {
            self.log.say(&format!("no mark says that it ended, so the next command starts it: {}", place::said(&e)));
        }
        drop(turn);
        let until = Instant::now() + STOPS;
        while !self.running().is_empty() && Instant::now() < until {
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
        // One that hangs did not hear it.
        let left = stop_all(&self.home, &self.running(), || self.kids.reap().len()).await;
        if !left.is_empty() {
            self.log.say(&format!("did not end: {}", left.join(", ")));
        }
        let _record = super::super::status::Retiring::keep(&self.home, None);
        self.lock = None;
        self.reap_until_none().await;
    }
}
