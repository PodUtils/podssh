//! Stock ssh with the block of `podssh mux ssh-config` and no mux: `connect
//! --start` starts it, once for many at the same moment, and says why where it
//! cannot. Processes against OpenSSH's sshd; where a host has none each test
//! says so and passes.
#![cfg(target_os = "linux")]

mod cleanup;
#[path = "mux_engine/kit.rs"]
mod kit;
mod live_harness;
#[allow(dead_code)]
#[path = "mux_engine/way.rs"]
mod way;

use std::net::TcpListener;
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use kit::{kit, ran, text, until, waited, Kit};

/// The words that `start` takes, without the word itself and the host.
fn flags(k: &Kit) -> Vec<String> {
    let mut words = k.start_words(&[]);
    words.pop();
    words.split_off(1)
}

/// Keep the block of `mux ssh-config MORE FLAGS box` for [`ssh`].
fn block(k: &Kit, more: &[&str], flags: &[String]) -> String {
    let flags = flags.iter().map(String::as_str);
    let words: Vec<&str> = ["ssh-config"].into_iter().chain(more.iter().copied()).chain(flags).chain(["box"]).collect();
    let out = ran(k.mux(&words), b"");
    assert_eq!(out.status.code(), Some(0), "{words:?}: {}", text(&out.stderr));
    let block = text(&out.stdout);
    std::fs::write(k.dir.join("ssh_config"), &block).unwrap();
    block
}

fn ssh(k: &Kit, command: &str) -> Command {
    let mut cmd = Command::new("ssh");
    cmd.arg("-F").arg(k.dir.join("ssh_config")).args(["box", command]).env("HOME", &k.dir).current_dir("/");
    cmd.env_remove("PODSSH_MUX_HOME").env_remove("SSH_AUTH_SOCK").env_remove("PODSSH_LISTEN");
    // Else the mux hides its words where the kernel lets it (T-1157), and
    // `processes` cannot see it.
    cmd.env("PODSSH_TITLE", "off");
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    cmd
}

/// `count` of them at the same moment. Each output is read to its end, so a mux
/// that kept a stream of its starter would hold the test.
fn at_once(k: &Kit, count: usize) -> Vec<Output> {
    let all: Vec<_> = (0..count).map(|n| ssh(k, &format!("echo {n}")).spawn().unwrap()).collect();
    let reads: Vec<_> = all.into_iter().map(|ssh| std::thread::spawn(move || waited(ssh, "ssh"))).collect();
    reads.into_iter().map(|read| read.join().unwrap()).collect()
}

/// The processes of podssh that name this kit's home.
fn processes(k: &Kit) -> Vec<i32> {
    let home = k.home().display().to_string();
    let of = |entry: std::fs::DirEntry| {
        let pid = entry.file_name().to_str()?.parse().ok()?;
        let line = std::fs::read(entry.path().join("cmdline")).ok()?;
        text(&line).split('\0').any(|word| word == home).then_some(pid)
    };
    std::fs::read_dir("/proc").unwrap().flatten().filter_map(of).collect()
}

/// The logins that the server took.
fn logins(k: &Kit) -> usize {
    let log = std::fs::read_to_string(k.dir.join("sshd.log")).unwrap();
    log.lines().filter(|line| line.contains("Accepted publickey")).count()
}

#[test]
fn forty_ssh_at_once_start_one_mux() {
    let Some(k) = kit("auto-many", "MaxStartups 100\nMaxSessions 100\n") else { return };
    // Over a program that counts the dials: the mux can log in again inside
    // its first connection, for more sessions than a server commonly takes.
    let words = way::start_words(&k, &way::way(&k, ""), &[]);
    let block = block(&k, &[], &words[1..words.len() - 1]);
    assert!(block.contains(" --start -F "), "{block}");
    let began = Instant::now();
    let all = at_once(&k, 40);
    eprintln!("40 ssh and the start of their mux: {:?}", began.elapsed());
    for (n, out) in all.into_iter().enumerate() {
        let said = (out.status.code(), text(&out.stdout), text(&out.stderr));
        assert_eq!(said, (Some(0), format!("{n}\n"), String::new()));
    }
    // The clients are gone, and one mux is left, which had one start.
    // Who answers is asked first: one look at /proc alone can miss a process
    // that is there.
    let pid = k.pid();
    until("each client ended, and the one mux serves", || processes(&k) == [pid]);
    let (dials, logins) = (way::pids(&k).len(), logins(&k));
    eprintln!("dials {dials}, logins {logins}");
    assert!(dials == 1 && (1..=5).contains(&logins), "{dials} dials, {logins} logins");
    let logs = std::fs::read_dir(k.home().join("log")).unwrap().flatten();
    assert_eq!(logs.filter(|log| log.file_name().to_string_lossy().ends_with(".log")).count(), 1);
    let streams = |n| std::fs::read_link(format!("/proc/{}/fd/{n}", k.pid())).unwrap().display().to_string();
    assert_eq!(streams(0), "/dev/null");
    assert!([1, 2].into_iter().all(|n| streams(n).ends_with(".log")), "{} {}", streams(1), streams(2));
}

/// Each end with a reason: one line, in time, for each of those that wait, and
/// no process stays. Those that waited for one start dial no second time.
#[test]
fn a_start_that_fails_says_why_to_each_client() {
    let Some(mut k) = kit("auto-fails", "MaxStartups 100\n") else { return };
    let good = flags(&k);
    let with =
        |more: &[&str]| -> Vec<String> { good.iter().cloned().chain(more.iter().map(|w| w.to_string())).collect() };
    let other = k.dir.join("other");
    let made = k.mux(&[]).get_program().to_owned();
    let made = Command::new(made).args(["keygen", "-q", "-t", "ed25519", "-N", "", "-f"]).arg(&other).status();
    assert!(made.unwrap().success());
    let key = std::fs::read_to_string(other.with_extension("pub")).unwrap();
    let wrong = k.dir.join("wrong");
    std::fs::write(&wrong, format!("[127.0.0.1]:{} {key}", k.port)).unwrap();
    let silent = TcpListener::bind("127.0.0.1:0").unwrap();
    let silent_port = silent.local_addr().unwrap().port().to_string();
    let dials = Arc::new(AtomicUsize::new(0));
    let count = dials.clone();
    std::thread::spawn(move || {
        let mut open = Vec::new();
        for stream in silent.incoming().flatten() {
            count.fetch_add(1, Ordering::SeqCst);
            open.push(stream);
        }
    });
    let wrong_key = format!("UserKnownHostsFile={}", wrong.display());
    let no_login = format!("IdentityFile={}", other.display());
    #[rustfmt::skip]
    let rows: [(&str, Vec<String>, &str); 4] = [
        ("a refused login", ["-F", "none", "-l", &live_harness::this_user(), "-p", &k.port.to_string(), "--direct",
            "-o", &no_login, "-o", "IdentitiesOnly=yes", "-o", "HostName=127.0.0.1",
            "-o", "StrictHostKeyChecking=no", "-o", "UserKnownHostsFile=none"].map(String::from).to_vec(), "ermission denied"),
        ("a wrong host key", with(&["-o", &wrong_key, "-o", "StrictHostKeyChecking=yes"]), "host key"),
        ("a silent machine", with(&["-p", &silent_port]), "no connection to box within"),
        ("no machine", with(&["-p", "1"]), "no connection to box within"),
    ];
    for (what, flags, reason) in rows {
        block(&k, &["--wait", "4"], &flags);
        let before = dials.load(Ordering::SeqCst);
        let began = Instant::now();
        for out in at_once(&k, 8) {
            let err = text(&out.stderr);
            assert_eq!((out.status.code(), out.stdout.len()), (Some(255), 0), "{what}: {err}");
            let own: Vec<&str> = err.lines().filter(|line| line.contains("podssh")).collect();
            assert!(own.len() == 1 && own[0].contains(reason), "{what}: {err}");
        }
        assert!(began.elapsed() < Duration::from_secs(20), "{what}: {:?}", began.elapsed());
        if what == "a silent machine" {
            assert_eq!(dials.load(Ordering::SeqCst) - before, 1, "{what}: one start, one dial");
        }
        until("nothing is left", || processes(&k).is_empty());
    }
    // The way is well again: no failure of before is told once more.
    block(&k, &[], &good);
    let out = ran(ssh(&k, "echo well"), b"");
    assert_eq!((out.status.code(), text(&out.stdout)), (Some(0), "well\n".into()), "{}", text(&out.stderr));
    // One that died with no word is started again.
    let pid = k.pid();
    // SAFETY: a signal to this test's own mux.
    assert_eq!(unsafe { libc::kill(pid, libc::SIGKILL) }, 0);
    until("the mux is gone", || processes(&k).is_empty());
    let out = ran(ssh(&k, "echo again"), b"");
    assert_eq!((out.status.code(), text(&out.stdout)), (Some(0), "again\n".into()), "{}", text(&out.stderr));
    k.stop_server();
}

/// The start is refused long before its time is over, so each of the others
/// could dial again: they take its reason instead.
#[test]
fn those_that_waited_for_a_refused_start_dial_no_second_time() {
    let Some(k) = kit("auto-once", "MaxStartups 100\n") else { return };
    let words = way::start_words(&k, &way::way(&k, "sleep 2"), &[]);
    let user_key = std::fs::read_to_string(k.dir.join("key.pub")).unwrap();
    std::fs::write(k.dir.join("pin"), format!("{} {user_key}", k.host)).unwrap();
    block(&k, &["--wait", "30"], &words[1..words.len() - 1]);
    for out in at_once(&k, 8) {
        let err = text(&out.stderr);
        assert!(out.status.code() == Some(255) && err.contains("the mux of box did not start"), "{err}");
    }
    assert_eq!(way::pids(&k).len(), 1, "one start, one dial");
}

#[test]
fn a_mux_is_started_only_where_it_may_be() {
    let Some(k) = kit("auto-may", "") else { return };
    let good = flags(&k);
    let refused = |cmd: Command, why: &str| {
        let out = ran(cmd, b"");
        let err = text(&out.stderr);
        assert!(out.status.code() == Some(255) && err.contains(why), "{why}: {err}");
        assert!(processes(&k).is_empty(), "{why}: something runs");
    };
    // A block with no --start, as an older podssh wrote it.
    let new = block(&k, &[], &good);
    let (before, _) = new.split_once(" --start").unwrap();
    let old = format!("{before} box\n{}", new.split_once('\n').unwrap().1.split_once('\n').unwrap().1);
    std::fs::write(k.dir.join("ssh_config"), old).unwrap();
    refused(ssh(&k, "true"), "no mux of box answers");
    let none = block(&k, &["--no-start"], &[]);
    assert!(none.contains(" --no-start box") && !none.contains(" --start"), "{none}");
    refused(ssh(&k, "true"), "no mux of box answers");
    let both = [&["ssh-config", "--no-start"][..], &good.iter().map(String::as_str).collect::<Vec<_>>(), &["box"]];
    assert_eq!(ran(k.mux(&both.concat()), b"").status.code(), Some(64));

    block(&k, &[], &good);
    let mut off = ssh(&k, "true");
    off.env("PODSSH_LISTEN", "no");
    refused(off, "PODSSH_LISTEN");

    // One that somebody stopped stays so until a start by hand.
    assert_eq!(ran(ssh(&k, "true"), b"").status.code(), Some(0));
    assert_eq!(ran(k.mux(&["stop", "box"]), b"").status.code(), Some(0));
    until("the mux is gone", || processes(&k).is_empty());
    refused(ssh(&k, "true"), "the mux of box was stopped; podssh mux start box starts it");
    k.started(&[]);
    assert_eq!(ran(ssh(&k, "true"), b"").status.code(), Some(0));
}

/// The lock file of the block: no login is made under it, and the mux that is
/// started has it.
#[test]
fn a_locked_mux_is_not_started() {
    let Some(k) = kit("auto-lock", "") else { return };
    let lock = k.dir.join("lock");
    block(&k, &["--lock-file", lock.to_str().unwrap()], &flags(&k));
    let refused = |why: &str| {
        std::fs::write(&lock, why).unwrap();
        let out = ran(ssh(&k, "touch ran"), b"");
        let err = text(&out.stderr);
        assert!(out.status.code() == Some(255) && err.contains(&format!("locked: {why}")), "{err}");
        std::fs::remove_file(&lock).unwrap();
    };
    refused("the time is over");
    assert_eq!((logins(&k), processes(&k)), (0, vec![]));
    assert_eq!(ran(ssh(&k, "true"), b"").status.code(), Some(0));
    refused("over again");
    assert_eq!(k.row()["lock_file"], lock.to_str().unwrap());
}

/// The block stands above the user's own block of the same host, and the start
/// takes its flags from there: the mux is not led to itself.
#[test]
fn the_block_beside_the_users_own_block_starts_the_mux() {
    let Some(k) = kit("auto-own", "") else { return };
    k.start_words(&[]);
    let own = std::fs::read_to_string(k.dir.join("config")).unwrap();
    let block = block(&k, &[], &["--direct".to_string()]);
    let both = format!("{block}\n{own}");
    let dot_ssh = k.dir.join(".ssh");
    std::fs::create_dir_all(&dot_ssh).unwrap();
    std::fs::write(dot_ssh.join("config"), &both).unwrap();
    std::fs::write(k.dir.join("ssh_config"), &both).unwrap();
    let mut cmd = ssh(&k, "echo here");
    cmd.env_remove("PODSSH_SSH_CONFIG");
    let out = ran(cmd, b"");
    assert_eq!((out.status.code(), text(&out.stdout)), (Some(0), "here\n".into()), "{}", text(&out.stderr));
}
