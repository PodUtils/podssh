//! The unit tests of `podssh mux` (T-1082): the command line through the
//! real parser, one table, each row what it asks for or why it is refused
//! (64), and the command line of the master on Unix.

use super::took::runs_already;
use super::*;
use crate::tree::{parse, Parsed};

fn args(words: &[&str]) -> MuxArgs {
    let mut argv = vec!["mux"];
    argv.extend_from_slice(words);
    match parse(argv) {
        Parsed::Mux(args) => *args,
        other => panic!("{words:?}: {other:?}"),
    }
}

/// What `words` ask for and the host, or the refusal's words.
fn asked(words: &[&str]) -> Result<(Ask, Option<String>), String> {
    let mut args = args(words);
    match check(&mut args) {
        Ok(ask) => Ok((ask, args.ssh.destination)),
        Err(r) => {
            assert_eq!(r.code, 64, "{words:?}: {}", r.message);
            Err(r.message)
        }
    }
}

#[test]
fn the_command_line_says_what_it_asks_for() {
    let host = Some("user@h".to_string());
    let local = |s: &str| Spec::Local(s.into());
    #[rustfmt::skip]
    let rows: &[(&[&str], Ask)] = &[
        (&["start", "user@h"], Ask::Start),
        (&["start", "-p", "2222", "--direct", "-L", "8080:db:5432", "user@h"], Ask::Start),
        (&["start", "--control-persist", "10m", "user@h"], Ask::Start),
        (&["start", "user@h", "-v"], Ask::Start),
        (&["exec", "user@h", "uname", "-a"], Ask::Exec("uname -a".into())),
        (&["exec", "-n", "user@h", "true"], Ask::Exec("true".into())),
        (&["exec", "user@h"], Ask::Shell),
        (&["exec", "-tt", "-e", "none", "user@h", "top"], Ask::Exec("top".into())),
        (&["exec", "user@h", "sh", "-c", "echo hi"], Ask::Exec("sh -c echo hi".into())),
        (&["forward", "add", "-L", "8080:db:5432", "user@h"], Ask::Forward { add: true, spec: local("8080:db:5432") }),
        (&["forward", "rm", "-L", "8080:db:5432", "user@h"], Ask::Forward { add: false, spec: local("8080:db:5432") }),
        (&["forward", "add", "-D", "1080", "user@h"], Ask::Forward { add: true, spec: Spec::Dynamic("1080".into()) }),
        // As for start, a flag after the host is still a flag: a forward has no command.
        (&["forward", "rm", "user@h", "-L", "1:a:2"], Ask::Forward { add: false, spec: local("1:a:2") }),
        (&["check", "user@h"], Ask::Check),
        (&["stop", "-q", "user@h"], Ask::Stop),
    ];
    for (words, ask) in rows {
        assert_eq!(asked(words), Ok((ask.clone(), host.clone())), "{words:?}");
    }
    assert_eq!(asked(&["list"]), Ok((Ask::List, None)));
}

/// Each refusal names what is wrong, before anything runs.
#[test]
fn a_bad_command_line_is_refused_with_its_reason() {
    #[rustfmt::skip]
    let rows: &[(&[&str], &str)] = &[
        (&[], "give a subcommand"),
        (&["shell", "h"], "no subcommand \"shell\""),
        (&["start"], "give the host"),
        (&["start", "h", "ls"], "takes the host alone"),
        (&["exec", "h", ""], "the command is empty"),
        (&["exec", "-e", "ab", "h"], "-e ab: expected"),
        (&["start", "-t", "h"], "-t is for exec"),
        (&["ssh-config", "--allow-proxy-command", "h"], "--allow-proxy-command is for start"),
        (&["connect", "--start", "--allow-proxy-command", "h"], "--allow-proxy-command is for start"),
        (&["check", "-T", "h"], "-T is for exec"),
        (&["stop", "--record", "f", "h"], "--record is for exec"),
        (&["exec"], "give the host"),
        (&["list", "h"], "list takes no host"),
        (&["forward", "h", "-L", "1:a:2"], "forward takes add or rm"),
        (&["forward", "add", "h"], "one forward"),
        (&["forward", "add", "-L", "1:a:2", "-D", "3", "h"], "one forward"),
        (&["forward", "add", "-L", "nonsense", "h"], "-L"),
        (&["forward", "add", "-R", "nonsense", "h"], "-R nonsense"),
        (&["forward", "add", "-R", "1:a:2", "-L", "1:a:2", "h"], "one forward"),
        (&["check", "-R", "1:a:2", "h"], "is for start and forward"),
        (&["forward", "list"], "give the host alone"),
        (&["forward", "add", "-L", "1:a:2"], "give the host"),
        (&["forward", "rm", "h", "1:a:2"], "nothing after"),
        (&["exec", "-p", "22", "h", "true"], "a connection flag is for start"),
        (&["check", "--direct", "h"], "a connection flag is for start"),
        (&["exec", "-L", "1:a:2", "h", "true"], "-L and -D is for start and forward"),
        (&["start", "-n", "h"], "-n is for exec"),
        (&["stop", "--control-persist", "1m", "h"], "--control-persist is for start"),
        (&["start", "--control-persist", "soon", "h"], "--control-persist soon"),
    ];
    for (words, said) in rows {
        let why = asked(words).expect_err(&format!("{words:?}"));
        assert!(why.contains(said), "{words:?}: {why}");
    }
}

/// The master of `start` on Unix is `podssh ssh -f -M -N -S PATH` with the
/// connection flags given, and its ControlPersist first, so that it wins.
#[cfg(unix)]
#[test]
fn the_master_is_podssh_ssh_with_its_socket() {
    let mut given = args(&["start", "-p", "2222", "-o", "ControlPersist=no", "user@h"]);
    check(&mut given).unwrap();
    let path = std::path::Path::new("/run/x/mux/50%.sock");
    let ssh = unix::master_args(&given, path, "600");
    assert_eq!(ssh.destination.as_deref(), Some("user@h"));
    assert_eq!(ssh.port.as_deref(), Some("2222"));
    assert_eq!((ssh.control_master, ssh.no_command, ssh.detach), (1, true, true));
    assert_eq!(ssh.control_path.as_deref(), Some("/run/x/mux/50%%.sock"));
    assert_eq!(ssh.options.first().map(String::as_str), Some("ControlPersist=600"));
    assert!(ssh.command.is_empty());
}

/// The node's flags are taken by `start`, and by `ssh-config` for a start, as
/// the other connection flags are (T-1156): `exec`, `check` and `stop` refuse each.
#[test]
fn the_node_flags_are_for_start_alone() {
    #[rustfmt::skip]
    let flags: [&[&str]; 5] =
        [&["--pair-file", "p"], &["--client-key", "k"], &["--node-key", "n"], &["--no-e2e"], &["--no-resume"]];
    for flag in flags {
        for sub in ["check", "stop"] {
            let mut words = vec![sub];
            words.extend_from_slice(flag);
            words.push("user@h");
            let refused = asked(&words).unwrap_err();
            assert_eq!(refused, "a connection flag is for start and ssh-config", "{words:?}");
        }
        let mut words = vec!["start"];
        words.extend_from_slice(flag);
        words.push("user@h");
        assert_eq!(asked(&words).map(|(ask, _)| ask), Ok(Ask::Start), "{words:?}");
    }
}

/// A `start` that finds its mux running names each forward and flag that
/// the mux did not take, and `forward add` where a forward was given
/// (T-1114); with none given, the line says only that it runs.
#[test]
fn a_start_against_a_running_mux_names_what_it_did_not_take() {
    #[rustfmt::skip]
    let rows: &[(&[&str], &[&str], bool)] = &[
        (&["start", "user@h"], &[], false),
        (&["start", "-v", "user@h"], &[], false),
        (&["start", "-L", "8080:db:5432", "-D", "1080", "user@h"], &["-L 8080:db:5432", "-D 1080"], true),
        (&["start", "--control-persist", "10m", "user@h"], &["--control-persist 10m"], false),
        (&["start", "-p", "2222", "user@h"], &["-p 2222"], false),
        (&["start", "--direct", "-D", "1080", "user@h"], &["-D 1080", "the connection flags"], true),
        (&["start", "--pair-file", "op.json", "--no-e2e", "user@h"], &["--pair-file op.json", "--no-e2e"], false),
    ];
    for (words, named, forward) in rows {
        let mut given = args(words);
        check(&mut given).unwrap();
        let line = runs_already(&given, 42, None);
        assert!(line.starts_with("podssh mux: the mux of user@h runs already (pid 42)"), "{words:?}: {line}");
        assert_eq!(line.contains("took none of"), !named.is_empty(), "{words:?}: {line}");
        for name in *named {
            assert!(line.contains(name), "{words:?}: {line}");
        }
        assert_eq!(line.contains("podssh mux forward add -L SPEC user@h"), *forward, "{words:?}: {line}");
        assert!(!line.contains('\n'), "{words:?}: one line");
    }
}

/// A `-p` that differs from the running mux's port says which port the mux
/// serves; the same port is no news (T-1225).
#[test]
fn a_start_for_another_port_says_which_port_runs() {
    // The words, the flags line of the running mux, what the line says, and
    // whether it names `-p 22002` as not taken.
    type Row<'a> = (&'a [&'a str], Option<&'a str>, Option<&'a str>, bool);
    #[rustfmt::skip]
    let rows: &[Row] = &[
        (&["start", "-p", "22002", "user@h"], Some("-p 22001\n"), Some("it runs for port 22001, not for port 22002"), true),
        (&["start", "-p", "22002", "user@h"], Some("--no-e2e\n"), Some("it runs for the port of its own start, not for port 22002"), true),
        (&["start", "-p", "22002", "user@h"], None, Some("it runs for the port of its own start, not for port 22002"), true),
        (&["start", "-p", "22001", "user@h"], Some("-p 22001\n"), None, false),
        (&["start", "user@h"], Some("-p 22001\n"), None, false),
    ];
    for (words, ran, says, named) in rows {
        let mut given = args(words);
        check(&mut given).unwrap();
        let line = runs_already(&given, 42, *ran);
        assert_eq!(line.contains("took none of -p 22002"), *named, "{words:?}: {line}");
        match says {
            Some(text) => assert!(line.contains(text), "{words:?}: {line}"),
            None => assert!(!line.contains("it runs for"), "{words:?}: {line}"),
        }
    }
}
