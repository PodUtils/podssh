//! The tests of the notes: each name in a note exists, and a planted one is found.

use super::*;
use crate::flags::{verb_for, VERBS};
use crate::ssh::keywords;

/// The words of a note, split at spaces and at the punctuation around
/// names (but not at `-`, `_` or `=`).
fn words(note: &str) -> Vec<&str> {
    note.split(|c: char| c.is_whitespace() || "(),;:.'".contains(c)).filter(|w| !w.is_empty()).collect()
}

fn flag_exists(verb: &str, flag: &str) -> bool {
    let rows = |v: &str| verb_for(v).map(|v| v.flags).unwrap_or(&[]);
    let names = |r: &crate::flags::FlagRow| {
        let mut n = vec![format!("--{}", r.long)];
        if let Some(c) = r.short {
            n.push(format!("-{c}"));
        }
        n
    };
    // A note may also name a flag of ssh (OpenSSH's), and -tt is -t twice;
    // -KL, -KR and -KD are commands of the escape ~C (T-291), no flags.
    flag == "-tt"
        || flag == "--help"
        || flag == "--"
        || ["-KL", "-KR", "-KD"].contains(&flag)
        || rows(verb).iter().chain(rows("ssh")).any(|r| names(r).iter().any(|n| n == flag))
}

/// Flags of another program, which a note that names the program may
/// name too: the client that a note of `pipe` shows (T-483).
const OTHERS: &[(&str, &[&str])] = &[("curl", &["--unix-socket", "--proxy"])];

fn another_program_s(note: &str, flag: &str) -> bool {
    OTHERS.iter().any(|(program, flags)| note.contains(program) && flags.contains(&flag))
}

fn keyword_exists(name: &str) -> bool {
    let noted = keywords::NOTED.iter().map(|(k, _)| *k);
    let mut known = keywords::known_names().chain(keywords::IGNORED.iter().copied()).chain(noted);
    known.any(|k| k.eq_ignore_ascii_case(name))
}

fn problems() -> Vec<String> {
    let variables: Vec<&str> = super::super::facts::variables().flat_map(|(n, _)| n.iter().copied()).collect();
    let mut out = Vec::new();
    for verb in VERBS {
        for note in for_verb(verb.name) {
            out.extend(problems_in(verb.name, note, &variables));
        }
    }
    out
}

fn problems_in(verb: &str, note: &str, variables: &[&str]) -> Vec<String> {
    let mut out = Vec::new();
    let words = words(note);
    for (i, &w) in words.iter().enumerate() {
        let flag_shaped = w.starts_with('-')
            && w.len() > 1
            && w.chars().nth(1).is_some_and(|c| c.is_ascii_alphanumeric() || c == '-');
        // "podssh node --derp" names a flag of node, not of this verb.
        let named = match (i.checked_sub(2).map(|j| words[j]), i.checked_sub(1).map(|j| words[j])) {
            (Some("podssh"), Some(other)) if verb_for(other).is_some() => other,
            _ => verb,
        };
        // The first word of a detached child (T-380) follows podssh, before any verb.
        let child = w == crate::detach::CHILD_FLAG && i.checked_sub(1).map(|j| words[j]) == Some("podssh");
        if flag_shaped && !w.contains('=') && !child && !flag_exists(named, w) && !another_program_s(note, w) {
            out.push(format!("{verb}: the flag {w} does not exist"));
        }
        // A variable given a value (NAME=yes) is a variable, not a keyword.
        let variable_shaped = |s: &str| s.contains('_') && s.chars().all(|c| c.is_ascii_uppercase() || c == '_');
        // Given a value, its name may hold a digit after its first letter, as
        // PODSSH_H2 does (T-321); a bare word with one, such as an error code
        // of HTTP/2 (HTTP_1_1_REQUIRED), is no variable.
        let valued_variable = |s: &str| {
            s.contains('_')
                && s.starts_with(|c: char| c.is_ascii_uppercase())
                && s.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
        };
        if let Some((name, _)) = w.split_once('=') {
            if valued_variable(name) {
                if !variables.contains(&name) {
                    out.push(format!("{verb}: the variable {name} is not in ENVIRONMENT"));
                }
            } else if name.starts_with(|c: char| c.is_ascii_uppercase()) && !keyword_exists(name) {
                out.push(format!("{verb}: the keyword {name} does not exist"));
            }
        }
        if variable_shaped(w) && !variables.contains(&w) {
            out.push(format!("{verb}: the variable {w} is not in ENVIRONMENT"));
        }
    }
    out
}

/// The note of what podssh reads from the terminal names each escape of
/// the code, and no other (T-130): `~` and a key, with `~~`.
#[test]
fn the_terminal_note_names_each_escape() {
    let note = for_verb("ssh").iter().find(|n| n.contains("passes unchanged")).expect("the terminal's note");
    let named: std::collections::BTreeSet<char> = note
        .as_bytes()
        .windows(2)
        .filter(|w| w[0] == b'~' && w[1].is_ascii_graphic() && !b",;)".contains(&w[1]))
        .map(|w| w[1] as char)
        .collect();
    let mut escapes: std::collections::BTreeSet<char> =
        podssh_ssh::escape::ESCAPES.iter().map(|(key, ..)| *key as char).collect();
    escapes.insert('~');
    assert_eq!(named, escapes, "the note: {note}");
}

/// The note about -R says that the server listens (T-035), and neither
/// borrows the cause of -L and -D nor offers -W.
#[test]
fn the_note_about_r_says_that_the_server_listens() {
    // The flag -R, not a word that holds it (Bypass-Tunnel-Reminder).
    let names_r = |s: &str| {
        s.match_indices("-R").any(|(at, _)| {
            let before = s[..at].chars().next_back().is_some_and(|c| c.is_alphanumeric());
            let after = s[at + 2..].chars().next().is_some_and(|c| c.is_alphanumeric());
            !before && !after
        })
    };
    let sentences: Vec<&str> = for_verb("ssh").iter().flat_map(|n| n.split(". ")).filter(|s| names_r(s)).collect();
    assert!(!sentences.is_empty(), "{sentences:#?}");
    assert!(sentences[0].contains("asks the server to listen"), "{}", sentences[0]);
    for sentence in sentences {
        for word in ["never", "local listener", "-W", "not implemented"] {
            assert!(!sentence.contains(word), "{word}: {sentence}");
        }
    }
}

/// What the report of 2026-11-02 found by trial is in the notes (T-512): the
/// version line, the side file of a broken copy, the direct road of a
/// ProxyCommand, and a job's ID and the 75 of its fetch.
#[test]
fn the_notes_say_what_users_found_by_trial() {
    let has = |verb: &str, text: &str| for_verb(verb).iter().any(|n| n.contains(text));
    for (verb, text) in [
        ("ssh", "The version line that podssh sends is SSH-2.0-podssh_VERSION"),
        ("ssh", "podssh does not send OpenSSH's line"),
        ("cp", "a private side file in the cache directories, podssh-cp-*.resume (see FILES)"),
        ("proxy", "podssh proxy has no direct road"),
        ("proxy", "ssh -o ProxyCommand='podssh pipe - tcp:%h:%p' user@host"),
        ("job", "prints the ID on stdout: 8 hex digits"),
        ("job", "A job that is queued or running is not fetched"),
    ] {
        assert!(has(verb, text), "the notes of {verb} lack: {text}");
    }
}

/// What the third black-box pass looked for and did not find (T-868): an
/// unmeasured size under podssh ssh --policy, and PODSSH_RELAY beside a
/// node.
#[test]
fn the_manual_says_what_the_third_pass_looked_for() {
    let has = |verb: &str, text: &str| for_verb(verb).iter().any(|n| n.contains(text));
    assert!(has("ssh", "only podssh health exits 69 for it"), "the policy's unmeasured size under ssh");
    let relay =
        crate::man::facts::variables().find(|(names, _)| names.contains(&"PODSSH_RELAY")).expect("PODSSH_RELAY");
    assert!(relay.1.contains("node://NAME") && relay.1.contains("(78)"), "{}", relay.1);
}

#[test]
fn each_name_in_a_note_exists() {
    let p = problems();
    assert!(p.is_empty(), "{p:#?}");
}

/// The control: a note with a dropped flag, keyword or variable fails.
#[test]
fn a_planted_name_is_found() {
    let variables = ["SSH_ASKPASS"];
    let p = problems_in("ssh", "use --no-such-flag, -o NoSuchKeyword=yes, NO_SUCH_VAR and NO_SUCH_SET=yes", &variables);
    assert_eq!(p.len(), 4, "{p:#?}");
    assert!(problems_in("ssh", "use -W HOST:PORT, BatchMode=yes, SSH_ASKPASS=x and SSH_ASKPASS", &variables).is_empty());
    // Another verb's flag counts only after "podssh VERB", and as that verb's.
    assert!(problems_in("ssh", "see podssh node --derp", &variables).is_empty());
    assert_eq!(problems_in("ssh", "see --derp", &variables).len(), 1);
    assert_eq!(problems_in("ssh", "see podssh node --no-such-flag", &variables).len(), 1);
    // A detached child's first word, after podssh alone (T-380).
    assert!(problems_in("ssh", "as podssh --detach-child ssh", &variables).is_empty());
    assert_eq!(problems_in("ssh", "as --detach-child", &variables).len(), 1);
    // Another program's flag only in a note that names the program.
    assert!(problems_in("pipe", "curl's --unix-socket goes past its --proxy", &variables).is_empty());
    assert_eq!(problems_in("pipe", "a client's --unix-socket", &variables).len(), 1);
}

/// The rates of serial: in the manual are those that the parser takes, each
/// of them and no other (T-917): the manual said "from 1200 to 4000000".
#[test]
fn the_manual_lists_each_rate_of_serial_that_the_parser_takes() {
    let bauds = crate::pipe::address::BAUDS;
    let note = super::super::notes_pipe::PIPE.iter().find(|n| n.starts_with("serial:PATH[,BAUD]")).expect("serial:");
    // Each number of 1200 or more in the note is a rate: the others are bits,
    // seconds and exit codes.
    let listed: Vec<u32> =
        note.split(|c: char| !c.is_ascii_digit()).filter_map(|w| w.parse().ok()).filter(|n| *n >= 1200).collect();
    for baud in bauds {
        assert!(listed.contains(baud), "the manual lists {baud}");
    }
    for n in &listed {
        assert!(bauds.contains(n), "the manual lists {n}, which the parser refuses");
    }
}

/// EXIT STATUS names each code that `podssh net` and `ping --nodes` give
/// (T-946): one row of the table for each code, and the command in it.
#[test]
fn exit_status_names_the_codes_of_net_and_ping_nodes() {
    use super::super::data::{exit_codes, Code};
    use crate::exitmap::sysexits::{EX_DATAERR, EX_NOINPUT};
    let rows = exit_codes();
    let words_of = |code: i32| {
        rows.iter().find(|(c, _)| matches!(c, Code::Value(n) if *n == code)).map(|(_, w)| w.clone()).unwrap_or_default()
    };
    for (code, said) in [
        (EX_DATAERR, "podssh net: a file or a document that cannot be used"),
        (EX_DATAERR, "add of a key that another member"),
        (EX_DATAERR, "policy test: a case is false"),
        (EX_NOINPUT, "podssh net: the FILE of take, policy set"),
        (crate::doctor::EXIT_FAILED, "podssh ping --nodes: some nodes answered"),
    ] {
        assert!(words_of(code).contains(said), "{code}: {said}");
    }
}

/// EXIT STATUS names each code of podssh agent (T-969) and 74, an output
/// that could not be written (T-965): one row of the table for each code.
#[test]
fn exit_status_names_the_codes_of_agent_and_of_an_output_that_failed() {
    use super::super::data::{exit_codes, Code};
    use crate::exitmap::sysexits::{EX_CONFIG, EX_DATAERR, EX_IOERR, EX_NOINPUT, EX_NOPERM, EX_UNAVAILABLE};
    let rows = exit_codes();
    let words_of = |code: i32| {
        rows.iter().find(|(c, _)| matches!(c, Code::Value(n) if *n == code)).map(|(_, w)| w.clone()).unwrap_or_default()
    };
    for (code, said) in [
        (EX_DATAERR, "podssh agent: a key file that is no key"),
        (EX_NOINPUT, "podssh agent: a key file is missing or cannot be read"),
        (EX_UNAVAILABLE, "a locked agent refuses each"),
        (EX_IOERR, "output of a command could not be written"),
        (EX_IOERR, "podssh node --print-unit and podssh serve --print-unit"),
        (EX_IOERR, "ssh and run give it too"),
        (EX_IOERR, "health, ping, play, --help and --version"),
        (EX_NOPERM, "podssh agent: a wrong passphrase"),
        (EX_CONFIG, "podssh agent: no terminal and no SSH_ASKPASS"),
    ] {
        assert!(words_of(code).contains(said), "{code}: {said}");
    }
}

/// EXIT STATUS names each code of the second outside pass of 2026-12-04
/// (T-1130): a copy ended by a signal (130, 143), a session start of a name
/// that runs (75), an edit whose copy here went (66), and each verb whose
/// stdout refused its answer (74). One row of the table for each code.
#[test]
fn exit_status_names_the_signals_of_a_copy_and_each_answer_that_failed() {
    use super::super::data::{exit_codes, Code};
    use crate::exitmap::sysexits::{EX_IOERR, EX_NOINPUT, EX_TEMPFAIL, EX_UNAVAILABLE};
    let rows = exit_codes();
    let words_of = |code: i32| {
        rows.iter().find(|(c, _)| matches!(c, Code::Value(n) if *n == code)).map(|(_, w)| w.clone()).unwrap_or_default()
    };
    assert_eq!((crate::cp::EXIT_INTERRUPTED, crate::cp::EXIT_TERMINATED), (128 + 2, 128 + 15));
    for (code, said) in [
        (crate::cp::EXIT_INTERRUPTED, "SIGINT (Ctrl-C) ended the run. podssh cp, mv, scp and sftp"),
        (crate::cp::EXIT_TERMINATED, "SIGTERM ended the run. podssh cp, mv, scp and sftp"),
        (EX_TEMPFAIL, "podssh session start: a session of that name runs already"),
        (EX_UNAVAILABLE, "podssh session: no session of that name answers"),
        (EX_NOINPUT, "or the editor removed the copy here"),
        (EX_IOERR, "cp, mv and scp give it for the objects of --jsonl and the plan of --dry-run"),
        (EX_IOERR, "podssh each, where each host gave 0, and podssh mux exec, where the command gave 0"),
        (EX_IOERR, "podssh job start and submit and podssh session start, the line names what started"),
    ] {
        let words = words_of(code).split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(words.contains(said), "{code}: {said}: {words}");
    }
    // The codes stay in their order, the remote status last.
    let codes: Vec<i32> =
        rows.iter().filter_map(|(c, _)| if let Code::Value(n) = c { Some(*n) } else { None }).collect();
    assert!(codes.windows(2).all(|w| w[0] < w[1]), "{codes:?}");
}

#[test]
fn copy_documents_implicit_mux_selection() {
    let notes = for_verb("cp").join(" ");
    for word in ["PODSSH_MUX_HOME", "ControlPath", "8 MiB", "-F"] {
        assert!(notes.contains(word), "{word}");
    }
}
