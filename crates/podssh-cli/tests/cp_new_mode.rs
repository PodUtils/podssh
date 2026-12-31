//! The mode of a file that a host with no permission bits copies up
//! (T-1387): a new one gets what the server gives a file by itself, by its
//! umask, on each road; one that was there keeps its own. This host plays
//! such a host (`PODSSH_TEST_NO_FILE_MODES`, read by a build for tests
//! alone), against the test's SSH server with OpenSSH's `sftp-server -u` and
//! a `sh` of the same umask. The bytes are private until the end, a copy that
//! broke goes on to the right mode, and a server that tells no mode leaves
//! 0600. With no `sftp-server` here each test says so and passes.
#![cfg(unix)]

mod cleanup;
mod ssh_harness;

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::Ordering;
use std::sync::Arc;

use ssh_harness::watch::Watch;

const UMASKS: [(&str, u32); 3] = [("umask077", 0o077), ("umask027", 0o027), ("umask022", 0o022)];

/// The words of a run for each road: what the user's name asks, then flags.
const ROADS: [(&str, &str, &[&str]); 9] = [
    ("", "cp", &[]),
    ("", "cp", &["-p"]),
    ("", "cp", &["--inplace"]),
    ("", "cp", &["--delta"]),
    ("", "scp", &[]),
    ("", "scp", &["-p"]),
    ("nosftp-", "cp", &[]),
    ("nosftp-", "cp", &["--inplace"]),
    ("nosftp-", "scp", &["-p"]),
];

struct Lab {
    home: PathBuf,
    port: u16,
    watch: Arc<Watch>,
    _runtime: tokio::runtime::Runtime,
}

impl Lab {
    fn new(name: &str) -> Lab {
        let home = std::env::temp_dir().join(format!("podssh-new-mode-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(&home).unwrap();
        cleanup::at_test_end(&home);
        let key = home.join("host_key");
        let made = Command::new(env!("CARGO_BIN_EXE_podssh"))
            .args(["keygen", "-q", "-t", "ed25519", "-N", "", "-f"])
            .arg(&key)
            .status();
        assert!(made.unwrap().success());
        let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
        let shell = ssh_harness::Shell { home: home.clone(), path: std::env::var("PATH").unwrap_or_default() };
        let (port, _, watch) = runtime.block_on(ssh_harness::watch::start_watched_shell(&key, Some(shell)));
        Lab { home, port, watch, _runtime: runtime }
    }

    /// `podssh VERB ARGS` in the home, on a host with permission bits or
    /// with none (`bits`): its code and stderr.
    fn run_as(&self, bits: bool, verb: &str, args: &[&str]) -> (i32, String) {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_podssh"));
        cmd.args([verb, "--timeout", "120s", "--direct", "-P", &self.port.to_string()])
            .args(["-o", "BatchMode=yes", "-o", "StrictHostKeyChecking=accept-new", "-o"])
            .arg(format!("UserKnownHostsFile={}", self.home.join("known_hosts").display()))
            .args(args)
            .current_dir(&self.home)
            .stdin(Stdio::null());
        cmd.env("PODSSH_SSH_CONFIG", "none").env("HOME", &self.home).env("PODSSH_CACHE_DIR", self.home.join("cache"));
        cmd.env("PODSSH_LAST_RESORT", "no").env("PODSSH_TRANSIT", "no").env("PODSSH_FORWARDER_FALLBACK", "no");
        cmd.env("EDITOR", self.home.join("editor.sh")).env_remove("VISUAL");
        for name in ["PODSSH_OFFLINE", "HTTPS_PROXY", "https_proxy", "ALL_PROXY", "all_proxy", "SSH_AUTH_SOCK"] {
            cmd.env_remove(name);
        }
        if !bits {
            cmd.env("PODSSH_TEST_NO_FILE_MODES", "1");
        }
        let out = cmd.output().unwrap();
        (out.status.code().unwrap_or(-1), String::from_utf8_lossy(&out.stderr).into_owned())
    }

    /// [`Lab::run_as`] on a host with no bits, which must end with 0.
    fn run(&self, verb: &str, args: &[&str]) -> String {
        let (rc, err) = self.run_as(false, verb, args);
        assert_eq!(rc, 0, "{verb} {args:?}: {err}");
        err
    }

    /// A file of the home with `bytes`, of the mode `mode`.
    fn file(&self, name: &str, bytes: &[u8], mode: u32) -> PathBuf {
        let path = self.home.join(name);
        std::fs::write(&path, bytes).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode)).unwrap();
        path
    }

    fn mode(&self, name: &str) -> u32 {
        mode(&self.home.join(name))
    }

    /// The one temporary file of a copy in the home.
    fn part(&self) -> PathBuf {
        let all = std::fs::read_dir(&self.home).unwrap().map(|e| e.unwrap().path());
        let parts: Vec<PathBuf> = all.filter(|p| p.extension().is_some_and(|x| x == "part")).collect();
        assert_eq!(parts.len(), 1, "{parts:?}");
        parts[0].clone()
    }
}

fn mode(path: &Path) -> u32 {
    let meta = std::fs::metadata(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    meta.permissions().mode() & 0o7777
}

fn bytes(n: u32) -> Vec<u8> {
    (0..n).map(|i| (i % 253) as u8).collect()
}

/// Says past cargo's capture that the test at `line` did not run: the gate
/// counts such lines, and fails where one names this file.
fn did_not_run(line: u32, why: &str) {
    let line = format!("{}:{line} DID NOT RUN: {why}\n", file!());
    let _ = std::io::Write::write_all(&mut std::io::stderr(), line.as_bytes());
}

macro_rules! need_server {
    () => {
        if ssh_harness::sftp::server_path().is_none() {
            return did_not_run(line!(), "no sftp-server here");
        }
    };
}

/// A source of 0755 shows a mode that comes from here, and 0644 one made up.
/// From a host with bits the file gets the source's, as before.
#[test]
fn a_new_file_gets_the_mode_that_the_server_gives() {
    need_server!();
    let lab = Lab::new("new");
    lab.file("some", &bytes(70_000), 0o755);
    lab.file("none", b"", 0o755);
    for (user, umask) in UMASKS {
        for (i, (road, verb, flags)) in ROADS.into_iter().enumerate() {
            // A file of 0 bytes under one of them.
            for source in if umask == 0o027 { &["some", "none"][..] } else { &["some"] } {
                let far = format!("{source}-{user}-{i}");
                let to = format!("{road}{user}-u@127.0.0.1:{far}");
                lab.run(verb, &[flags, &[*source, &to]].concat());
                let same = std::fs::read(lab.home.join(&far)).unwrap() == std::fs::read(lab.home.join(source)).unwrap();
                assert!(same, "{far}: the bytes");
                assert_eq!(lab.mode(&far), 0o666 & !umask, "{verb} {flags:?} {to}: {:o}", lab.mode(&far));
            }
        }
        for road in ["", "nosftp-"] {
            let far = format!("bits-{road}{user}");
            let (rc, err) = lab.run_as(true, "cp", &["some", &format!("{road}{user}-u@127.0.0.1:{far}")]);
            assert_eq!((rc, lab.mode(&far)), (0, 0o755), "{far}: {err}");
        }
    }
}

/// A file that is there keeps its mode, also one that the server would open
/// to more, and on a server with no `stat` for the copy by exec.
#[test]
fn a_file_that_is_there_keeps_its_mode() {
    need_server!();
    let lab = Lab::new("there");
    let new = bytes(3 << 20);
    lab.file("new", &new, 0o755);
    for (road, verb, flags) in ROADS {
        for bits in [0o600, 0o640, 0o755] {
            lab.file("far", &bytes(2 << 20), bits);
            lab.run(verb, &[flags, &["new", &format!("{road}umask022-u@127.0.0.1:far")]].concat());
            assert_eq!(std::fs::read(lab.home.join("far")).unwrap(), new);
            assert_eq!(lab.mode("far"), bits, "{road}{verb} {flags:?}: {:o}", lab.mode("far"));
        }
    }
    // A link gives way to the copy, which has the mode of the link's file.
    for (road, verb, flags) in ROADS.into_iter().filter(|(_, _, flags)| !flags.contains(&"--inplace")) {
        for bits in [0o600, 0o640] {
            let secret = lab.file("secret", b"old", bits);
            let link = lab.home.join("link");
            let _ = std::fs::remove_file(&link);
            std::os::unix::fs::symlink(&secret, &link).unwrap();
            lab.run(verb, &[flags, &["new", &format!("{road}umask022-u@127.0.0.1:link")]].concat());
            assert_eq!(
                (std::fs::read(&link).unwrap() == new, std::fs::read(&secret).unwrap()),
                (true, b"old".to_vec())
            );
            assert_eq!(lab.mode("link"), bits, "{road}{verb} {flags:?}, a link: {:o}", lab.mode("link"));
        }
    }
    // The batch, a move, and an edit of a file that is there.
    for bits in [0o600, 0o640] {
        lab.file("far", b"old", bits);
        lab.file("batch", b"put new far\nput new batched\n", 0o644);
        lab.run("sftp", &["-b", "batch", "umask027-u@127.0.0.1"]);
        assert_eq!((lab.mode("far"), lab.mode("batched")), (bits, 0o640));
        std::fs::remove_file(lab.home.join("batched")).unwrap();
        lab.file("gone", b"moved", 0o755);
        lab.run("mv", &["gone", "umask022-u@127.0.0.1:far"]);
        assert_eq!((lab.mode("far"), lab.home.join("gone").exists()), (bits, false));
        lab.file("gone", b"moved", 0o755);
        lab.run("mv", &["gone", "umask027-u@127.0.0.1:moved"]);
        assert_eq!(lab.mode("moved"), 0o640);
        std::fs::remove_file(lab.home.join("moved")).unwrap();
    }
}

/// Between two servers through this host, the file has the mode of the source
/// on the first, new or in the place of another, as from a host with bits;
/// where the first tells none, 0600.
#[test]
fn a_copy_between_two_servers_keeps_the_source_s_mode() {
    need_server!();
    let lab = Lab::new("across");
    for (first, bits, want) in [("umask022-a", 0o600, 0o600), ("umask022-a", 0o750, 0o750), ("nosftp-a", 0o640, 0o600)]
    {
        lab.file("source", b"a key", bits);
        for own in [true, false] {
            for (road, flags) in [("", &[][..]), ("", &["--delta"]), ("nosftp-", &[])] {
                let _ = std::fs::remove_file(lab.home.join("fresh"));
                lab.file("there", b"old", 0o604);
                for far in ["fresh", "there"] {
                    let (from, to) = (format!("{first}@127.0.0.1:source"), format!("{road}umask027-b@127.0.0.1:{far}"));
                    let (rc, err) = lab.run_as(own, "cp", &[flags, &[&from, &to]].concat());
                    assert_eq!((rc, lab.mode(far)), (0, want), "{from} {to} {flags:?}, own bits {own}: {err}");
                }
            }
        }
    }
}

/// `podssh edit` keeps the mode of the far file, on both roads.
#[test]
fn an_edit_keeps_the_mode_of_the_far_file() {
    need_server!();
    let lab = Lab::new("edit");
    lab.file("editor.sh", b"#!/bin/sh\necho more >>\"$1\"\n", 0o755);
    for road in ["", "nosftp-"] {
        for bits in [0o600, 0o640] {
            lab.file("notes", b"one\n", bits);
            lab.run("edit", &["--no-terminal", &format!("{road}umask022-u@127.0.0.1:notes")]);
            assert_eq!(std::fs::read(lab.home.join("notes")).unwrap(), b"one\nmore\n", "{road}");
            assert_eq!(lab.mode("notes"), bits, "{road}");
        }
    }
}

/// A tree: each new file and each new directory has the server's mode, what
/// was there keeps its own, and the server is asked once for a directory by
/// each of the four sessions at most, not once for each file.
#[test]
fn a_tree_asks_once_for_a_directory() {
    need_server!();
    let lab = Lab::new("tree");
    for dir in ["src/many", "src/sub/deep", "up-077/sub"] {
        std::fs::create_dir_all(lab.home.join(dir)).unwrap();
    }
    for i in 0..60 {
        lab.file(&format!("src/many/{i}"), b"x", 0o755);
    }
    lab.file("src/sub/deep/f", b"y", 0o755);
    lab.file("src/sub/there", b"new", 0o755);
    lab.file("up-077/sub/there", b"old", 0o604);
    std::fs::set_permissions(lab.home.join("up-077/sub"), std::fs::Permissions::from_mode(0o751)).unwrap();
    for (n, more) in [("077", &[][..]), ("027", &["--parallel", "1"]), ("022", &["-p"])] {
        let umask = u32::from_str_radix(n, 8).unwrap();
        let to = format!("umask{n}-u@127.0.0.1:up-{n}");
        let err = lab.run("cp", &[more, &["-v", "-r", "src/.", &to]].concat());
        for i in 0..60 {
            assert_eq!(lab.mode(&format!("up-{n}/many/{i}")), 0o666 & !umask, "{n}: {i}");
        }
        assert_eq!(lab.mode(&format!("up-{n}/sub/deep/f")), 0o666 & !umask);
        for dir in ["many", "sub/deep"] {
            assert_eq!(lab.mode(&format!("up-{n}/{dir}")), 0o777 & !umask, "{n}: {dir}");
        }
        let asked = err.matches("/many/: the server gives a new file the mode").count();
        let most = if more.contains(&"1") { 1 } else { 4 };
        assert!((1..=most).contains(&asked), "{n}: asked {asked} times for 60 files: {err}");
    }
    assert_eq!((lab.mode("up-077/sub"), lab.mode("up-077/sub/there")), (0o751, 0o604));
}

/// A copy whose connection ends in the middle: its part is private, and it
/// ends with the server's mode, over a new connection and in a later run. So
/// does one of the copy by exec, and one into the destination itself.
#[test]
fn a_copy_that_broke_ends_with_the_server_s_mode() {
    need_server!();
    let lab = Lab::new("broke");
    // More than one chunk, for --parallel.
    lab.file("large", &bytes(20_000_000), 0o755);
    let data = bytes(3_000_000);
    lab.file("big", &data, 0o755);
    let cases = [
        ("big", "", &[][..], UMASKS[0]),
        ("big", "", &["--inplace"], UMASKS[1]),
        ("large", "", &["--parallel", "2"], UMASKS[2]),
        ("big", "nosftp-", &[], UMASKS[2]),
        ("big", "nosftp-", &["--inplace"], UMASKS[1]),
    ];
    for (i, (source, road, flags, (user, umask))) in cases.into_iter().enumerate() {
        let far = format!("far-{i}-{user}");
        let to = format!("cut-2000000-{road}{user}-u@127.0.0.1:{far}");
        lab.watch.armed.store(false, Ordering::SeqCst);
        let err = lab.run("cp", &[flags, &["-v", source, &to]].concat());
        assert!(err.contains("a new connection in"), "it broke: {err}");
        let read = |name: &str| std::fs::read(lab.home.join(name)).unwrap();
        assert!(read(&far) == read(source), "{far}: the bytes");
        assert_eq!(lab.mode(&far), 0o666 & !umask, "{far}: {:o}", lab.mode(&far));
    }
    // The later run: the side file holds what the server gave.
    for (road, umask) in [("", 0o027), ("nosftp-", 0o027)] {
        let far = format!("later-{road}far");
        let to = format!("cut-2000000-{road}umask027-u@127.0.0.1:{far}");
        lab.watch.armed.store(false, Ordering::SeqCst);
        lab.watch.refuse.store(true, Ordering::SeqCst);
        let (rc, err) = lab.run_as(false, "cp", &["big", &to]);
        assert!(rc != 0, "{err}");
        assert_eq!(mode(&lab.part()), 0o600, "the part is private");
        lab.watch.refuse.store(false, Ordering::SeqCst);
        let err = lab.run("cp", &["-v", "big", &to]);
        assert!(err.contains("continuing"), "{err}");
        assert!(std::fs::read(lab.home.join(&far)).unwrap() == data, "{far}: the bytes");
        assert_eq!(lab.mode(&far), 0o666 & !umask, "{far}: {:o}", lab.mode(&far));
    }
}

/// A server that tells no attributes: 0600, never a guess; said with -v alone.
#[test]
fn with_no_attributes_a_new_file_stays_private() {
    need_server!();
    let lab = Lab::new("noattrs");
    lab.file("some", b"key", 0o755);
    for (i, flags) in [&[][..], &["-v"], &["--inplace"]].into_iter().enumerate() {
        let far = format!("far{i}");
        let err = lab.run("cp", &[flags, &["some", &format!("noattrs-umask022-u@127.0.0.1:{far}")]].concat());
        assert_eq!(lab.mode(&far), 0o600, "{flags:?}: {err}");
        let said = err.matches("the server told no mode of a new file").count();
        assert_eq!(said, usize::from(flags.contains(&"-v")), "{err}");
    }
}

/// A server that says the mode 0 told none: a new file stays 0600, and one in
/// the place of another too, never shut to its owner.
#[test]
fn a_mode_of_0_is_no_mode() {
    need_server!();
    let lab = Lab::new("mode0");
    lab.file("some", b"key", 0o755);
    lab.file("there", b"old", 0o640);
    for far in ["fresh", "there"] {
        let err = lab.run("cp", &["-v", "some", &format!("mode0-umask022-u@127.0.0.1:{far}")]);
        assert_eq!(lab.mode(far), 0o600, "{far}: {err}");
        assert_eq!(err.contains("the server told no mode of a new file"), far == "fresh", "{err}");
    }
}

/// A server that refuses to set a mode: the copies go through, the first new
/// file has what the server gave it, each later one is 0600, and the line of
/// `-v` says both.
#[test]
fn a_server_that_sets_no_mode_takes_the_copy() {
    need_server!();
    let lab = Lab::new("refuse");
    for name in ["src/a", "src/b", "src/c"] {
        std::fs::create_dir_all(lab.home.join("src")).unwrap();
        lab.file(name, b"key", 0o755);
    }
    std::fs::create_dir(lab.home.join("far")).unwrap();
    let to = "refuse-umask022-u@127.0.0.1:far";
    let err = lab.run("cp", &["-v", "--parallel", "1", "src/a", "src/b", "src/c", to]);
    let modes = ["a", "b", "c"].map(|name| lab.mode(&format!("far/{name}")));
    assert_eq!(modes, [0o644, 0o600, 0o600], "{err}");
    let line = "this new file keeps what the server gave it, and each later one there is made 0600 and stays so";
    assert_eq!(err.matches(line).count(), 1, "{err}");
}

/// Directories whose default ACL is stricter than the umask, or wider, beside
/// one with none: each new file has what its own directory gives, on each road,
/// and nothing else is left there.
#[test]
fn a_default_acl_decides_for_its_directory() {
    need_server!();
    let lab = Lab::new("acl");
    let dirs = [("none", None), ("read", Some("u::rwx,g::r,o::-")), ("shut", Some("u::rwx,g::-,o::-"))];
    let dirs = dirs.into_iter().chain([("wide", Some("u::rwx,g::rwx,o::r")), ("named", Some("u:0:rw,g::-,o::-"))]);
    for ((dir, acl), want) in dirs.zip([0o644, 0o640, 0o600, 0o664, 0o660]) {
        std::fs::create_dir_all(lab.home.join("src").join(dir)).unwrap();
        lab.file(&format!("src/{dir}/f"), b"key", 0o755);
        let far = lab.home.join("far").join(dir);
        std::fs::create_dir_all(&far).unwrap();
        if let Some(acl) = acl {
            let set = Command::new("setfacl").args(["-d", "-m", acl]).arg(&far).status();
            if !set.is_ok_and(|status| status.success()) {
                return did_not_run(line!(), "no setfacl here, or a file system with no ACL");
            }
        }
        for (road, flags) in [("", &[][..]), ("", &["--inplace"]), ("nosftp-", &[]), ("nosftp-", &["--inplace"])] {
            let to = format!("{road}umask022-u@127.0.0.1:far/{dir}/{road}{}", flags.len());
            lab.run("cp", &[flags, &["src/none/f", &to]].concat());
            let name = to.split_once(':').unwrap().1;
            assert_eq!(lab.mode(name), want, "{to}: {:o}", lab.mode(name));
        }
        assert_eq!(std::fs::read_dir(&far).unwrap().count(), 4, "{dir}: a file is left there");
    }
    let to = "umask022-u@127.0.0.1:far";
    lab.run("cp", &["-r", "src/.", to]);
    let modes = ["none", "read", "shut", "wide", "named"].map(|dir| lab.mode(&format!("far/{dir}/f")));
    assert_eq!(modes, [0o644, 0o640, 0o600, 0o664, 0o660]);
}

/// The part of a copy in a directory whose default ACL lets others read: it is
/// private from its first byte on each road, from a host with bits too, and
/// the end gives the mode of its own. The connection ends in the middle of the
/// bytes, so the part stands still there.
#[test]
fn a_part_is_private_under_a_default_acl() {
    need_server!();
    let lab = Lab::new("part");
    let set = Command::new("setfacl").args(["-d", "-m", "u::rwx,g::r,o::r"]).arg(&lab.home).status();
    if !set.is_ok_and(|status| status.success()) {
        return did_not_run(line!(), "no setfacl here, or a file system with no ACL");
    }
    let data = bytes(3_000_000);
    lab.file("big", &data, 0o640);
    for (i, road) in ["", "nosftp-"].into_iter().enumerate() {
        for own in [true, false] {
            for there in [false, true] {
                let far = format!("far-{i}-{own}-{there}");
                if there {
                    lab.file(&far, b"old", 0o600);
                }
                let to = format!("cut-2000000-{road}umask022-u@127.0.0.1:{far}");
                lab.watch.armed.store(false, Ordering::SeqCst);
                lab.watch.refuse.store(true, Ordering::SeqCst);
                let (rc, err) = lab.run_as(own, "cp", &["big", &to]);
                assert!(rc != 0, "{far}: {err}");
                let part = lab.part();
                assert!(std::fs::metadata(&part).unwrap().len() > 0, "{far}: in the middle of its bytes");
                assert_eq!(mode(&part), 0o600, "{far}: the part: {:o}", mode(&part));
                lab.watch.refuse.store(false, Ordering::SeqCst);
                let (rc, err) = lab.run_as(own, "cp", &["big", &to]);
                assert_eq!(rc, 0, "{far}: {err}");
                assert!(std::fs::read(lab.home.join(&far)).unwrap() == data, "{far}: the bytes");
                let want = if own {
                    0o640
                } else if there {
                    0o600
                } else {
                    0o644
                };
                assert_eq!(lab.mode(&far), want, "{far}: {:o}", lab.mode(&far));
            }
        }
    }
}
