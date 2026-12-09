//! A bare word that is no member of the net held, and no `Host` of
//! ssh_config, says so where its connection failed to resolve it (T-1180).
//! It cannot be refused before the connection: the word may be an alias in
//! a file this run read, or a DNS name, and then it works. The hint only
//! joins the line that already says the name did not resolve.

use super::resolve::Resolved;
use super::transport::NotReached;

/// Words of a line that says a name did not resolve: the client's own, a
/// relay's (`no address: the name does not resolve ...`) and the system's.
const UNRESOLVED: [&str; 4] = ["resolve", "no address", "name or service not known", "no such host"];

/// Whether `line` says that a name did not resolve.
fn says_unresolved(line: &str) -> bool {
    let line = line.to_ascii_lowercase();
    UNRESOLVED.iter().any(|word| line.contains(word))
}

/// `not` with the hint of `resolved` joined to its last line that says a
/// name did not resolve; any other failure stays as it was.
pub(super) fn said(resolved: &Resolved, mut not: NotReached) -> NotReached {
    if let Some(hint) = &resolved.not_a_member {
        if let Some(line) = not.lines.iter_mut().rev().find(|l| says_unresolved(l)) {
            line.push_str("; ");
            line.push_str(hint);
        }
    }
    not
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ssh::args::SshArgs;
    use crate::ssh::resolve::{self, Env};

    fn not(lines: &[&str]) -> NotReached {
        NotReached { lines: lines.iter().map(|l| l.to_string()).collect(), code: 69 }
    }

    /// One rule: the hint joins the line of an unresolved name, and no
    /// other line.
    #[test]
    fn the_hint_joins_only_a_line_that_says_the_name_did_not_resolve() {
        let env = Env { user: Some("user".into()), ..Default::default() };
        let ssh = SshArgs { destination: Some("nosuch".into()), ..SshArgs::default() };
        let mut resolved = resolve::resolve(&ssh, &env).unwrap();
        let hint = "nosuch is not a member of the net home (podssh net status lists them)";
        resolved.not_a_member = Some(hint.into());
        let relay = "refused 403 (no address: the name does not resolve on the relay's host)";
        let own = "could not resolve nosuch: no such host";
        let table: Vec<(Vec<&str>, Vec<String>)> = vec![
            (vec![own], vec![format!("{own}; {hint}")]),
            (vec![relay, "the direct road failed"], vec![format!("{relay}; {hint}"), "the direct road failed".into()]),
            (vec!["connection refused"], vec!["connection refused".into()]),
            (vec![], vec![]),
        ];
        for (lines, want) in table {
            assert_eq!(said(&resolved, not(&lines)).lines, want, "{lines:?}");
        }
        resolved.not_a_member = None;
        assert_eq!(said(&resolved, not(&[own])).lines, [own], "no hint, no change");
    }
}
