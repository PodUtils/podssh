//! One road of `verify-access`, checked, and its row: the road reached as
//! the copies and `ping` reach a host (`crate::ssh::node_roads::reach_any`,
//! with the road's cause claimed, T-824), the SSH login on it
//! (`podssh_ssh::run::connect_hops`, under which the end-to-end channel
//! checks the node's key, `crate::e2e_peer`), and `true` as `ping
//! --connect-runs` runs it. Each step's time is from the road's start; a
//! failure keeps one true line and its code.

use std::sync::Arc;
use std::time::{Duration, Instant};

use podssh_ssh::run::HopError;
use podssh_ssh::Log;

use super::roads::Listed;
use crate::exitmap::sysexits::{EX_CONFIG, EX_NOPERM, EX_UNAVAILABLE, EX_USAGE};
use crate::ssh::resolve::Resolved;

/// A step of a road's check, in its order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Step {
    /// The road's link to the far end, and the layer above it where it runs one.
    Reach,
    /// The end-to-end channel: the node's key, checked.
    Channel,
    /// The SSH handshake, the host key and the login.
    Login,
    /// `true`, to its exit status.
    Exec,
}

impl Step {
    pub(super) const ALL: [Step; 4] = [Step::Reach, Step::Channel, Step::Login, Step::Exec];

    /// The step's word in the row.
    pub(super) fn word(self) -> &'static str {
        match self {
            Step::Reach => "reach",
            Step::Channel => "channel",
            Step::Login => "login",
            Step::Exec => "exec",
        }
    }
}

/// One road's row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Row {
    pub id: String,
    pub name: String,
    /// Its failure fails the run: a road that starts with the race, or one
    /// that `--road` named.
    pub required: bool,
    /// The road was tried; a fallback that nobody named is listed alone.
    pub checked: bool,
    /// The step that the check reached last: passed, or the one that failed.
    pub step: Option<Step>,
    /// Each step passed, with its time from the road's start.
    pub passed: Vec<(Step, Duration)>,
    /// The node's key, as its fingerprint, where a channel ran.
    pub peer: Option<String>,
    /// The way that SSH let the user in: `publickey`, `none`.
    pub method: Option<&'static str>,
    pub error: Option<String>,
    /// 0, or the code of the failure.
    pub code: i32,
}

impl Row {
    /// The row of `road`, not tried yet.
    pub(super) fn listed(road: &Listed, required: bool) -> Row {
        Row {
            id: road.id.clone(),
            name: road.name.clone(),
            required,
            checked: false,
            step: None,
            passed: Vec::new(),
            peer: None,
            method: None,
            error: None,
            code: 0,
        }
    }

    /// Whether the road was tried and each step passed.
    pub(super) fn ok(&self) -> bool {
        self.checked && self.error.is_none()
    }

    /// The road failed at its step, with `code` and the one line `why`.
    pub(super) fn fail(&mut self, code: i32, why: String) {
        self.code = code;
        // A refusal of SSH can come in two lines (the denial, then why no
        // key was offered): the row keeps one.
        self.error = Some(podssh_ws::text::one_line(&why));
    }

    fn pass(&mut self, step: Step, at: Duration) {
        self.passed.push((step, at));
    }

    /// The time of `step` from the road's start, when it passed.
    pub(super) fn at(&self, step: Step) -> Option<Duration> {
        self.passed.iter().find(|(passed, _)| *passed == step).map(|(_, at)| *at)
    }
}

/// Check the road that `resolved` takes alone, from `started`; the row
/// says how far it came.
pub(super) async fn run(resolved: &Resolved, row: &mut Row, started: Instant, log: &Arc<Log>) {
    row.checked = true;
    row.step = Some(Step::Reach);
    crate::e2e_peer::clear();
    let reached = crate::layer_told::claimed(crate::ssh::node_roads::reach_any(resolved, log)).await;
    let reached = match reached {
        Ok(reached) => reached,
        Err(not) => {
            // The road said its cause in `not`: the next road claims its own.
            let _ = podssh_ssh::outcome::release_road_cause();
            let _ = crate::layer_told::take();
            let why = match not.lines.is_empty() {
                true => "not reached; each try is said on stderr".to_string(),
                false => not.lines.join("; "),
            };
            return row.fail(unreached(not.code), why);
        }
    };
    row.pass(Step::Reach, started.elapsed());
    row.step = Some(Step::Login);
    let opts = crate::ssh::window::on(&resolved.options, crate::ssh::window::road(&resolved.transport, &reached));
    let logged_in = podssh_ssh::run::connect_hops(reached.stream, &opts, log).await;
    // The channel checked the node's key under the login, before SSH's
    // first bytes went through it.
    if let Some((key, at)) = crate::e2e_peer::key() {
        row.peer = Some(key);
        row.pass(Step::Channel, at.saturating_duration_since(started));
    }
    let handles = match logged_in {
        Ok(handles) => handles,
        Err(e) => {
            // The road's end, with the channel's word of it.
            crate::ssh::transport::settle(reached.layer).await;
            if let Some((code, line)) = crate::e2e_peer::failed() {
                let _ = podssh_ssh::outcome::release_road_cause();
                let _ = crate::layer_told::take();
                row.step = Some(Step::Channel);
                return row.fail(code, line);
            }
            let code = login_code(&e);
            return row.fail(code, crate::layer_told::failed(podssh_ws::text::said(&e), log));
        }
    };
    crate::layer_told::release(log);
    row.pass(Step::Login, started.elapsed());
    row.method = podssh_ssh::outcome::record().facts.method;
    row.step = Some(Step::Exec);
    let answered = match handles.last() {
        Some(handle) => crate::ping::cold::first_command(handle).await,
        None => Err((EX_UNAVAILABLE, "no connection to the destination".to_string())),
    };
    podssh_ssh::run::disconnect_all(&handles).await;
    drop(handles);
    crate::ssh::transport::settle(reached.layer).await;
    match answered {
        Ok(at) => row.pass(Step::Exec, at.saturating_duration_since(started)),
        // A host that runs no command, or whose `true` fails, lets nobody work.
        Err((_, why)) => row.fail(EX_UNAVAILABLE, why),
    }
}

/// The code of a road not reached: a target that the road cannot carry, a
/// refusal of a key or a setting keeps its own; any other is out of reach.
fn unreached(code: i32) -> i32 {
    match code {
        EX_USAGE | EX_NOPERM | EX_CONFIG => code,
        _ => EX_UNAVAILABLE,
    }
}

/// The code of a login that failed: a host key or a login refused is 77,
/// a policy that ended it a setting (78), any other no connection (69).
fn login_code(e: &HopError) -> i32 {
    match e {
        HopError::HostKey(_) | HopError::Auth(_) => EX_NOPERM,
        HopError::Policy(_) => EX_CONFIG,
        HopError::Unreachable(_) | HopError::Forward(_) => EX_UNAVAILABLE,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each class of failure has its code, from one table: the road's own
    /// refusals keep theirs, a login's are 77, 78 or 69.
    #[test]
    fn each_failure_has_its_code() {
        let roads = [(EX_USAGE, EX_USAGE), (EX_NOPERM, EX_NOPERM), (EX_CONFIG, EX_CONFIG), (255, 69), (70, 69)];
        for (given, want) in roads {
            assert_eq!(unreached(given), want, "{given}");
        }
        let cases = [
            (HopError::HostKey("changed".into()), EX_NOPERM),
            (HopError::Auth("Permission denied".into()), EX_NOPERM),
            (HopError::Policy("refused".into()), EX_CONFIG),
            (HopError::Unreachable("closed".into()), EX_UNAVAILABLE),
            (HopError::Forward("refused".into()), EX_UNAVAILABLE),
        ];
        for (e, want) in cases {
            assert_eq!(login_code(&e), want, "{e}");
        }
    }

    /// A row passes only when it was tried and nothing failed; each step's
    /// time is found by its step.
    #[test]
    fn a_row_says_how_far_its_road_came() {
        let road = Listed { id: "pair".into(), name: "the pair's road".into(), fallback: false, read: None };
        let mut row = Row::listed(&road, true);
        assert!(!row.ok(), "a road not tried has not passed");
        row.checked = true;
        row.pass(Step::Reach, Duration::from_millis(12));
        assert!(row.ok());
        assert_eq!(row.at(Step::Reach), Some(Duration::from_millis(12)));
        assert_eq!(row.at(Step::Exec), None);
        row.fail(EX_NOPERM, "Permission denied".into());
        assert!(!row.ok());
        assert_eq!((row.code, row.error.as_deref()), (EX_NOPERM, Some("Permission denied")));
        assert_eq!(Step::ALL.map(Step::word), ["reach", "channel", "login", "exec"]);
    }
}
