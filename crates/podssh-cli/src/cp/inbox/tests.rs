//! The command line of `cp --inbox`: one table for what is read, one for
//! what is refused, all before anything connects.

use super::*;

fn args(paths: &[&str], set: impl FnOnce(&mut CpArgs)) -> CpArgs {
    let mut a =
        CpArgs { paths: paths.iter().map(|p| p.to_string()).collect(), verb: "cp", inbox: true, ..CpArgs::default() };
    set(&mut a);
    a
}

fn read(a: &CpArgs) -> Result<Option<Request>, (i32, String)> {
    Request::of(a, false)
}

#[test]
fn each_form_is_read() {
    let file = read(&args(&["dir/shot one.png", "u@lab:"], |_| {})).unwrap().unwrap();
    assert_eq!(file.source, Source::File("dir/shot one.png".into()));
    assert_eq!((file.name.as_str(), file.session.as_str()), ("shot one.png", "default"));
    assert_eq!((file.max, file.total), (DEFAULT_MAX, DEFAULT_TOTAL));
    assert_eq!(file.remote.destination(), "u@lab");

    let stdin = read(&args(&["lab:"], |a| {
        a.stdin_name = Some("paste.png".into());
        a.session = Some("main".into());
        a.inbox_max = Some("2M".into());
        a.inbox_total = Some("1G".into());
    }))
    .unwrap()
    .unwrap();
    assert_eq!(stdin.source, Source::Stdin);
    assert_eq!(
        (stdin.name.as_str(), stdin.session.as_str(), stdin.max, stdin.total),
        ("paste.png", "main", 2 << 20, 1 << 30)
    );
}

#[test]
fn no_inbox_is_no_request_and_its_flags_alone_are_refused() {
    let plain = CpArgs { paths: vec!["a".into(), "h:b".into()], verb: "cp", ..CpArgs::default() };
    assert_eq!(read(&plain), Ok(None));
    for set in [
        (|a: &mut CpArgs| a.session = Some("x".into())) as fn(&mut CpArgs),
        |a| a.stdin_name = Some("x".into()),
        |a| a.inbox_max = Some("1".into()),
        |a| a.inbox_total = Some("1".into()),
    ] {
        let mut a = plain.clone();
        set(&mut a);
        let refusal = read(&a).unwrap_err();
        assert_eq!(refusal.0, 64);
        assert!(refusal.1.ends_with("goes with --inbox"), "{}", refusal.1);
    }
}

/// One table: each line that is a usage error (64) says what to change.
#[test]
fn each_refusal_is_a_usage_error() {
    type Set = fn(&mut CpArgs);
    let none: Set = |_| {};
    for (paths, set, says) in [
        (vec!["a"], none, "give a file and the host"),
        (vec!["a", "b", "h:"], none, "give a file and the host"),
        (vec!["a", "h:dir"], none, "name the host alone"),
        (vec!["a", "b"], none, "the host of the inbox"),
        (vec!["/"], (|a| a.stdin_name = Some("n".into())) as Set, "the host of the inbox"),
        (vec!["a", "b"], (|a| a.stdin_name = Some("n".into())) as Set, "takes the host alone"),
        (vec![".."], none, "give a file and the host"),
        (vec!["..", "h:"], none, "names no file"),
        (vec!["a", "h:"], (|a| a.moving = true) as Set, "mv has no inbox"),
        (vec!["a", "h:"], (|a| a.recursive = true) as Set, "-r does not go"),
        (vec!["a", "h:"], (|a| a.delta = true) as Set, "--delta does not go"),
        (vec!["a", "h:"], (|a| a.update = true) as Set, "-n, -u and -b"),
        (vec!["a", "h:"], (|a| a.limit = Some("5".into())) as Set, "-l does not go"),
        (vec!["a", "h:"], (|a| a.session = Some("../x".into())) as Set, "--session ../x"),
        (vec!["a", "h:"], (|a| a.session = Some(".".into())) as Set, "--session ."),
        (vec!["a", "h:"], (|a| a.inbox_max = Some("0".into())) as Set, "--inbox-max 0"),
        (vec!["a", "h:"], (|a| a.inbox_max = Some("big".into())) as Set, "--inbox-max big"),
        (vec!["a", "h:"], (|a| a.inbox_total = Some("-1".into())) as Set, "--inbox-total -1"),
    ] {
        let a = args(&paths, set);
        let refusal = read(&a).expect_err(&format!("{paths:?}"));
        assert_eq!(refusal.0, 64, "{paths:?}: {refusal:?}");
        assert!(refusal.1.contains(says), "{paths:?}: {}", refusal.1);
    }
}

/// A file is measured before anything connects: past the bound, a
/// directory and a missing file are refused with their own codes.
#[test]
fn a_file_is_checked_before_it_is_sent() {
    let dir = std::env::temp_dir().join(format!("podssh-inbox-{:016x}", rand::random::<u64>()));
    std::fs::create_dir_all(&dir).unwrap();
    let big = dir.join("big.bin");
    std::fs::write(&big, [0u8; 2048]).unwrap();
    let ask = |path: &str, max: u64| {
        let mut req = read(&args(&[path, "h:"], |_| {})).unwrap().unwrap();
        req.max = max;
        open_source(&req).map(|(_, size)| size)
    };
    let big_path = big.display().to_string();
    assert_eq!(ask(&big_path, 2048), Ok(Some(2048)));
    let past = ask(&big_path, 2047).unwrap_err();
    assert!(past.0 == 64 && past.1.contains("past --inbox-max 2047"), "{past:?}");
    let missing = ask(&dir.join("none").display().to_string(), 10).unwrap_err();
    assert_eq!(missing.0, 66, "{missing:?}");
    let not_file = ask(&dir.display().to_string(), 10).unwrap_err();
    assert!(not_file.0 == 66 && not_file.1.contains("not a file"), "{not_file:?}");
    let _ = std::fs::remove_dir_all(&dir);
}
