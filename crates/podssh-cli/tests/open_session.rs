//! `podssh open` in the shell of a `podssh ssh --allow-open` session (T-1185), against OpenSSH's
//! sshd, software that podssh did not write (`live_harness::sshd`), with a pty as the terminal.
//! The shell types `podssh open http://localhost:PORT/...`, or runs a program that calls
//! `$BROWSER URL`, or does either inside tmux with `allow-passthrough on`; a stand-in `xdg-open`
//! on the client's PATH records what it is given, and the forward of PORT is looked at on the
//! client. The host and the client are one machine here, so the forward's port is free of any
//! service, and what the test sees is the listener that accepts: a byte that crosses needs a
//! host of its own. A port that a program here holds is refused and opens nothing. A host with
//! no sshd, or no tmux for its case, skips with a line, as its neighbours do. Linux alone:
//! `pty_harness` uses `ptsname_r`, which macOS lacks, as the other tests of a pty do.
#![cfg(target_os = "linux")]

mod cleanup;
mod live_harness;
mod pty_harness;

use std::net::{TcpListener, TcpStream};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const LIMIT: Duration = Duration::from_secs(20);

/// A server, a key and a client in a pty that runs the shell of `--allow-open`.
struct Session {
    dir: PathBuf,
    pty: pty_harness::Pty,
    _sshd: live_harness::sshd::Sshd,
}

/// A fresh directory, removed when the test ends.
fn scratch(tag: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().subsec_nanos();
    let dir = std::env::temp_dir().join(format!("podssh-open-session-{tag}-{}-{nanos}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    cleanup::at_test_end(&dir);
    dir
}

/// A port that nothing here listens on now.
fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

/// A program of `bin/` that appends its first argument to `opened`: the opener of the client.
fn stand_in_opener(dir: &Path) -> PathBuf {
    let bin = dir.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let program = bin.join("xdg-open");
    let opened = dir.join("opened");
    std::fs::write(&program, format!("#!/bin/sh\nprintf '%s\\n' \"$1\" >> '{}'\n", opened.display())).unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    bin
}

/// The session at its prompt, or `None`, said, where no sshd runs here.
fn start(tag: &str) -> Option<Session> {
    let dir = scratch(tag);
    let bin = env!("CARGO_BIN_EXE_podssh");
    if bin.contains(char::is_whitespace) || dir.to_string_lossy().contains(char::is_whitespace) {
        eprintln!("did not run: a path with a space, which BROWSER would split");
        return None;
    }
    let key = dir.join("id");
    let made = Command::new(bin)
        .args(["keygen", "-q", "-t", "ed25519", "-N", "", "-f"])
        .arg(&key)
        .stdin(Stdio::null())
        .status()
        .expect("podssh keygen runs");
    assert!(made.success());
    let sshd = match live_harness::sshd::start(&dir, &key.with_extension("pub")) {
        Ok(sshd) => sshd,
        Err(why) => {
            eprintln!("did not run: {why}");
            return None;
        }
    };
    let path = format!("{}:{}", stand_in_opener(&dir).display(), std::env::var("PATH").unwrap_or_default());
    let mut cmd = Command::new(bin);
    cmd.args(["ssh", "--direct", "--allow-open", "-p", &sshd.port.to_string(), "-i"]).arg(&key);
    cmd.args(["-o", "BatchMode=yes", "-o", "IdentitiesOnly=yes", "-o", "IdentityAgent=none"]);
    cmd.args(["-o", "StrictHostKeyChecking=accept-new", "-o"]);
    cmd.arg(format!("UserKnownHostsFile={}", dir.join("known_hosts").display()));
    cmd.arg(format!("{}@127.0.0.1", live_harness::this_user()));
    cmd.env("PODSSH_SSH_CONFIG", "none").env("PODSSH_SETTINGS", "none").env("HOME", &dir);
    cmd.env("PATH", path).env("TERM", "xterm-256color");
    for name in ["PODSSH_OFFLINE", "HTTPS_PROXY", "https_proxy", "ALL_PROXY", "all_proxy", "SSH_AUTH_SOCK"] {
        cmd.env_remove(name);
    }
    // The pty is the controlling terminal, as a terminal's window makes it.
    // SAFETY: setsid and an ioctl on stdin, both async-signal-safe.
    unsafe {
        cmd.pre_exec(|| {
            libc::setsid();
            libc::ioctl(0, libc::TIOCSCTTY as _, 0);
            Ok(())
        });
    }
    let mut pty = pty_harness::Pty::start(cmd, 24, 100);
    // The typed command holds `$((1+1))` and the answer is `2`, so the echo is not the answer.
    pty.send(b"echo READY$((1+1))\r");
    assert!(pty.expect("READY2", LIMIT), "no shell on the host: {}", pty.text());
    Some(Session { dir, pty, _sshd: sshd })
}

impl Session {
    /// What the stand-in opener was given, once it holds `want` (at most `LIMIT`).
    fn opened(&self, want: &str) -> bool {
        let end = Instant::now() + LIMIT;
        while Instant::now() < end {
            if std::fs::read_to_string(self.dir.join("opened")).is_ok_and(|text| text.lines().any(|l| l == want)) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        false
    }

    fn type_line(&mut self, line: &str) {
        self.pty.send(format!("{line}\r").as_bytes());
    }

    /// The client's listener on `port` accepts: the forward is up.
    fn forwarded(&self, port: u16) -> bool {
        TcpStream::connect_timeout(&format!("127.0.0.1:{port}").parse().unwrap(), Duration::from_secs(5)).is_ok()
    }
}

/// One rule for the two ways to ask: a command typed, or `$BROWSER URL` of a program. Each (how)
/// asks for a localhost URL, and each must forward the port and call the opener with the URL.
#[test]
fn a_localhost_url_is_forwarded_and_opened_by_the_command_and_by_browser() {
    let bin = env!("CARGO_BIN_EXE_podssh");
    type How = fn(&str, &str) -> String;
    let ways: [(&str, How); 2] = [
        ("typed", |bin, url| format!("{bin} open {url}")),
        // The word-split of an unquoted $BROWSER is how programs run it.
        ("browser", |bin, url| format!("BROWSER='{bin} open' sh -c '$BROWSER {url}'")),
    ];
    for (name, line) in ways {
        let Some(mut s) = start(name) else { return };
        let port = free_port();
        let url = format!("http://localhost:{port}/{name}");
        s.type_line(&line(bin, &url));
        assert!(s.opened(&url), "{name}: the opener was not given {url}: {}", s.pty.text());
        assert!(
            s.pty.expect(&format!("forwarding port {port}"), LIMIT),
            "{name}: no line of the forward: {}",
            s.pty.text()
        );
        assert!(s.forwarded(port), "{name}: nothing listens on the client's port {port}");
    }
}

/// A port that a program here holds is not forwarded, and the page is not opened: it would be
/// that program's, not the host's.
#[test]
fn a_port_held_here_is_refused_and_nothing_is_opened() {
    let Some(mut s) = start("held") else { return };
    for address in ["127.0.0.1", "::1"] {
        let Ok(held) = TcpListener::bind((address, 0)) else {
            eprintln!("did not run: a port held on {address}, which this host has not");
            continue;
        };
        let port = held.local_addr().unwrap().port();
        s.type_line(&format!("{} open http://localhost:{port}/x", env!("CARGO_BIN_EXE_podssh")));
        let refusal = format!("port {port} cannot be forwarded here");
        assert!(s.pty.expect(&refusal, LIMIT), "{address}: no refusal: {}", s.pty.text());
        assert!(!s.dir.join("opened").exists(), "{address}: the opener ran for a port that was not forwarded");
    }
}

/// tmux 3.3 or later, which knows `allow-passthrough`; `None`, said, with no such tmux.
fn tmux() -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    let tmux = std::env::split_paths(&path).map(|d| d.join("tmux")).find(|p| p.is_file());
    let Some(tmux) = tmux else {
        eprintln!("did not run: no tmux here");
        return None;
    };
    let said = Command::new(&tmux).arg("-V").output().ok()?;
    let text = String::from_utf8_lossy(&said.stdout).into_owned();
    let words = text.split(|c: char| !c.is_ascii_digit() && c != '.').flat_map(|w| w.split('.'));
    let version: Vec<u32> = words.filter_map(|n| n.parse().ok()).collect();
    let new = match version.as_slice() {
        [major, minor, ..] => (*major, *minor) >= (3, 3),
        [major] => *major > 3,
        [] => false,
    };
    if !new {
        eprintln!("did not run: {} has no allow-passthrough", text.trim());
        return None;
    }
    Some(tmux)
}

/// Inside tmux with `allow-passthrough on` the request is wrapped, tmux passes it to the terminal,
/// and the client acts on it as without tmux.
#[test]
fn the_request_crosses_tmux_where_passthrough_is_on() {
    let Some(tmux) = tmux() else { return };
    let Some(mut s) = start("tmux") else { return };
    let conf = s.dir.join("tmux.conf");
    std::fs::write(&conf, "set -g allow-passthrough on\n").unwrap();
    let port = free_port();
    let url = format!("http://localhost:{port}/tmux");
    // The server of tmux is the test's own and ends with it, by its socket in the scratch directory.
    let line = format!(
        "TMUX_TMPDIR={d} {t} -f {c} new-session \"{b} open {url}; sleep 3\"",
        d = s.dir.display(),
        t = tmux.display(),
        c = conf.display(),
        b = env!("CARGO_BIN_EXE_podssh"),
    );
    s.type_line(&line);
    let opened = s.opened(&url);
    let _ = Command::new(&tmux).env("TMUX_TMPDIR", &s.dir).arg("kill-server").stderr(Stdio::null()).status();
    assert!(opened, "tmux did not pass the request: {}", s.pty.text());
    assert!(s.forwarded(port), "nothing listens on the client's port {port}");
}
