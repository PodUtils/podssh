//! What ends a run whose TLS road failed and whose cleartext road then ran
//! (T-1195, T-1246). `pod-relay` gives each attempt of the cleartext road as
//! a `Tried` of `Road::Cleartext`, tried last, so `Failure::last()` is that
//! road's once it ran. The relay's answer there about the target is the
//! cause that ends the run, its last line and its code; a cleartext road
//! that did not reach the relay leaves the TLS road's failure as the cause,
//! as before that road kept its attempts.

use podssh_relay::open::{Failure, OpenError, Road, Tried};
use podssh_ws::ConnectError;

/// The cause that ended a run, and what follows from it.
#[derive(Debug, PartialEq, Eq)]
pub struct Ended {
    /// The lines to say, the cause last.
    pub lines: Vec<String>,
    /// The sysexits code of the cause.
    pub code: i32,
    /// Whether the relay answered about the target (no forwarder follows).
    pub answered: bool,
}

/// The last attempt of the cleartext road at which the relay answered the
/// upgrade with a status: it reached the relay, which refused.
fn answer(failure: &Failure) -> Option<&Tried> {
    let refused = |t: &&Tried| matches!(t.error, OpenError::Connect { error: ConnectError::Refused { .. }, .. });
    failure.attempts.iter().rev().filter(|t| t.road == Road::Cleartext).find(refused)
}

/// The error that classes a failed open, for each command's code: the
/// relay's answer on the cleartext road, else the TLS road's last failure,
/// else the last attempt. An attempt of the cleartext road that reached no
/// relay (a mint with no answer, a bound) does not class the run.
pub fn cause(failure: &Failure) -> &OpenError {
    let tls = || failure.attempts.iter().rev().find(|t| t.road == Road::Tls);
    match answer(failure).or_else(tls) {
        Some(tried) => &tried.error,
        None => failure.last(),
    }
}

/// The sysexits code of a failed open, as `podssh proxy` exits with it.
pub fn code(failure: &Failure) -> i32 {
    crate::proxy::sysexit(cause(failure))
}

/// The ending of a run that failed with `failure`, when the cleartext road
/// reached the relay and the relay refused; else `None`, and the failure's
/// own lines stand (both roads failed before the target).
pub fn of(failure: &Failure, target: &str) -> Option<Ended> {
    let error = &answer(failure)?.error;
    let tls = failure.attempts.iter().rev().find(|t| t.road == Road::Tls);
    let first = tls.and_then(|t| t.error.lines(target).into_iter().next()).unwrap_or_default();
    // A proxy's page that refused the first road's CONNECT, with no HTML (T-1274).
    let first = podssh_ws::text::pages_said(&first);
    let mut lines = vec![format!("the first road, TLS, failed ({first}); the cleartext road reached the relay")];
    lines.extend(error.lines(target));
    let code = crate::proxy::sysexit(error);
    let answered = crate::forwarder::fallback::about_the_target(error);
    Some(Ended { lines, code, answered })
}

/// What `podssh proxy` says and exits with after `failure`: the lines, the
/// code and whether the relay answered about the target.
pub fn settle(failure: &Failure, heard: &podssh_relay::open::Heard, target: &str) -> (Vec<String>, i32, bool) {
    match of(failure, target) {
        Some(e) => (e.lines, e.code, e.answered),
        None => (heard.words(failure, target), code(failure), crate::forwarder::fallback::answered(failure)),
    }
}

#[cfg(test)]
#[path = "cleartext_end_tests.rs"]
mod tests;
