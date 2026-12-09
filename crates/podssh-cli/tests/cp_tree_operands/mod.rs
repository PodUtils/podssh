//! The second outside pass of 2026-12-04 on the operands and the flags of
//! the copies (T-1128), a module of `cp_tree`, whose server (OpenSSH's
//! `sftp-server` behind the test's SSH server) and helpers it takes:
//! `host:` as a source is the login directory; `--dry-run` plans a single
//! file with or without `-r`; a directory between two servers, or within
//! one, is refused in one true line; the login directory never moves.

use std::path::Path;

use super::{cp, podssh_in, scratch, server};
// The macro `need_server!` names it.
use crate::ssh_harness;

/// Each name in `dir`, sorted.
fn names(dir: &Path) -> Vec<String> {
    let mut all: Vec<String> =
        std::fs::read_dir(dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    all.sort();
    all
}

#[test]
fn a_dry_run_of_one_file_needs_no_r() {
    need_server!();
    let home = scratch("dry-no-r");
    let (_runtime, port) = server(&home);
    std::fs::create_dir_all(home.join("src")).unwrap();
    std::fs::create_dir_all(home.join("dd")).unwrap();
    std::fs::write(home.join("src/f"), b"new").unwrap();
    std::fs::write(home.join("dd/f"), b"old").unwrap();
    // One table: the same plan with -r and without it, for cp and mv, and
    // nothing written, moved or removed.
    for r in [&[][..], &["-r"][..]] {
        let up = [r, &["--dry-run", "-b", "src/f", "u@127.0.0.1:dd/f"][..]].concat();
        let (rc, out, err) = cp(&home, port, &up);
        assert_eq!(rc, 0, "{r:?}: {err}");
        assert!(out.lines().any(|l| l == "backup dd/f -> dd/f~"), "{r:?}: {out}");
        assert!(out.lines().any(|l| l.starts_with("copy ") && l.ends_with(" -> dd/f")), "{r:?}: {out}");
        assert_eq!(std::fs::read(home.join("dd/f")).unwrap(), b"old", "{r:?}: the destination stays");
        assert_eq!(names(&home.join("dd")), ["f"], "{r:?}: no backup and no temporary file");
        let down = [r, &["--dry-run", "u@127.0.0.1:dd/f", "src/g"][..]].concat();
        let (rc, out, err) = cp(&home, port, &down);
        assert_eq!(rc, 0, "{r:?}: {err}");
        assert!(out.lines().any(|l| l.starts_with("copy dd/f -> ")), "{r:?}: {out}");
        assert!(!home.join("src/g").exists(), "{r:?}: nothing came down");
        let moved = [&["mv"][..], r, &["--dry-run", "src/f", "u@127.0.0.1:dd/moved"][..]].concat();
        let (rc, out, err) = podssh_in(&home, port, &moved);
        assert_eq!(rc, 0, "{r:?}: {err}");
        assert!(out.lines().any(|l| l.starts_with("delete ")), "{r:?}: {out}");
        assert!(home.join("src/f").exists() && !home.join("dd/moved").exists(), "{r:?}: {err}");
    }
    // A directory without -r fails as its copy would, and plans nothing.
    let (rc, out, err) = cp(&home, port, &["--dry-run", "src", "u@127.0.0.1:dd"]);
    assert_eq!(rc, 66, "{err}");
    assert!(err.contains("src: a directory; -r copies it"), "{err}");
    assert!(out.is_empty(), "{out}");
}

#[test]
fn an_empty_path_as_a_source_is_the_login_directory() {
    need_server!();
    let home = scratch("login-src");
    let (_runtime, port) = server(&home);
    std::fs::create_dir_all(home.join("src")).unwrap();
    std::fs::write(home.join("src/f"), b"f").unwrap();
    // Without -r: a directory, said as such, never a stat of "".
    let (rc, _, err) = cp(&home, port, &["u@127.0.0.1:", "dl"]);
    assert_eq!(rc, 66, "{err}");
    assert!(err.contains("a directory; -r copies it") && !err.contains("stat :"), "{err}");
    // With -r: the plan of what the login directory holds, into dl.
    let (rc, out, err) = cp(&home, port, &["-r", "--dry-run", "u@127.0.0.1:", "dl"]);
    assert_eq!(rc, 0, "{err}");
    assert!(out.lines().any(|l| l == "mkdir dl"), "{out}");
    // A local name is in this system's form (`dl\src\f` on Windows).
    let local = Path::new("dl").join("src").join("f").display().to_string();
    assert!(out.lines().any(|l| l.starts_with("copy ") && l.ends_with(&local)), "{out}");
    assert!(!home.join("dl").exists(), "a dry run made nothing");
    // mv never moves it, in either spelling, before anything connects.
    for source in ["u@127.0.0.1:", "u@127.0.0.1:."] {
        let (rc, _, err) = podssh_in(&home, port, &["mv", "-r", source, "dl"]);
        assert_eq!(rc, 64, "{source}: {err}");
        assert!(err.contains("the login directory does not move"), "{source}: {err}");
    }
    assert!(home.join("src/f").exists(), "nothing moved");
}

#[test]
fn a_directory_between_two_servers_is_refused_in_one_true_line() {
    need_server!();
    let home = scratch("tree-across");
    let (_runtime, port) = server(&home);
    std::fs::create_dir_all(home.join("src/deep")).unwrap();
    std::fs::write(home.join("src/deep/f"), b"f").unwrap();
    // Two users of one server are two servers to podssh; one user both
    // sides is one server. Each way: 64, one line, nothing written.
    for (to, verb) in [
        ("w@127.0.0.1:across", "cp"),
        ("u@127.0.0.1:within", "cp"),
        ("w@127.0.0.1:across", "scp"),
        ("w@127.0.0.1:moved", "mv"),
    ] {
        let mut args = vec![verb, "-r"];
        if verb == "scp" {
            args.push("-3");
        }
        args.extend(["u@127.0.0.1:src/deep", to]);
        let (rc, _, err) = podssh_in(&home, port, &args);
        assert_eq!(rc, 64, "{verb} {to}: {err}");
        let line = "src/deep: a directory goes up or down, not from one server to another";
        assert_eq!(err.matches(line).count(), 1, "{verb} {to}: {err}");
        assert!(!err.contains("-r copies it"), "{verb} {to}: -r was given: {err}");
        let made = to.rsplit(':').next().unwrap();
        assert!(!home.join(made).exists(), "{verb} {to}: nothing written");
    }
    assert!(home.join("src/deep/f").exists(), "the source stays");
    // One file between them still goes, with -r too.
    let (rc, _, err) = cp(&home, port, &["-r", "u@127.0.0.1:src/deep/f", "w@127.0.0.1:one"]);
    assert_eq!(rc, 0, "{err}");
    assert_eq!(std::fs::read(home.join("one")).unwrap(), b"f");
}
