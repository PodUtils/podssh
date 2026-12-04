//! A box of podvm on the jump host as a target (T-1085, GitHub #373):
//! `podssh ssh -J HOST podvm://BOX` and OpenSSH's `-W podvm/BOX:PORT`,
//! where HOST is `podssh serve` and finds the box's link by `podvm inspect`
//! (podvm's contract, its answer to podssh's COORD-163).
//!
//! podvm is a stand-in here: a shell script on serve's PATH that answers
//! `podvm inspect -f '{{json .PodLink}}' BOX` for a few boxes, and Unix
//! sockets in a scratch directory in the place of the box's two links. The
//! `PortSocket` stand-in reads `PORT\n`, then answers `ok` and runs the
//! guest's service (`podssh serve --stdio` on port 22, an echo on 7), or
//! `error: WHY` and closes, as podvm does.
//!
//! - OpenSSH's client (software that podssh did not write), with `podssh
//!   serve --stdio` as its ProxyCommand, carries `-W podvm/BOX:PORT` both
//!   ways, with each half-close, by `PortSocket`, and by `Socket` where
//!   podvm names no `PortSocket`. Each fault reaches it as the channel's
//!   reason after `connect failed`: podvm's `error:` line, a stopped box,
//!   an answer that is no JSON, an unknown box, and no podvm on the PATH.
//! - podssh's own client logs in through `podssh serve --listen` to the
//!   box's sshd and runs a command there; the box's key is filed under
//!   `podvm/BOX`.

#![cfg(unix)]

mod serve_kit;

use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use serve_kit::{have_openssh, keygen, openssh_with, podssh_env, run, scratch, BIN};

/// The variables that would steer a run to a proxy or an agent.
const STEERING: &[&str] =
    &["https_proxy", "HTTPS_PROXY", "all_proxy", "ALL_PROXY", "no_proxy", "NO_PROXY", "SSH_AUTH_SOCK", "DISPLAY"];

const MARKER: &str = "PODVM-BOX-MARKER";

/// The guest's ports that the stand-in serves: its sshd, and an echo.
const SSHD: &str = "22";
const ECHO: &str = "7";

/// The test's PATH, with `bin` first where it is given.
fn path_with(bin: Option<&Path>) -> String {
    let path = std::env::var("PATH").unwrap_or_default();
    match bin {
        Some(bin) => format!("{}:{path}", bin.display()),
        None => path,
    }
}

/// Whether a program `name` is on the test's own PATH.
fn on_path(name: &str) -> bool {
    std::env::split_paths(&path_with(None)).any(|dir| dir.join(name).is_file())
}

/// The stand-in of podvm in `bin`: it checks its words, then answers for
/// the boxes `dev` (both links), `plain` (`Socket` alone, port 7),
/// `stopped` (null), `broken` (no JSON); each other box is unknown (1).
fn stand_in(bin: &Path, port_socket: &Path, socket: &Path) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::create_dir_all(bin).unwrap();
    let (p, s) = (port_socket.display(), socket.display());
    let script = format!(
        "#!/bin/sh\n\
         [ \"$1|$2|$3\" = 'inspect|-f|{{{{json .PodLink}}}}' ] || {{ echo \"wrong words: $*\" >&2; exit 9; }}\n\
         case \"$4\" in\n\
         dev) echo '{{\"Port\":22,\"PortSocket\":\"{p}\",\"Socket\":\"{s}\"}}' ;;\n\
         plain) echo '{{\"Port\":7,\"PortSocket\":null,\"Socket\":\"{s}\"}}' ;;\n\
         stopped) echo '{{\"Port\":null,\"PortSocket\":null,\"Socket\":null}}' ;;\n\
         broken) echo 'not json' ;;\n\
         *) echo \"Error: no such box: $4\" >&2; exit 1 ;;\n\
         esac\n"
    );
    let path = bin.join("podvm");
    std::fs::write(&path, script).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// All that comes until the half-close, then `echo:` and those bytes back.
fn echo(mut conn: UnixStream) {
    let mut got = Vec::new();
    if conn.read_to_end(&mut got).is_ok() {
        let _ = conn.write_all(b"echo:");
        let _ = conn.write_all(&got);
    }
}

/// The guest's sshd on `conn`: `podssh serve --stdio`, as inetd runs one.
fn sshd(conn: UnixStream, home: &Path) {
    let Ok(input) = conn.try_clone() else { return };
    let mut cmd = Command::new(BIN);
    cmd.args(["serve", "--stdio", "--authorized-keys"]).arg(home.join("id.pub"));
    cmd.stdin(Stdio::from(std::os::fd::OwnedFd::from(input)))
        .stdout(Stdio::from(std::os::fd::OwnedFd::from(conn)))
        .stderr(Stdio::null());
    podssh_env(&mut cmd, home);
    if let Ok(mut child) = cmd.spawn() {
        std::thread::spawn(move || child.wait());
    }
}

/// podvm's two links of the box in stand-ins: `PortSocket` asks the port
/// and answers as podvm does; `Socket` is an echo at once.
fn links(port_socket: &Path, socket: &Path, home: &Path) {
    let asked = UnixListener::bind(port_socket).unwrap();
    let home = home.to_path_buf();
    std::thread::spawn(move || {
        for mut conn in asked.incoming().map_while(Result::ok) {
            let home = home.clone();
            std::thread::spawn(move || {
                let mut line = Vec::new();
                let mut byte = [0u8; 1];
                while conn.read(&mut byte).unwrap_or(0) == 1 && byte[0] != b'\n' && line.len() < 32 {
                    line.push(byte[0]);
                }
                let port = String::from_utf8_lossy(&line).into_owned();
                match port.as_str() {
                    SSHD | ECHO => {
                        let _ = conn.write_all(b"ok\n");
                        if port == SSHD {
                            sshd(conn, &home);
                        } else {
                            echo(conn);
                        }
                    }
                    _ => {
                        let why = format!("error: the guest refused 127.0.0.1:{port}: Connection refused\n");
                        let _ = conn.write_all(why.as_bytes());
                    }
                }
            });
        }
    });
    let plain = UnixListener::bind(socket).unwrap();
    std::thread::spawn(move || {
        for conn in plain.incoming().map_while(Result::ok) {
            std::thread::spawn(move || echo(conn));
        }
    });
}

/// A scratch box: the key, podvm's stand-in in `bin` and its two links. The
/// links sit in a short directory of `/tmp`, as macOS's TMPDIR is too long
/// for a socket's path.
fn a_box(tag: &str) -> (serve_kit::Scratch, PathBuf, serve_kit::Scratch) {
    let dir = scratch(tag);
    keygen(&dir.0, &dir.0.join("id"));
    let short = serve_kit::Scratch(PathBuf::from(format!("/tmp/pv-{tag}-{}", std::process::id())));
    let _ = std::fs::remove_dir_all(&short.0);
    std::fs::create_dir_all(&short.0).unwrap();
    let (port_socket, socket) = (short.0.join("link-port.sock"), short.0.join("link.sock"));
    let bin = dir.0.join("bin");
    stand_in(&bin, &port_socket, &socket);
    links(&port_socket, &socket, &dir.0);
    (dir, bin, short)
}

/// One table: OpenSSH's `-W` through `podssh serve --stdio` to each port
/// of each box, to its bytes back, or the reason of serve's refusal.
#[test]
fn openssh_reaches_a_box_of_podvm_through_serve_or_hears_why_not() {
    if !have_openssh() {
        eprintln!("did not run: no OpenSSH client here");
        return;
    }
    let (dir, bin, _links) = a_box("podvm-openssh");
    let key = dir.0.join("id");
    // Whether podvm's stand-in is on serve's PATH, the target, and what comes back.
    #[rustfmt::skip]
    let table: &[(bool, &str, Result<&str, &str>)] = &[
        (true, "podvm/dev:7", Ok("echo:ping\n")),
        (true, "podvm/plain:7", Ok("echo:ping\n")),
        (true, "podvm/dev:9", Err("connect failed: podssh serve: podvm/dev:9: podvm: the guest refused 127.0.0.1:9: Connection refused")),
        (true, "podvm/plain:22", Err("podvm/plain:22: podvm links port 7 of this box alone")),
        (true, "podvm/stopped:22", Err("podvm/stopped:22: podvm has no link into this box")),
        (true, "podvm/broken:22", Err("podvm/broken:22: podvm inspect broken: its answer is not JSON")),
        (true, "podvm/nobox:22", Err("podvm/nobox:22: podvm inspect nobox: exit status: 1: Error: no such box: nobox")),
        (false, "podvm/dev:7", Err("podvm/dev:7: podvm is not on serve's PATH")),
    ];
    for (with_podvm, target, want) in table {
        if !with_podvm && on_path("podvm") {
            eprintln!("{target}: did not run: this host has a podvm of its own on PATH");
            continue;
        }
        let mut cmd = openssh_with(&dir.0, &key, "accept-new", "", &["-W", target], &[]);
        cmd.env("PATH", path_with(with_podvm.then_some(bin.as_path())));
        let (code, out, err) = run(cmd, Some(b"ping\n".to_vec()));
        match want {
            Ok(back) => {
                assert_eq!(code, Some(0), "{target}: {err}");
                assert_eq!(String::from_utf8_lossy(&out), *back, "{target}: {err}");
            }
            Err(says) => {
                assert_eq!(code, Some(255), "{target}: {err}");
                assert!(err.contains(says), "{target}: {err}");
            }
        }
    }
}

/// `podssh ssh ARGS` in the scratch `home`, with no ssh_config and no proxy.
fn podssh_ssh(home: &Path, args: &[String]) -> Command {
    let mut cmd = Command::new(BIN);
    cmd.arg("ssh").args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    podssh_env(&mut cmd, home);
    cmd.env("PODSSH_SSH_CONFIG", "none");
    for name in STEERING {
        cmd.env_remove(name);
    }
    cmd
}

/// serve on `127.0.0.1:0` with `path` as its PATH, and the port that its
/// line names.
fn listen_serve(home: &Path, path: &str) -> (Child, u16) {
    let mut cmd = Command::new(BIN);
    cmd.args(["serve", "--listen", "127.0.0.1:0", "--authorized-keys"])
        .arg(home.join("id.pub"))
        .env("PATH", path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    podssh_env(&mut cmd, home);
    let mut child = cmd.spawn().expect("podssh serve starts");
    let err = child.stderr.take().unwrap();
    let (tx, rx) = mpsc::channel();
    // The reader goes on after the port, so that serve never blocks on a full pipe.
    std::thread::spawn(move || {
        for line in BufReader::new(err).lines().map_while(Result::ok) {
            let _ = tx.send(line);
        }
    });
    let mut seen = Vec::new();
    while let Ok(line) = rx.recv_timeout(Duration::from_secs(30)) {
        if let Some(rest) = line.split("listening on 127.0.0.1:").nth(1) {
            let port = rest.split(':').next().unwrap().parse().expect("a port in serve's line");
            return (child, port);
        }
        seen.push(line);
    }
    let _ = child.kill();
    let _ = child.wait();
    panic!("serve named no port within 30 s: {seen:?}");
}

fn stop(mut child: Child) {
    // SIGTERM is serve's clean stop (T-117); a kill only where it did not end.
    // SAFETY: kill(2) of the child that this test started.
    unsafe { libc::kill(child.id() as i32, libc::SIGTERM) };
    for _ in 0..100 {
        if child.try_wait().ok().flatten().is_some() {
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let _ = child.kill();
    let _ = child.wait();
}

#[test]
fn podssh_jumps_to_a_box_of_podvm_and_runs_a_command_there() {
    let (dir, bin, _links) = a_box("podvm-jump");
    let (jump, jump_port) = listen_serve(&dir.0, &path_with(Some(&bin)));
    let args: Vec<String> = [
        "--direct".to_string(),
        "-i".into(),
        dir.0.join("id").display().to_string(),
        "-o".into(),
        "IdentitiesOnly=yes".into(),
        "-o".into(),
        "BatchMode=yes".into(),
        "-o".into(),
        "StrictHostKeyChecking=accept-new".into(),
        "-o".into(),
        format!("UserKnownHostsFile={}", dir.0.join("known_hosts").display()),
        "-J".into(),
        format!("anyone@127.0.0.1:{jump_port}"),
        "podvm://anyone@dev".into(),
        "echo".into(),
        MARKER.into(),
    ]
    .into();
    let (code, out, err) = run(podssh_ssh(&dir.0, &args), None);
    let known = std::fs::read_to_string(dir.0.join("known_hosts")).unwrap_or_default();
    stop(jump);
    assert_eq!(code, Some(0), "{err}");
    assert!(String::from_utf8_lossy(&out).contains(MARKER), "{err}");
    // The box's key is filed under its own name, beside the hop's.
    assert!(known.lines().any(|line| line.starts_with("podvm/dev ")), "{known}");
    assert!(known.contains(&format!("[127.0.0.1]:{jump_port}")), "{known}");
}
