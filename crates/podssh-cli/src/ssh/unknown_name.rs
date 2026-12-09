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
/// name did not resolve; any other failure stays as it was. With `-J` the
/// dial that failed is the first hop's, and a "could not connect to" line
/// says so, as it would else name a host that the user did not ask for.
pub(super) fn said(resolved: &Resolved, mut not: NotReached) -> NotReached {
    let lines = std::mem::take(&mut not.lines);
    not.lines = lines.into_iter().map(|line| jump_named(&resolved.options.jump, line)).collect();
    if let Some(hint) = &resolved.not_a_member {
        if let Some(line) = not.lines.iter_mut().rev().find(|l| says_unresolved(l)) {
            line.push_str("; ");
            line.push_str(hint);
        }
    }
    not
}

/// `line` with "the jump host" named, where `jump` is not empty and the line
/// is a failed dial's: that dial is the first hop's.
pub(super) fn jump_named<T>(jump: &[T], line: String) -> String {
    const LEAD: &str = "could not connect to ";
    match line.strip_prefix(LEAD) {
        Some(rest) if !jump.is_empty() => format!("{LEAD}the jump host {rest}"),
        _ => line,
    }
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

    /// With `-J` a failed dial is the first hop's, and the line names it so.
    #[test]
    fn a_failed_dial_names_the_jump_host_when_there_is_one() {
        let env = Env { user: Some("user".into()), ..Default::default() };
        let line = "could not connect to 127.0.0.1:1: Connection refused";
        let direct = SshArgs { destination: Some("inner.example".into()), ..SshArgs::default() };
        let resolved = resolve::resolve(&direct, &env).unwrap();
        assert_eq!(said(&resolved, not(&[line])).lines, [line], "no -J: the destination's own dial");
        let jumped = SshArgs {
            destination: Some("inner.example".into()),
            jump: Some("root@127.0.0.1:1".into()),
            ..SshArgs::default()
        };
        let resolved = resolve::resolve(&jumped, &env).unwrap();
        assert_eq!(
            said(&resolved, not(&[line, "other"])).lines,
            ["could not connect to the jump host 127.0.0.1:1: Connection refused", "other"]
        );
    }
}
