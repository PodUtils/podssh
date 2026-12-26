use std::io::Write;
use std::net::TcpListener;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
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

/// The port that `child` says first.
fn port_of(child: &mut Child) -> u16 {
    let mut line = String::new();
    std::io::BufRead::read_line(&mut std::io::BufReader::new(child.stdout.take().unwrap()), &mut line).unwrap();
    line.trim().parse().unwrap()
}

/// A program that listens on a port of its own and says which, after `first`.
fn listens(first: &str) -> String {
    format!(
        "import ctypes,os,socket,subprocess,sys,time; {first}; s=socket.create_server(('127.0.0.1',0)); \
         print(s.getsockname()[1],flush=True); time.sleep(60)"
    )
}

/// A process of this test, which ends with it.
struct Victim(Child);

impl Victim {
    fn new() -> Victim {
        Victim(Command::new("sleep").arg("60").spawn().unwrap())
    }

    /// python3 as a program of the name `name` with the title `title`, which
    /// runs `program`; None where there is no python3.
    fn named(name: &str, title: &str, program: &str) -> Option<Victim> {
        let python = Path::new("/usr/bin/python3");
        if !python.exists() {
            eprintln!("did not run: no python3 here");
            return None;
        }
        let dir =
            std::env::temp_dir().join(format!("podssh-held-{}-{:08x}", std::process::id(), rand::random::<u32>()));
        std::fs::create_dir_all(&dir).unwrap();
        std::os::unix::fs::symlink(python, dir.join(name)).unwrap();
        let mut command = Command::new(dir.join(name));
        command.arg0(title).args(["-S", "-c", program]).stdout(Stdio::piped());
        let started = command.spawn().unwrap();
        // It is that program by now: a spawn returns after the exec.
        std::fs::remove_dir_all(&dir).unwrap();
        Some(Victim(started))
    }

    /// A session of sshd as the script sees one, with a port of its own.
    fn session(first: &str) -> Option<(Victim, u16)> {
        let mut victim = Victim::named("sshd", SESSION, &listens(first))?;
        let port = port_of(&mut victim.0);
        Some((victim, port))
    }

    fn mark(&self) -> String {
        mark_of(self.0.id())
    }
}

fn mark_of(pid: u32) -> String {
    format!("{pid}:{}:{}", start(pid).unwrap(), boot())
}

const SESSION: &str = "sshd: agent@notty";
/// As the kernel does with a session of a server that root runs: its files are
/// hidden from its user.
const HIDDEN: &str = "ctypes.CDLL(None).prctl(4,0,0,0,0)";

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
    for shell in [&["dash"][..], &["bash"], &["busybox", "sh"]] {
        if Command::new(shell[0]).args(&shell[1..]).args(["-c", ":"]).stderr(Stdio::null()).status().is_err() {
            eprintln!("did not run: no {shell:?} here");
            continue;
        }
        let Some((mut victim, port)) = Victim::session("0") else { return };
        let (pid, began) = (victim.0.id(), start(victim.0.id()).unwrap());
        for other in [format!("{pid}:{}:{}", began + 1, boot()), format!("{pid}:{began}:{}", super::BOOT)] {
            let said = said(shell, &format!("look {port} {port}@{other}"));
            assert!(runs(&mut victim.0), "{shell:?}: {other} ended {pid}: {said}");
            assert!(said.contains(&format!("gone {other}")), "{shell:?}: {said}");
            assert!(said.contains(&format!("port {port} held")) && said.contains(&format!(" {pid} ")), "{said}");
        }
        let mark = victim.mark();
        let own = said(shell, &format!("look {port} {port}@{mark}"));
        assert!(own.contains(&format!("ended {mark}\nport {port} free")), "{shell:?}: {own}");
        assert!(victim.0.wait().unwrap().code().is_none(), "a signal ended it");
    }
}

/// Who has the port is never ended for that: with no mark of ours nobody is.
/// It is a program of the same user here, with the port and all.
#[test]
fn who_has_the_port_is_not_ended_without_a_mark() {
    let Some((mut holder, port)) = Victim::session("0") else { return };
    let mut other = Victim::new();
    let other_boot = format!("{port}@{}:1:{}", other.0.id(), boot());
    for marks in [String::new(), format!(" {other_boot}")] {
        let said = said(&["sh"], &format!("look {port}{marks}"));
        assert!(runs(&mut holder.0) && runs(&mut other.0), "{said}");
        assert!(said.contains(&format!("port {port} held")) && !said.contains("ended"), "{said}");
    }
}

/// A true mark is no reason by itself: the session that it names must have the
/// port, and a program must be a session or a helper. One that has another
/// port of the same question is no holder of this one.
#[test]
fn only_the_process_that_has_the_port_is_ended() {
    let mut children = Vec::new();
    for first in ["0", HIDDEN] {
        let (Some((session, its)), Some((other, theirs))) = (Victim::session(first), Victim::session("0")) else {
            return;
        };
        children.extend([(session, its, first), (other, theirs, "0")]);
    }
    let port = |n: usize| children[n].1;
    let mark = |n: usize| children[n].0.mark();
    // The port asked for is another's, who shows its files; and one of the two
    // questions is about a port that the marked one has not.
    for (n, holder) in [(0, 1), (2, 3), (1, 0), (1, 2)] {
        for words in [
            format!("look {} {}@{}", port(holder), port(holder), mark(n)),
            format!("look {},{} {}@{}", port(holder), port(n), port(holder), mark(n)),
        ] {
            let said = said(&["sh"], &words);
            assert!(!said.contains("ended") && !said.contains("gone"), "{words}: {said}");
            assert!(said.contains(&format!("port {} held", port(holder))), "{words}: {said}");
        }
    }
    // The program that has the port, and is neither.
    let mut plain = Victim::named("sshd", "/usr/sbin/sshd -D", &listens("0")).unwrap();
    let mut named = Victim::named("other", SESSION, &listens("0")).unwrap();
    for victim in [&mut plain, &mut named] {
        let port = port_of(&mut victim.0);
        let said = said(&["sh"], &format!("look {port} {port}@{}", victim.mark()));
        assert!(runs(&mut victim.0) && !said.contains("ended"), "{said}");
    }
    // Each is ended for the port that it has.
    for (mut victim, port, first) in children {
        let mark = victim.mark();
        let said = said(&["sh"], &format!("look {port} {port}@{mark}"));
        assert!(said.contains(&format!("ended {mark}\nport {port} free")), "{first}: {said}");
        assert!(victim.0.wait().unwrap().code().is_none(), "a signal ended it");
    }
}

/// A helper has the port in the place of its session: both are ended. Another
/// child of a session with that port is no helper.
#[test]
fn a_helper_is_ended_with_its_session() {
    for (title, ends) in [("podssh mux helper", true), ("podssh serve", false)] {
        let dir = std::env::temp_dir().join(format!("podssh-helper-{}-{ends}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // Also where this host has no python3, and the test ends here.
        let _goes = Goes(dir.clone());
        std::os::unix::fs::symlink("/usr/bin/python3", dir.join("podssh")).unwrap();
        // The words of the title are those of the command line; the program
        // comes on stdin.
        let words = title.split(' ').map(|word| format!("'{word}'")).collect::<Vec<_>>().join(",");
        let start = format!(
            "r,w=os.pipe(); os.write(w,{:?}.encode()); os.close(w); \
             kid=os.fork() or (os.dup2(r,0), os.execv({:?},['podssh','-S','-',{words}])); print(kid,flush=True); \
             time.sleep(60)",
            listens("0"),
            dir.join("podssh").display().to_string(),
        );
        let program = format!("import os,time; {start}");
        let Some(mut session) = Victim::named("sshd", SESSION, &program) else { return };
        let mut lines = std::io::BufRead::lines(std::io::BufReader::new(session.0.stdout.take().unwrap()));
        let mut said_first: Vec<u32> = (0..2).map(|_| lines.next().unwrap().unwrap().parse().unwrap()).collect();
        // The two write to one pipe, in any order; a pid of this host can be
        // smaller than a port.
        if parent_of(said_first[0]) != Some(session.0.id()) {
            said_first.swap(0, 1);
        }
        let [helper, port] = said_first[..] else { unreachable!() };
        let (one, two) = (session.mark(), mark_of(helper));
        let said = said(&["sh"], &format!("look {port} {port}@{one} {port}@{two}"));
        let both = said.contains(&format!("ended {one}")) && said.contains(&format!("ended {two}"));
        let none = !said.contains("ended") && runs(&mut session.0);
        assert!(if ends { both && said.contains(&format!("port {port} free")) } else { none }, "{title}: {said}");
        if !ends {
            // SAFETY: a child of this test's own process, which still runs.
            unsafe { libc::kill(helper as i32, libc::SIGKILL) };
        }
    }
}

/// A directory of a test, removed however the test ends.
struct Goes(std::path::PathBuf);

impl Drop for Goes {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The parent of process `pid`.
fn parent_of(pid: u32) -> Option<u32> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    stat.rsplit(") ").next()?.split(' ').nth(1)?.parse().ok()
}

/// A port that nobody has, or that another user has, is not freed by the end
/// of our session.
#[test]
fn a_session_is_left_alone_where_this_user_has_not_the_port() {
    let Some((mut victim, _)) = Victim::session(HIDDEN) else { return };
    let mut ports = vec![1];
    let table = std::fs::read_to_string("/proc/net/tcp").unwrap();
    let foreign = table.lines().skip(1).find_map(|line| {
        let words: Vec<&str> = line.split_whitespace().collect();
        let other = words[3] == "0A" && words[7].parse() != Ok(uid(std::process::id()).unwrap());
        other.then(|| u16::from_str_radix(words[1].split(':').nth(1).unwrap(), 16).unwrap())
    });
    ports.extend(foreign);
    for port in ports {
        let said = said(&["sh"], &format!("look {port} {port}@{}", victim.mark()));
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
        let said = said(&["sh"], &format!("look {port} {port}@{mark}"));
        assert!(said.contains(&format!("gone {mark}")), "{said}");
    }
    if mine == Some(0) || !root() {
        return;
    }
    // Root has a port, and the mark names a process of this user.
    let program = "import socket,time; s=socket.create_server(('127.0.0.1',0)); print(s.getsockname()[1],flush=True); time.sleep(20)";
    let held = Command::new("sudo").args(["-n", "python3", "-c", program]).stdout(Stdio::piped()).spawn();
    let Ok(mut held) = held else { return };
    let port = port_of(&mut held);
    let Some((mut victim, _)) = Victim::session("0") else { return };
    let mut command = Command::new("sudo");
    command.args(["-n", "sh", "-s", "look", &port.to_string(), &format!("{port}@{}", victim.mark())]);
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
