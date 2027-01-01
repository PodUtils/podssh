//! What a home says where it cannot do what was asked, and that it ends: a
//! name that no machine has, a port of another program, a listener that is
//! turned off, a machine that is away, a directory that takes no new file.
#![cfg(target_os = "linux")]

mod mux_home_kit;

use std::io::{Read, Write};
use std::net::TcpListener;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use mux_home_kit::{read, wait, Lab};
use podssh_cli::mux::home::place::{self, Home, Who};

const SOON: Duration = Duration::from_secs(20);

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// A word that no machine has is a slip: no command goes anywhere, and no
/// advice sends it to a host by that name. A damaged registry is said as that.
#[test]
fn a_name_that_no_machine_has_is_said_by_each_command() {
    let Some(lab) = Lab::new(1) else { return };
    lab.start();
    let file = lab.dir.join("result").display().to_string();
    for words in [&["exec", "--result", &file, "nosuch", "true"][..], &["check", "nosuch"], &["connect", "nosuch"]] {
        let out = lab.typed(words, b"");
        let err = text(&out.stderr);
        assert_eq!(out.status.code(), Some(78), "{words:?}: {err}");
        assert!(err.contains("no machine \"nosuch\" in this home") && !err.contains("mux start"), "{words:?}: {err}");
    }
    let result: serde_json::Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    assert_eq!((&result["reason_code"], &result["sent"]), (&"no_such_machine".into(), &false.into()));
    let registry = std::fs::read(lab.home.registry()).unwrap();
    std::fs::write(lab.home.registry(), "{\"broken").unwrap();
    let out = lab.typed(&["exec", "m1", "true"], b"");
    std::fs::write(lab.home.registry(), registry).unwrap();
    assert!(out.status.code() == Some(78) && text(&out.stderr).contains("is damaged"), "{}", text(&out.stderr));
}

/// `connect` whose stream ends on the mux's side, while its client is there: a
/// failure, with the code of its cause while no byte moved, and else 74. One
/// whose stdout takes no more says that.
#[test]
fn a_stream_that_the_mux_ends_is_a_failure_of_connect() {
    let Some(lab) = Lab::new(1) else { return };
    let still = lab.program_way("still.sh", "exec sleep 600\n");
    lab.put(&["add", "away", "--host-key", &lab.key(&lab.dir)], &still);
    lab.good(&["start", "--all"]);
    wait("m1 is up", SOON, || (lab.machine("m1")["state"] == "up").then_some(()));
    let connect = |words: &[&str], out: Stdio| {
        let mut cmd = Command::new(mux_home_kit::program());
        cmd.args(["mux", "connect", "--home"]).arg(&lab.home.dir).args(words);
        cmd.stdin(Stdio::piped()).stdout(out).stderr(Stdio::piped()).spawn().unwrap()
    };
    let ended = |child: std::process::Child, said: &str| {
        let out = child.wait_with_output().unwrap();
        let err = text(&out.stderr);
        assert!(err.contains(said), "{err}");
        (out.status.code(), err.contains("[cause: "))
    };

    let mut silent = connect(&["--wait", "2", "away"], Stdio::piped());
    let _open = silent.stdin.take();
    assert_eq!(ended(silent, "the mux ended the stream"), (Some(69), false));

    let mut full = connect(&["m1"], std::fs::OpenOptions::new().write(true).open("/dev/full").unwrap().into());
    let mut stdin = full.stdin.take().unwrap();
    stdin.write_all(b"SSH-2.0-a_client\r\n").unwrap();
    assert_eq!(ended(full, "stdout could not be written"), (Some(74), true));

    let mut cut = connect(&["m1"], Stdio::piped());
    let mut stdin = cut.stdin.take().unwrap();
    stdin.write_all(b"SSH-2.0-a_client\r\n").unwrap();
    cut.stdout.as_mut().unwrap().read_exact(&mut [0; 8]).unwrap();
    lab.good(&["stop", "--all"]);
    assert_eq!(ended(cut, "the mux ended the stream"), (Some(74), true));
}

/// A `-L` with no address is up only with both loopback addresses: a client
/// of `localhost` would else reach the program that has one of them.
#[test]
fn a_local_tunnel_waits_for_a_port_that_another_program_has() {
    let Some(lab) = Lab::new(1) else { return };
    lab.start();
    let holder = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = holder.local_addr().unwrap().port();
    let spec = format!("{port}:127.0.0.1:{}", lab.port());
    let added = lab.good(&["tunnel", "add", "m1", "-L", &spec]);
    let row = &added["tunnel"];
    assert_eq!(
        (&row["up"], &row["state"], &row["reason_code"]),
        (&false.into(), &"refused".into(), &"port_held".into())
    );
    drop(holder);
    wait("the tunnel has the port", SOON, || (lab.good(&["tunnel", "list"])["tunnels"][0]["up"] == true).then_some(()));
}

/// `PODSSH_LISTEN=no` refuses a listener of this host also where the process
/// that would listen runs already; one of the far side is none.
#[test]
fn a_tunnel_that_listens_here_is_refused_where_listeners_are_off() {
    let Some(lab) = Lab::new(1) else { return };
    lab.start();
    let spec = format!("{}:localhost:{}", lab.forward_port(), lab.port());
    for (words, code) in [
        (["tunnel", "add", "m1", "-L", "1:h:1"], 78),
        (["tunnel", "add", "m1", "-D", "1080"], 78),
        (["tunnel", "add", "m1", "-R", spec.as_str()], 0),
    ] {
        let (got, value) = read(&lab.command(&words).env("PODSSH_LISTEN", "no").output().unwrap());
        assert_eq!(got, code, "{words:?}: {value}");
    }
    assert_eq!(lab.good(&["tunnel", "list"])["tunnels"].as_array().unwrap().len(), 1);
}

/// Stock ssh through the block of `ssh-config --wait` ends where the machine
/// is away.
#[test]
fn a_stock_client_of_a_machine_that_is_away_has_a_limit() {
    let Some(lab) = Lab::new(1) else { return };
    lab.add("away", &[]);
    lab.put(&["change", "away"], &["--direct", "-F", "none", "-p", "1", "nobody@127.0.0.1"].map(String::from));
    lab.good(&["start", "--all"]);
    let out = lab.typed(&["ssh-config", "--wait", "3", "away", "box"], b"");
    let block = text(&out.stdout);
    assert!(out.status.success() && block.contains("--wait 3"), "{block}{}", text(&out.stderr));
    let config = lab.dir.join("ssh_config");
    std::fs::write(&config, block).unwrap();
    let began = Instant::now();
    let mut ssh = Command::new("ssh");
    ssh.arg("-F").arg(&config).args(["box", "true"]).env("HOME", &lab.dir).stdin(Stdio::null());
    let out = ssh.output().unwrap();
    let (code, took, err) = (out.status.code(), began.elapsed(), text(&out.stderr));
    assert_eq!(code, Some(255), "{err}");
    assert!(took > Duration::from_secs(2) && took < Duration::from_secs(15), "{took:?}: {err}");
    assert!(err.contains("no session within 3 s"), "{err}");
}

/// A home that does not run is started once by many stock clients of its
/// machines, and one that somebody stopped is not.
#[test]
fn forty_stock_clients_start_a_home_once_and_none_that_was_stopped() {
    let Some(lab) = Lab::new(1) else { return };
    let out = lab.typed(&["ssh-config", "m1"], b"");
    let block = text(&out.stdout);
    assert!(out.status.success() && !block.contains("--start"), "{block}{}", text(&out.stderr));
    let config = lab.dir.join("ssh_config");
    std::fs::write(&config, block).unwrap();
    let ssh = |command: &str| {
        let mut ssh = Command::new("ssh");
        ssh.arg("-F").arg(&config).args(["m1", command]).env("HOME", &lab.dir).env_remove("PODSSH_MUX_HOME");
        ssh.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        ssh
    };
    let all: Vec<_> = (0..40).map(|n| ssh(&format!("echo {n}")).spawn().unwrap()).collect();
    for (n, ssh) in all.into_iter().enumerate() {
        let out = ssh.wait_with_output().unwrap();
        assert_eq!((out.status.code(), text(&out.stdout)), (Some(0), format!("{n}\n")), "{}", text(&out.stderr));
    }
    let (guard, machines) = (lab.pid(Who::Guard), lab.pid(Who::All));
    let mut run = lab.processes();
    run.sort_unstable();
    let mut wanted = [guard, machines];
    wanted.sort_unstable();
    assert_eq!(run, wanted, "a guard and one process");
    for (stop, start) in [(&["stop", "m1"][..], &["start", "m1"][..]), (&["stop", "--all"], &["start", "--all"])] {
        lab.good(stop);
        let out = ssh("true").output().unwrap();
        let err = text(&out.stderr);
        assert!(out.status.code() == Some(255) && err.contains("m1 was stopped"), "{stop:?}: {err}");
        lab.good(start);
        assert_eq!(ssh("true").output().unwrap().status.code(), Some(0), "{start:?}");
    }
}

/// Where the directory takes no new file, as on a full disk, the record of a
/// process is written over the one before, and a mark needs no words.
#[test]
fn a_record_is_written_where_no_new_file_can_be() {
    use std::os::unix::fs::PermissionsExt;
    // SAFETY: geteuid cannot fail.
    if unsafe { libc::geteuid() } == 0 {
        return eprintln!("did not run: root writes in each directory");
    }
    let dir = std::env::temp_dir().join(format!("podssh-room-{:016x}", rand::random::<u64>()));
    let home = Home::open(&dir, true).unwrap();
    home.write_record(Who::Guard, 1_000_000).unwrap();
    let shut = |mode| std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(mode)).unwrap();
    shut(0o500);
    let wrote = home.write_record(Who::Guard, 2);
    let (record, marked) = (home.read_record(Who::Guard), place::mark(&home.stopped()));
    shut(0o700);
    assert_eq!((wrote.is_ok(), record.unwrap()["taken_ms"].as_u64()), (true, Some(2)));
    assert!(marked.is_err() && !home.stopped().exists());
    place::mark(&home.stopped()).unwrap();
    place::mark(&home.stopped()).unwrap();
    assert!(home.stopped().exists());
    std::fs::remove_dir_all(&dir).unwrap();
}
