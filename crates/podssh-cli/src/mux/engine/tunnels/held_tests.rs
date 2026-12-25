use super::*;

const BOOT: &str = "1b80a3de-fbc8-4470-9010-4db739e0c4c9";

fn mark(pid: u32, start: u64) -> Mark {
    Mark::read(&format!("{pid}:{start}:{BOOT}")).unwrap()
}

/// A mark becomes words of a shell's command line: nothing else is one.
#[test]
fn only_a_pid_with_its_start_and_its_boot_is_a_mark() {
    let rows = [
        (format!("4242:700:{BOOT}"), true),
        (format!("0:700:{BOOT}"), false),
        (format!("1:700:{BOOT}"), false),
        (format!(":700:{BOOT}"), false),
        (format!("4242::{BOOT}"), false),
        (format!("-1:700:{BOOT}"), false),
        (format!("4242:700:{BOOT} 1"), false),
        ("4242:700:$(reboot)".into(), false),
        ("4242:700:".into(), false),
        ("4242:700".into(), false),
        (format!("{}:700:{BOOT}", "9".repeat(30)), false),
    ];
    for (text, is) in rows {
        assert_eq!(Mark::read(&text).is_some(), is, "{text}");
    }
}

/// Only the sessions of connections that ended here, and that may have the
/// port, are given to the script.
#[test]
fn a_session_is_dead_only_once_its_connection_ended_here() {
    let marks = Marks::default();
    for (number, port) in [(1, 80), (2, 80), (3, 81)] {
        marks.asks(number, port);
        marks.is(number, mark(number as u32 + 100, 7));
    }
    assert_eq!(marks.dead(&[80, 81]), []);
    assert!(marks.lives(2, 80) && !marks.lives(3, 81));
    marks.ended(1);
    marks.ended(3);
    assert_eq!(marks.dead(&[80]), [mark(101, 7)]);
    assert!(marks.left(81) && !marks.left(82) && marks.lives(9, 80));
    marks.gone(&[mark(101, 7), mark(103, 7)]);
    assert_eq!(marks.dead(&[80, 81]), []);
}

#[test]
fn what_the_machine_says_of_a_port_is_read() {
    let dead = [mark(4242, 700)];
    let text = format!(
        "motd of the shell\nended 4242:700:{BOOT}\ngone 5:6:{BOOT}\nport 80 free\nport 81 held 1000 agent 77 my prog\n\
         port 82 held 0 root - -\nport 83 held 1000 agent 4242 sshd\nport 84 unknown\nport x free\nend\n"
    );
    let answer = read(&text, &dead);
    assert_eq!(answer.gone, dead, "a mark that nobody asked about is not believed");
    let held = |ours, name: &str| Port::Held { ours, name: Some(name.into()) };
    let want = [
        (80, Port::Free),
        (81, held(false, "my prog (pid 77, user agent)")),
        (82, held(false, "another session or program of user root")),
        (83, held(true, "sshd (pid 4242, user agent)")),
        (84, Port::Unknown),
    ];
    assert_eq!(answer.ports, want.into());
    assert_eq!(read("", &dead), Answer::default());
}

/// The script itself, on processes of this test: what a mark does not name
/// exactly is never ended.
#[cfg(target_os = "linux")]
mod script {
    use std::io::Write;
    use std::process::{Child, Command, Stdio};

    use super::*;

    fn said(shell: &[&str], words: &str) -> String {
        let mut child = Command::new(shell[0])
            .args(&shell[1..])
            .arg("-s")
            .args(words.split(' '))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        child.stdin.take().unwrap().write_all(SCRIPT.as_bytes()).unwrap();
        String::from_utf8(child.wait_with_output().unwrap().stdout).unwrap()
    }

    /// The mark of `child`, as the script makes one.
    fn mark_of(child: &Child) -> (u32, u64, String) {
        let stat = std::fs::read_to_string(format!("/proc/{}/stat", child.id())).unwrap();
        let start = stat.rsplit(") ").next().unwrap().split(' ').nth(19).unwrap().parse().unwrap();
        let boot = std::fs::read_to_string("/proc/sys/kernel/random/boot_id").unwrap();
        (child.id(), start, boot.trim().to_string())
    }

    #[test]
    fn it_ends_the_process_of_the_mark_and_no_other() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let me = std::process::id();
        for shell in [&["dash"][..], &["bash"], &["busybox", "sh"]] {
            if Command::new(shell[0]).args(&shell[1..]).args(["-c", ":"]).stderr(Stdio::null()).status().is_err() {
                eprintln!("did not run: no {shell:?} here");
                continue;
            }
            let mut victim = Command::new("sleep").arg("60").spawn().unwrap();
            let (pid, start, boot) = mark_of(&victim);
            // Another start, another boot, and a process of another user.
            for other in [
                format!("{pid}:{}:{boot}", start + 1),
                format!("{pid}:{start}:{}", BOOT),
                format!("2:{start}:{boot}"),
            ] {
                let said = said(shell, &format!("look {port} {other}"));
                assert!(said.contains(&format!("gone {other}")), "{shell:?}: {said}");
                assert!(said.contains(&format!("port {port} held")), "{shell:?}: {said}");
                assert!(said.contains(&format!(" {me} ")), "it names this test as the holder: {said}");
                assert!(victim.try_wait().unwrap().is_none(), "{shell:?}: {other} ended {pid}");
            }
            // The true mark, but nobody has the port: no need to end it.
            let free = said(shell, &format!("look 1 {pid}:{start}:{boot}"));
            assert!(free.contains("port 1 free") && victim.try_wait().unwrap().is_none(), "{shell:?}: {free}");
            let own = said(shell, &format!("look {port} {pid}:{start}:{boot}"));
            assert!(own.contains(&format!("ended {pid}:{start}:{boot}")), "{shell:?}: {own}");
            assert!(victim.wait().unwrap().code().is_none(), "a signal ended it");
        }
    }

    /// A shell whose parent is no sshd gets no mark: here it is this test.
    #[test]
    fn a_parent_that_is_no_session_of_sshd_is_not_marked() {
        let said = said(&["sh"], "mark");
        assert!(said.starts_with("none ") && !said.contains("mark "), "{said}");
    }
}
