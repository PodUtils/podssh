//! The node's flags that a mux took at its start (T-1156): `start` keeps
//! them beside the socket (`KEY.flags`, Unix), `check -v` and `exec -v` say
//! them, and a later `start` that finds the mux running names those that it
//! gave and the mux did not take. A key's value is never kept or shown: a
//! file's path is no secret, a key's words are left out.

use crate::ssh::args::SshArgs;

/// The node's flags in `ssh`, as words: a file's flag with its path, a
/// key's flag alone. `-p` goes with them (T-1225): it names the one thing
/// that a second start for another port would change.
pub fn words(ssh: &SshArgs) -> Vec<String> {
    let mut words = Vec::new();
    if let Some(port) = &ssh.port {
        words.push(format!("-p {port}"));
    }
    if let Some(file) = &ssh.pair_file {
        words.push(format!("--pair-file {file}"));
    }
    if let Some(file) = &ssh.client_key {
        words.push(format!("--client-key {file}"));
    }
    if ssh.node_key.is_some() {
        words.push("--node-key".into());
    }
    if ssh.no_e2e {
        words.push("--no-e2e".into());
    }
    if ssh.no_resume {
        words.push("--no-resume".into());
    }
    words
}

/// `ssh` with the node's flags unset: what is left is the other connection
/// flags.
pub fn clear(ssh: &mut SshArgs) {
    ssh.port = None;
    ssh.pair_file = None;
    ssh.client_key = None;
    ssh.node_key = None;
    ssh.no_e2e = false;
    ssh.no_resume = false;
}

/// The one line that `KEY.flags` holds for `ssh`: the words with a tab
/// between; none when no node's flag was given.
#[cfg(unix)]
pub fn record(ssh: &SshArgs) -> Option<String> {
    let words = words(ssh);
    (!words.is_empty()).then(|| format!("{}\n", words.join("\t")))
}

/// The port that a flags line holds (`-p PORT`), when it holds one.
pub fn port_of(text: &str) -> Option<&str> {
    text.trim_end().split('\t').find_map(|word| word.strip_prefix("-p "))
}

/// The words of a `KEY.flags` file, for one line on stderr: a file that is
/// not one line of printable text names nothing.
#[cfg(unix)]
pub fn shown(text: &str) -> Option<String> {
    let line = text.strip_suffix('\n').unwrap_or(text);
    let fits = !line.is_empty() && !line.contains('\n') && !line.chars().any(|c| c.is_control() && c != '\t');
    fits.then(|| line.split('\t').collect::<Vec<_>>().join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree::{parse, Parsed};

    fn given(words: &[&str]) -> SshArgs {
        let mut argv = vec!["mux", "start"];
        argv.extend_from_slice(words);
        argv.push("node://lab");
        match parse(argv) {
            Parsed::Mux(args) => args.ssh,
            other => panic!("{words:?}: {other:?}"),
        }
    }

    /// One table: the parser takes each node flag after `mux start`, and
    /// `words` and `clear` agree on what a node flag is.
    #[test]
    fn the_node_flags_are_read_named_and_cleared_together() {
        #[rustfmt::skip]
        let rows: &[(&[&str], &[&str])] = &[
            (&[], &[]),
            (&["--pair-file", "op.json"], &["--pair-file op.json"]),
            (&["-p", "22002"], &["-p 22002"]),
            (&["--client-key", "c.key", "--no-e2e"], &["--client-key c.key", "--no-e2e"]),
            (&["--node-key", "SHA256:abc", "--no-resume"], &["--node-key", "--no-resume"]),
            (&["--pair-file", "p", "--client-key", "k", "--node-key", "n", "--no-e2e", "--no-resume"],
             &["--pair-file p", "--client-key k", "--node-key", "--no-e2e", "--no-resume"]),
        ];
        for (flags, named) in rows {
            let mut ssh = given(flags);
            assert_eq!(words(&ssh), *named, "{flags:?}");
            assert!(!words(&ssh).iter().any(|w| w.contains("SHA256")), "a key's words stay out");
            clear(&mut ssh);
            assert!(words(&ssh).is_empty(), "{flags:?}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_flags_file_is_one_printable_line_or_nothing() {
        let ssh = given(&["--pair-file", "op.json", "--no-e2e"]);
        let text = record(&ssh).unwrap();
        assert_eq!(shown(&text).as_deref(), Some("--pair-file op.json --no-e2e"));
        assert_eq!(record(&given(&[])), None);
        let text = record(&given(&["-p", "22001", "--no-e2e"])).unwrap();
        assert_eq!(port_of(&text), Some("22001"));
        assert_eq!(port_of("--no-e2e\n"), None);
        for bad in ["", "\n", "a\nb\n", "a\u{1b}b"] {
            assert_eq!(shown(bad), None, "{bad:?}");
        }
    }
}
