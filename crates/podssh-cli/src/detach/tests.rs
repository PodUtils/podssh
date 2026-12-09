use super::*;

fn words(list: &[&str]) -> Vec<OsString> {
    list.iter().map(OsString::from).collect()
}

/// The child's flag counts first only: a word of the run that happens to
/// read the same stays the run's.
#[test]
fn the_child_s_flag_is_its_first_word_alone() {
    let (child, rest) = split_child_flag(words(&[CHILD_FLAG, "ssh", "-f", "-N", "host"]));
    assert!(child);
    assert_eq!(rest, words(&["ssh", "-f", "-N", "host"]));
    let (child, rest) = split_child_flag(words(&["ssh", CHILD_FLAG]));
    assert!(!child);
    assert_eq!(rest, words(&["ssh", CHILD_FLAG]));
    assert_eq!(split_child_flag(Vec::new()), (false, Vec::new()));
}

/// A child's code is the parent's; a signal is 128 and its number.
#[cfg(unix)]
#[test]
fn the_child_s_code_or_signal_is_the_parent_s() {
    use std::os::unix::process::ExitStatusExt;
    assert_eq!(code_of(std::process::ExitStatus::from_raw(255 << 8)), 255);
    assert_eq!(code_of(std::process::ExitStatus::from_raw(0)), 0);
    assert_eq!(code_of(std::process::ExitStatus::from_raw(libc::SIGKILL)), 128 + libc::SIGKILL);
}

/// This binary can be started again: one way at least is found here.
#[test]
fn a_way_to_start_this_binary_again_is_found() {
    let found = binaries();
    assert!(!found.is_empty());
    assert!(found.iter().all(|p| p.exists()), "{found:?}");
}

/// Outside a child, the line of ready is never sent, whatever is said.
#[test]
fn a_process_that_is_no_child_sends_no_ready() {
    assert!(!is_child());
    on_line("node", "online: the relay takes this pair's sessions");
    ready("ssh");
    assert!(!is_child());
}

/// One rule for the title (T-1157): the variable, then the settings file,
/// then the default; a word that is no title falls to the next source.
#[test]
fn the_title_comes_from_the_variable_then_the_file_then_the_default() {
    use title::Choice::{Name, Off};
    let name = |s: &str| Name(s.to_string());
    let table: &[(Option<&str>, Option<&str>, title::Choice)] = &[
        (None, None, name("pod-agent")),
        (Some("worker"), Some("other"), name("worker")),
        (None, Some("other"), name("other")),
        (Some("off"), Some("other"), Off),
        (Some("OFF"), None, Off),
        (None, Some("off"), Off),
        // Not a title: a space, too long (16 bytes), empty, not ASCII.
        (Some("two words"), Some("other"), name("other")),
        (Some("sixteen-bytes-xx"), None, name("pod-agent")),
        (Some(""), None, name("pod-agent")),
        (Some("agént"), None, name("pod-agent")),
        (Some("fifteen-bytes-x"), None, name("fifteen-bytes-x")),
    ];
    for (variable, setting, want) in table {
        assert_eq!(&title::choose(*variable, *setting), want, "{variable:?} {setting:?}");
    }
    assert!(!title::DEFAULT.to_ascii_lowercase().contains("ssh"));
}

/// The title of a settings file is checked at its read, with the line.
#[test]
fn a_bad_title_in_the_settings_file_is_refused_with_its_line() {
    let ok = crate::settings::parse("Title worker\n", "f", None).unwrap();
    assert_eq!(ok.title.unwrap().text, "worker");
    let why = crate::settings::parse("Title two words\n", "f", None).unwrap_err();
    assert!(why.starts_with("f:1: Title \"two words\""), "{why}");
}

/// T-1225: the manual of `detached` names what a person sees: the title, the
/// log's name, the exit of a stopped `--restart` run and the removal of old
/// files, each in a sentence of at most 25 words.
#[test]
fn the_manual_of_detached_names_the_title_the_log_the_stop_and_the_removal() {
    let notes = crate::man::notes::for_verb("detached").join(" ");
    for says in [
        "the name that ps shows for the run: pod-agent",
        "detached/VERB-PID.log, never NAME.log",
        "A --restart run that stop ended wrote its own end, so status gives the time and the exit 0.",
        "removes the files of a run that ended more than 30 days ago",
    ] {
        assert!(notes.contains(says), "{says}");
        let sentence = notes.split(". ").find(|s| s.contains(says)).unwrap_or(says);
        assert!(sentence.split_whitespace().count() <= 25, "{sentence}");
    }
}
