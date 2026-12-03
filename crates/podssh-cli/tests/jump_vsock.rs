//! A guest of the jump host as a target (T-1085, GitHub #373):
//! `podssh ssh -J HOST vsock://CID:PORT`, where HOST is `podssh serve
//! --allow-vsock` and opens the guest's vsock.
//!
//! - Each fault of a guest's target is refused before anything connects
//!   (64), with its words: a guest as the first host, a CID of 0, a port of
//!   0, a name of a box that is no name.
//! - OpenSSH's client (software that podssh did not write), with `podssh
//!   serve --stdio --allow-vsock` as its ProxyCommand, carries `-W
//!   vsock/1:PORT` both ways to a listener on the vsock's loopback (CID 1),
//!   with each half-close; without the flag serve refuses it, administratively
//!   prohibited, with the flag named.
//! - podssh's own client logs in through `podssh serve --listen
//!   --allow-vsock` to `podssh serve --stdio` behind such a listener, a
//!   guest's sshd in place, and runs a command there.
//! - serve's own words of a channel that it refuses reach podssh's client
//!   after the code's (T-1111): a guest with no `--allow-vsock`, and `-W`
//!   with `--no-forwarding`.
//!
//! The second and the third need Linux's `vsock_loopback` (and the second
//! OpenSSH's client); a host without it says that the test did not run.
//! The last runs on Linux with no vsock: serve refuses before it dials.

#![cfg(unix)]

mod serve_kit;

use std::process::{Command, Stdio};

use serve_kit::{podssh_env, run, scratch, BIN};

/// The variables that would steer a run to a proxy or an agent.
const STEERING: &[&str] =
    &["https_proxy", "HTTPS_PROXY", "all_proxy", "ALL_PROXY", "no_proxy", "NO_PROXY", "SSH_AUTH_SOCK", "DISPLAY"];

/// `podssh ssh ARGS` in the scratch `home`, with no ssh_config and no proxy.
fn podssh_ssh(home: &std::path::Path, args: &[String]) -> Command {
    let mut cmd = Command::new(BIN);
    cmd.arg("ssh").args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    podssh_env(&mut cmd, home);
    cmd.env("PODSSH_SSH_CONFIG", "none");
    for name in STEERING {
        cmd.env_remove(name);
    }
    cmd
}

/// One table: each fault of a guest's target, refused with 64 and its
/// words before anything connects (the jump host's name does not resolve,
/// and is never asked).
#[test]
fn each_fault_of_a_guest_is_refused_before_anything_connects() {
    let dir = scratch("vsock-faults");
    #[rustfmt::skip]
    let table: &[(&[&str], &str)] = &[
        (&["--direct", "vsock://3"], "cannot reach vsock://3 from here"),
        (&["vsock://3", "true"], "cannot reach vsock://3 from here"),
        (&["--direct", "-J", "vsock://3", "example.org"], "cannot reach vsock://3 from here"),
        (&["--direct", "-J", "vsock/3", "example.org"], "cannot reach vsock://3 from here"),
        (&["--direct", "podvm://dev"], "cannot reach podvm://dev from here"),
        (&["--direct", "-J", "bastion.invalid", "vsock://0"], "hypervisor"),
        (&["--direct", "-J", "bastion.invalid", "vsock://4294967295"], "wildcard"),
        (&["--direct", "-J", "bastion.invalid", "vsock://x"], "is not a CID"),
        (&["--direct", "-J", "bastion.invalid", "vsock://3:0"], "is not a port"),
        (&["--direct", "-J", "bastion.invalid", "vsock://3:65536"], "is not a port"),
        (&["--direct", "-J", "bastion.invalid", "podvm://-x"], "is not the name of a box"),
        (&["--direct", "-J", "bastion.invalid", "root@vsock://3"], "the user goes after the scheme: vsock://root@3"),
        (&["--direct", "-J", "bastion.invalid", "-o", "HostName=vsock/0", "guest"], "hypervisor"),
    ];
    for (args, says) in table {
        let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
        let (code, _, err) = run(podssh_ssh(&dir.0, &args), None);
        assert_eq!(code, Some(64), "{args:?}: {err}");
        assert!(err.contains(says), "{args:?}: {err}");
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use std::io::{BufRead, BufReader, Read, Write};
    use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
    use std::path::Path;
    use std::process::{Child, Command, Stdio};
    use std::sync::mpsc;
    use std::time::Duration;

    use super::serve_kit::{have_openssh, keygen, openssh_with, podssh_env, run, scratch, BIN};

    /// The CID of this host's own vsock, which `vsock_loopback` serves.
    const CID_LOCAL: u32 = 1;
    /// `VMADDR_CID_ANY`: a bind on each CID of this host.
    const CID_ANY: u32 = u32::MAX;
    const MARKER: &str = "VSOCK-GUEST-MARKER";

    fn address(cid: u32, port: u32) -> libc::sockaddr_vm {
        // SAFETY: an all-zero sockaddr_vm is valid, and its padding must be zero.
        let mut addr: libc::sockaddr_vm = unsafe { std::mem::zeroed() };
        addr.svm_family = libc::AF_VSOCK as libc::sa_family_t;
        addr.svm_cid = cid;
        addr.svm_port = port;
        addr
    }

    fn socket() -> std::io::Result<OwnedFd> {
        // SAFETY: socket(2) with constant arguments; the descriptor is owned below.
        let fd = unsafe { libc::socket(libc::AF_VSOCK, libc::SOCK_STREAM | libc::SOCK_CLOEXEC, 0) };
        if fd < 0 {
            return Err(std::io::Error::last_os_error());
        }
        // SAFETY: a new descriptor that nothing else owns.
        Ok(unsafe { OwnedFd::from_raw_fd(fd) })
    }

    const SIZE: libc::socklen_t = std::mem::size_of::<libc::sockaddr_vm>() as libc::socklen_t;

    /// A listener on each CID of this host, at a port that no other run
    /// holds (a port the kernel picks can be past 65535, which no SSH
    /// channel names).
    fn listen() -> std::io::Result<(OwnedFd, u32)> {
        let fd = socket()?;
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().subsec_nanos();
        let seed = std::process::id() ^ nanos;
        for attempt in 0..64u32 {
            let port = 20_000 + seed.wrapping_add(attempt.wrapping_mul(7919)) % 40_000;
            let addr = address(CID_ANY, port);
            // SAFETY: `addr` is a sockaddr_vm of SIZE bytes, alive for the call.
            if unsafe { libc::bind(fd.as_raw_fd(), (&raw const addr).cast(), SIZE) } == 0 {
                // SAFETY: listen(2) on a descriptor that this function owns.
                if unsafe { libc::listen(fd.as_raw_fd(), 8) } != 0 {
                    return Err(std::io::Error::last_os_error());
                }
                return Ok((fd, port));
            }
            let e = std::io::Error::last_os_error();
            if e.raw_os_error() != Some(libc::EADDRINUSE) {
                return Err(e);
            }
        }
        Err(std::io::Error::other("no free port of the vsock in 64 tries"))
    }

    fn connect(port: u32) -> std::io::Result<OwnedFd> {
        let fd = socket()?;
        let addr = address(CID_LOCAL, port);
        // SAFETY: as in `listen`.
        if unsafe { libc::connect(fd.as_raw_fd(), (&raw const addr).cast(), SIZE) } != 0 {
            return Err(std::io::Error::last_os_error());
        }
        Ok(fd)
    }

    fn accept(listener: &OwnedFd) -> std::io::Result<OwnedFd> {
        // SAFETY: accept4 with no address asked; the descriptor is owned below.
        let fd = unsafe { libc::accept4(listener.as_raw_fd(), std::ptr::null_mut(), std::ptr::null_mut(), 0) };
        if fd < 0 {
            return Err(std::io::Error::last_os_error());
        }
        // SAFETY: a new descriptor that nothing else owns.
        Ok(unsafe { OwnedFd::from_raw_fd(fd) })
    }

    /// A listener that the vsock's loopback reaches, proved by one connect
    /// from CID 1, or `None` with the line of a test that did not run.
    fn loopback() -> Option<(OwnedFd, u32)> {
        let (listener, port) = match listen() {
            Ok(found) => found,
            Err(e) => {
                eprintln!("did not run: no vsock here: {e}");
                return None;
            }
        };
        match connect(port) {
            Ok(probe) => {
                let taken = accept(&listener).expect("the probe's connection");
                drop((probe, taken));
                Some((listener, port))
            }
            Err(e) => {
                eprintln!("did not run: the vsock's loopback (vsock_loopback) does not answer: {e}");
                None
            }
        }
    }

    /// Each connection: all that comes until its half-close, then `echo:`
    /// and those bytes back, then its end.
    fn echo(listener: OwnedFd) {
        std::thread::spawn(move || {
            while let Ok(conn) = accept(&listener) {
                std::thread::spawn(move || {
                    let mut file = std::fs::File::from(conn);
                    let mut got = Vec::new();
                    if file.read_to_end(&mut got).is_ok() {
                        let _ = file.write_all(b"echo:");
                        let _ = file.write_all(&got);
                    }
                });
            }
        });
    }

    #[test]
    fn openssh_reaches_a_guest_s_vsock_through_serve_and_not_without_the_flag() {
        if !have_openssh() {
            eprintln!("did not run: no OpenSSH client here");
            return;
        }
        let Some((listener, port)) = loopback() else { return };
        echo(listener);
        let dir = scratch("vsock-openssh");
        let key = dir.0.join("id");
        keygen(&dir.0, &key);
        let target = format!("vsock/{CID_LOCAL}:{port}");

        let cmd = openssh_with(&dir.0, &key, "accept-new", " --allow-vsock", &["-W", &target], &[]);
        let (code, out, err) = run(cmd, Some(b"ping\n".to_vec()));
        assert_eq!(code, Some(0), "{err}");
        assert_eq!(String::from_utf8_lossy(&out), "echo:ping\n", "{err}");

        let cmd = openssh_with(&dir.0, &key, "accept-new", "", &["-W", &target], &[]);
        let (code, _, err) = run(cmd, Some(b"ping\n".to_vec()));
        assert_eq!(code, Some(255), "{err}");
        assert!(err.contains("administratively prohibited") && err.contains("--allow-vsock"), "{err}");
    }

    /// serve on `127.0.0.1:0` with `flags`, and the port that its line names.
    fn listen_serve(home: &Path, flags: &[&str]) -> (Child, u16) {
        let mut cmd = Command::new(BIN);
        cmd.args(["serve", "--listen", "127.0.0.1:0", "--authorized-keys"])
            .arg(home.join("id.pub"))
            .args(flags)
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

    /// The guest's sshd: `podssh serve --stdio` on each connection of the
    /// vsock, as inetd would run one.
    fn guest(listener: OwnedFd, home: &Path) {
        let home = home.to_path_buf();
        std::thread::spawn(move || {
            while let Ok(conn) = accept(&listener) {
                let Ok(input) = conn.try_clone() else { continue };
                let mut cmd = Command::new(BIN);
                cmd.args(["serve", "--stdio", "--authorized-keys"]).arg(home.join("id.pub"));
                cmd.stdin(Stdio::from(input)).stdout(Stdio::from(conn)).stderr(Stdio::null());
                podssh_env(&mut cmd, &home);
                if let Ok(mut child) = cmd.spawn() {
                    std::thread::spawn(move || child.wait());
                }
            }
        });
    }

    #[test]
    fn podssh_jumps_to_a_guest_s_vsock_and_runs_a_command_there() {
        let Some((listener, port)) = loopback() else { return };
        let dir = scratch("vsock-jump");
        keygen(&dir.0, &dir.0.join("id"));
        guest(listener, &dir.0);
        let (jump, jump_port) = listen_serve(&dir.0, &["--allow-vsock"]);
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
            format!("vsock://anyone@{CID_LOCAL}:{port}"),
            "echo".into(),
            MARKER.into(),
        ]
        .into();
        let (code, out, err) = run(super::podssh_ssh(&dir.0, &args), None);
        let known = std::fs::read_to_string(dir.0.join("known_hosts")).unwrap_or_default();
        stop(jump);
        assert_eq!(code, Some(0), "{err}");
        assert!(String::from_utf8_lossy(&out).contains(MARKER), "{err}");
        // The guest's key is filed under its own name, beside the hop's.
        assert!(known.contains(&format!("[vsock/{CID_LOCAL}]:{port}")), "{known}");
        assert!(known.contains(&format!("[127.0.0.1]:{jump_port}")), "{known}");
    }

    /// One table: serve's own words of a refused channel reach podssh's
    /// client after the code's (T-1111), for a guest of `-J` and for `-W`.
    /// No vsock is needed: serve refuses before it dials.
    #[test]
    fn serve_s_words_of_a_refusal_reach_podssh_s_client() {
        let dir = scratch("vsock-refused");
        keygen(&dir.0, &dir.0.join("id"));
        let (plain, plain_port) = listen_serve(&dir.0, &[]);
        let (closed, closed_port) = listen_serve(&dir.0, &["--no-forwarding"]);
        let common: Vec<String> = [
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
        ]
        .into();
        let jump = format!("anyone@127.0.0.1:{plain_port}");
        let guest: Vec<String> = ["-J", &jump, "vsock://anyone@1:22", "true"].map(String::from).into();
        let port = closed_port.to_string();
        let stdio: Vec<String> = ["-W", "127.0.0.1:9", "-p", &port, "anyone@127.0.0.1"].map(String::from).into();
        #[rustfmt::skip]
        let table: [(&[String], &str, Option<&str>); 2] = [
            // serve's words name the flag: the hint for a stock sshd stays out.
            (&guest, "open failed: administratively prohibited: podssh serve: vsock/1: this server opens no guest's vsock", Some("the jump host opens no guest")),
            (&stdio, "the server's policy refuses a connection to 127.0.0.1:9: administratively prohibited: podssh serve: --no-forwarding: this server opens no forward", Some("open failed")),
        ];
        let mut heard = Vec::new();
        for (args, says, absent) in table {
            let args: Vec<String> = common.iter().chain(args).cloned().collect();
            let (code, _, err) = run(super::podssh_ssh(&dir.0, &args), None);
            heard.push((args, code, err, says, absent));
        }
        stop(plain);
        stop(closed);
        for (args, code, err, says, absent) in heard {
            assert!(code.is_some_and(|c| c != 0), "{args:?}: {err}");
            assert!(err.contains(says), "{args:?}: {err}");
            assert!(absent.is_none_or(|absent| !err.contains(absent)), "{args:?}: {err}");
        }
    }
}
