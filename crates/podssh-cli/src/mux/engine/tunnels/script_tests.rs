use std::io::Write;
use std::net::TcpListener;
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};

use super::SCRIPT;

/// The script, or the one that `PODSSH_HELD_SH` names: one with a condition
/// taken out, to see that a test notices.
fn script() -> String {
    match std::env::var_os("PODSSH_HELD_SH") {
        Some(path) => std::fs::read_to_string(path).unwrap(),
        None => SCRIPT.to_string(),
    }
}

/// What `command`, a shell with `-s MODE ...`, says of the script.
fn run(mut command: Command) -> String {
    let mut child = command.stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    child.stdin.take().unwrap().write_all(script().as_bytes()).unwrap();
    String::from_utf8(child.wait_with_output().unwrap().stdout).unwrap()
}

fn said(shell: &[&str], words: &str) -> String {
    let mut command = Command::new(shell[0]);
    command.args(&shell[1..]).arg("-s").args(words.split(' '));
    run(command)
}

fn boot() -> String {
    std::fs::read_to_string("/proc/sys/kernel/random/boot_id").unwrap().trim().to_string()
}

/// When process `pid` started, as the script reads it.
fn start(pid: u32) -> Option<u64> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    stat.rsplit(") ").next()?.split(' ').nth(19)?.parse().ok()
}

fn uid(pid: u32) -> Option<u32> {
    let status = std::fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
    status.lines().find_map(|l| l.strip_prefix("Uid:"))?.split_whitespace().next()?.parse().ok()
}

fn runs(child: &mut Child) -> bool {
    child.try_wait().unwrap().is_none()
}

/// A process of this test, which ends with it.
struct Victim(Child);

impl Victim {
    fn new() -> Victim {
        Victim(Command::new("sleep").arg("60").spawn().unwrap())
    }

    fn mark(&self) -> String {
        format!("{}:{}:{}", self.0.id(), start(self.0.id()).unwrap(), boot())
    }
}

impl Drop for Victim {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Root without a question, for the rows that need a second user.
fn root() -> bool {
    let asked = Command::new("sudo").args(["-n", "true"]).stdout(Stdio::null()).stderr(Stdio::null()).status();
    let has = asked.is_ok_and(|s| s.success());
    if !has {
        eprintln!("did not run: no sudo without a password here");
    }
    has
}

/// The pid of a dead session can belong to a stranger by now: with the same
/// pid, another start or another boot is another process. The process of the
/// true mark is ended, in each shell that a machine may have.
#[test]
fn a_pid_that_is_used_again_is_not_ended() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let me = std::process::id();
    for shell in [&["dash"][..], &["bash"], &["busybox", "sh"]] {
        if Command::new(shell[0]).args(&shell[1..]).args(["-c", ":"]).stderr(Stdio::null()).status().is_err() {
            eprintln!("did not run: no {shell:?} here");
            continue;
        }
        let mut victim = Victim::new();
        let (pid, began) = (victim.0.id(), start(victim.0.id()).unwrap());
        for other in [format!("{pid}:{}:{}", began + 1, boot()), format!("{pid}:{began}:{}", super::BOOT)] {
            let said = said(shell, &format!("look {port} {other}"));
            assert!(runs(&mut victim.0), "{shell:?}: {other} ended {pid}: {said}");
            assert!(said.contains(&format!("gone {other}")), "{shell:?}: {said}");
            assert!(said.contains(&format!("port {port} held")) && said.contains(&format!(" {me} ")), "{said}");
        }
        let mark = victim.mark();
        let own = said(shell, &format!("look {port} {mark}"));
        assert!(own.contains(&format!("ended {mark}")), "{shell:?}: {own}");
        assert!(victim.0.wait().unwrap().code().is_none(), "a signal ended it");
    }
}

/// Who has the port is never ended for that: with no mark of ours nobody is.
/// It is a program of the same user here, with the port and all.
#[test]
fn who_has_the_port_is_not_ended_without_a_mark() {
    let program = "import socket,sys,time; s=socket.create_server(('127.0.0.1',0)); print(s.getsockname()[1],flush=True); time.sleep(60)";
    let started = Command::new("python3").args(["-c", program]).stdout(Stdio::piped()).spawn();
    let Ok(mut holder) = started.map(Victim) else { return eprintln!("did not run: no python3 here") };
    let mut line = String::new();
    std::io::BufRead::read_line(&mut std::io::BufReader::new(holder.0.stdout.take().unwrap()), &mut line).unwrap();
    let port = line.trim();
    let mut other = Victim::new();
    let other_boot = format!("{}:1:{}", other.0.id(), boot());
    for marks in [String::new(), format!(" {other_boot}")] {
        let said = said(&["sh"], &format!("look {port}{marks}"));
        assert!(runs(&mut holder.0) && runs(&mut other.0), "{said}");
        assert!(said.contains(&format!("port {port} held")) && !said.contains("ended"), "{said}");
    }
}

/// A true mark is no reason by itself: a port that nobody has, or that
/// another user has, is not freed by the end of our session.
#[test]
fn a_session_is_left_alone_where_this_user_has_not_the_port() {
    let mut victim = Victim::new();
    let mut ports = vec![1];
    let table = std::fs::read_to_string("/proc/net/tcp").unwrap();
    let foreign = table.lines().skip(1).find_map(|line| {
        let words: Vec<&str> = line.split_whitespace().collect();
        let other = words[3] == "0A" && words[7].parse() != Ok(uid(std::process::id()).unwrap());
        other.then(|| u16::from_str_radix(words[1].split(':').nth(1).unwrap(), 16).unwrap())
    });
    ports.extend(foreign);
    for port in ports {
        let said = said(&["sh"], &format!("look {port} {}", victim.mark()));
        assert!(runs(&mut victim.0) && !said.contains("ended"), "port {port}: {said}");
    }
}

/// A process of another user is not ours, whatever a mark says: not for a
/// user, and not for root, who could end it.
#[test]
fn a_process_of_another_user_is_not_ended() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let mine = uid(std::process::id());
    let others = std::fs::read_dir("/proc").unwrap().filter_map(|e| e.ok()?.file_name().to_str()?.parse::<u32>().ok());
    // Not 1: no mark names it.
    if let Some(pid) = others.filter(|pid| *pid > 1).find(|pid| uid(*pid).is_some() && uid(*pid) != mine) {
        let mark = format!("{pid}:{}:{}", start(pid).unwrap(), boot());
        let said = said(&["sh"], &format!("look {port} {mark}"));
        assert!(said.contains(&format!("gone {mark}")), "{said}");
    }
    if mine == Some(0) || !root() {
        return;
    }
    // Root has a port, and the mark names a process of this user.
    let program = "import socket,time; s=socket.create_server(('127.0.0.1',0)); print(s.getsockname()[1],flush=True); time.sleep(20)";
    let held = Command::new("sudo").args(["-n", "python3", "-c", program]).stdout(Stdio::piped()).spawn();
    let Ok(mut held) = held else { return };
    let mut line = String::new();
    std::io::BufRead::read_line(&mut std::io::BufReader::new(held.stdout.take().unwrap()), &mut line).unwrap();
    let mut victim = Victim::new();
    let mut command = Command::new("sudo");
    command.args(["-n", "sh", "-s", "look", line.trim(), &victim.mark()]);
    let said = run(command);
    assert!(runs(&mut victim.0), "root ended a process of another user: {said}");
    assert!(said.contains(&format!("gone {}", victim.mark())) && said.contains("held 0 root"), "{said}");
    // It ends by itself; nobody waits for it.
    std::thread::spawn(move || held.wait());
}

/// A program named `name` whose command line is `title`, as the parent of the
/// script's shell.
struct Parent(PathBuf);

impl Parent {
    fn new() -> Parent {
        let dir = std::env::temp_dir().join(format!("podssh-held-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for name in ["sshd", "sshd-session", "other"] {
            std::os::unix::fs::symlink("/bin/bash", dir.join(name)).unwrap();
        }
        Parent(dir)
    }

    fn mark(&self, name: &str, title: &str) -> String {
        let mut command = Command::new(self.0.join(name));
        run_as(&mut command, title);
        run(command)
    }
}

/// `sh` is a child, and not in the place of it.
fn run_as(command: &mut Command, title: &str) {
    command.arg0(title).args(["-c", "sh -s mark; :"]);
}

impl Drop for Parent {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Only the parent that is a session of sshd gets a mark: not the server,
/// which each session of the machine hangs on, not the part that root keeps,
/// and no other program, whatever it calls itself.
#[test]
fn only_a_session_of_sshd_is_marked() {
    if !std::path::Path::new("/bin/bash").exists() {
        return eprintln!("did not run: no bash here");
    }
    let parent = Parent::new();
    let rows = [
        ("sshd", "sshd: agent@notty", true),
        ("sshd", "sshd: agent@pts/0,pts/1", true),
        ("sshd-session", "sshd-session: agent@notty", true),
        ("sshd", "sshd: /usr/sbin/sshd -D [listener] 0 of 10-100 startups", false),
        ("sshd", "sshd: /usr/sbin/sshd -f /home/me@work/config [listener] 0 of 10-100 startups", false),
        ("sshd", "sshd: me@work [priv]", false),
        ("sshd-session", "sshd-session: me@work [priv]", false),
        ("sshd", "sshd: me@work [net]", false),
        ("sshd", "sshd: me@work [accepted]", false),
        ("sshd", "/usr/sbin/sshd -D -o User=me@work", false),
        ("other", "other: agent@notty", false),
        ("other", "sshd: agent@notty", false),
    ];
    for (name, title, is) in rows {
        let said = parent.mark(name, title);
        assert_eq!(said.starts_with("mark "), is, "{name}, {title:?}: {said}");
        assert_eq!(said.starts_with("none "), !is, "{name}, {title:?}: {said}");
    }
    // The session of root, or of a server that keeps its root, and a shell of
    // this user in it.
    let me = uid(std::process::id()).unwrap().to_string();
    if me == "0" || !root() {
        return;
    }
    let start = r#"exec -a "sshd: agent@notty" "$1" -c "setpriv --reuid $2 --regid $2 --clear-groups sh -s mark; :""#;
    let mut command = Command::new("sudo");
    command.args(["-n", "bash", "-c", start, "x", parent.0.join("sshd").to_str().unwrap(), &me]);
    let said = run(command);
    assert!(said.starts_with("none "), "the process of another user: {said}");
}
