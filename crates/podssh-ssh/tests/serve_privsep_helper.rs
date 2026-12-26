//! serve's helper (T-1074) in a process of its own: forked before this
//! test's thread sets `NoNewPrivs`, it starts a program whose
//! `NoNewPrivs` is 0 while a child of this thread has 1, and which ignores
//! no signal though this process ignored SIGHUP at the fork; it gives back
//! its output and its status, leads a session of its own, ignores a
//! hangup itself, and holds no descriptor of this process but its own
//! socket: two sockets that were open here at its fork are not there.
//! Linux's; a host where this test runs with `NoNewPrivs` already, or as
//! root (where no helper starts), says that the test did not run.

#![cfg(target_os = "linux")]

use std::ffi::OsString;
use std::os::fd::AsRawFd;

use podssh_ssh::server::privsep::{self, Ends, Spec};
use tokio::io::AsyncReadExt;

/// The value of `name` in a `/proc/.../status` text.
fn value(text: &str, name: &str) -> Option<String> {
    text.lines().find_map(|l| l.strip_prefix(name)?.strip_prefix(':')).map(|v| v.trim().to_string())
}

/// The target of each descriptor of `pid`, by its number.
fn fds_of(pid: u32) -> Vec<(String, String)> {
    let dir = std::fs::read_dir(format!("/proc/{pid}/fd")).expect("the helper's descriptors can be listed");
    let mut fds: Vec<(String, String)> = dir
        .flatten()
        .map(|e| {
            let target = std::fs::read_link(e.path()).map(|p| p.display().to_string()).unwrap_or_default();
            (e.file_name().to_string_lossy().into_owned(), target)
        })
        .collect();
    fds.sort();
    fds
}

#[test]
fn the_helper_starts_a_program_with_no_new_privs_off_and_holds_nothing_of_its_parent() {
    let status = std::fs::read_to_string("/proc/thread-self/status").expect("/proc");
    if value(&status, "NoNewPrivs").as_deref() != Some("0") {
        eprintln!("did not run: this test runs with NoNewPrivs already, which no child of it can lose");
        return;
    }
    // SAFETY: geteuid cannot fail.
    if unsafe { libc::geteuid() } == 0 {
        eprintln!("did not run: as root, serve forks no helper");
        return;
    }
    // Two sockets open at the fork, which the helper must not keep.
    let (near, far) = std::os::unix::net::UnixStream::pair().expect("a socketpair");
    let inode = |fd: i32| std::fs::read_link(format!("/proc/self/fd/{fd}")).unwrap().display().to_string();
    let ours = [inode(near.as_raw_fd()), inode(far.as_raw_fd())];
    // As under nohup: the helper's programs must not keep it.
    // SAFETY: the disposition of one signal of this test's process.
    unsafe { libc::signal(libc::SIGHUP, libc::SIG_IGN) };
    let helper = privsep::start(false, None).expect("the helper starts where NoNewPrivs is off and the uid is not 0");
    // From here this thread, and each child that it starts, has NoNewPrivs.
    let (zero, one): (libc::c_ulong, libc::c_ulong) = (0, 1);
    // SAFETY: prctl with integers.
    assert_eq!(unsafe { libc::prctl(libc::PR_SET_NO_NEW_PRIVS, one, zero, zero, zero) }, 0);
    let here = std::process::Command::new("/bin/sh")
        .args(["-c", "grep '^NoNewPrivs' /proc/self/status"])
        .output()
        .expect("sh runs here");
    assert!(String::from_utf8_lossy(&here.stdout).contains("NoNewPrivs:\t1"), "the control: a child of this thread");

    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let (text, code, fds) = runtime.block_on(async {
        let spec = Spec {
            program: "/bin/sh".into(),
            arg0: "sh".into(),
            args: vec![
                "-c".into(),
                "grep -e '^NoNewPrivs' -e '^SigIgn' /proc/self/status; echo PARENT-$PPID; exit 7".into(),
            ],
            env: vec![(OsString::from("PATH"), OsString::from("/usr/bin:/bin"))],
            cwd: "/".into(),
        };
        let mut child = helper.spawn(&spec, Ends::Pipes, None).await.expect("the helper starts sh");
        assert!(child.id().is_some(), "a pid while it runs");
        // The helper's descriptors while its child runs: the child's own
        // reply socket and pidfd are there too.
        let fds = fds_of(helper.pid());
        let mut out = child.stdout.take().expect("stdout");
        let mut text = String::new();
        out.read_to_string(&mut text).await.expect("the child's output");
        let status = child.wait().await.expect("the helper tells the end");
        assert_eq!(child.wait().await.expect("a second wait").code(), status.code(), "the status is kept");
        assert_eq!(child.id(), None, "no pid once it ended");
        (text, status.code(), fds)
    });
    assert!(text.contains("NoNewPrivs:\t0"), "the helper's child has no NoNewPrivs: {text:?}");
    // Not 32 to 34: those are the C library's own, whose calls refuse to change them. One that the
    // starter of this test ignored stays so.
    let ignored = value(&text, "SigIgn").and_then(|v| u64::from_str_radix(&v, 16).ok()).expect("its signals");
    assert_eq!(ignored & !(0b111 << 31), 0, "it ignores no signal: {text:?}");
    assert!(text.contains(&format!("PARENT-{}", helper.pid())), "its parent is the helper: {text:?}");
    assert_eq!(code, Some(7), "its exit status comes back");
    let helper_status = std::fs::read_to_string(format!("/proc/{}/status", helper.pid())).unwrap();
    assert_eq!(value(&helper_status, "NoNewPrivs").as_deref(), Some("0"), "the helper itself");
    let ignored = value(&helper_status, "SigIgn").and_then(|v| u64::from_str_radix(&v, 16).ok()).unwrap_or(0);
    for signal in [libc::SIGHUP, libc::SIGINT, libc::SIGTERM] {
        assert_ne!(ignored & (1 << (signal - 1)), 0, "the helper ignores signal {signal} itself: {helper_status}");
    }
    // Its own session: a signal of this process's group or terminal misses it.
    let stat = std::fs::read_to_string(format!("/proc/{}/stat", helper.pid())).unwrap();
    let fields: Vec<&str> =
        stat.rsplit_once(')').map(|(_, rest)| rest.split_whitespace().collect()).unwrap_or_default();
    assert_eq!(fields.get(3).copied(), Some(helper.pid().to_string().as_str()), "the helper leads its session: {stat}");
    for (fd, target) in &fds {
        match fd.as_str() {
            "0" | "1" | "2" => assert_eq!(target, "/dev/null", "fd {fd} of the helper: {fds:?}"),
            _ => assert!(
                target.starts_with("socket:[") || target.contains("pidfd"),
                "fd {fd} of the helper is {target}, neither its socket nor a pidfd: {fds:?}"
            ),
        }
        assert!(!ours.contains(target), "the helper kept a socket of its parent, {target}: {fds:?}");
        assert!(!target.starts_with("pipe:"), "the helper kept a pipe, {target}: {fds:?}");
    }
    drop((near, far));
}
