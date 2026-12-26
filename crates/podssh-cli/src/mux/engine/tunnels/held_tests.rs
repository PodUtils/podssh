use super::*;

const BOOT: &str = "0a1b2c3d-0000-4000-8000-000000000000";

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
    assert_eq!(marks.dead(&[80]), [(mark(101, 7), vec![80])]);
    // Each with its own ports: another one's port is no reason to end it.
    let dead = marks.dead(&[80, 81, 82]);
    assert_eq!(asking(&[80, 81, 82], &dead), format!("look 80,81,82 80@101:7:{BOOT} 81@103:7:{BOOT}"));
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

/// The script itself, on real processes. Each condition of the proof has a
/// process here that meets all the others: with the condition taken out of
/// the script, its test fails.
#[cfg(target_os = "linux")]
#[path = "script_tests.rs"]
mod script;
