//! An operator whose end-to-end channel is cut before its end (T-753): the
//! node's target resets its connection after part of the answer, the node's
//! carry ends, and the operator must not read that as a clean end. Its exit
//! is 74, as bytes moved, with pod-e2e's words that the last bytes can be
//! missing, and the word of the cause. The node runs on a stdio carrier, so
//! no relay and nothing off the loopback.

#![cfg(unix)]

mod live_harness;

use std::io::{Read, Write};
use std::net::TcpListener;
use std::os::fd::AsRawFd;
use std::path::PathBuf;
use std::process::Stdio;
use std::time::{Duration, Instant};

use live_harness::{scratch, LIMIT};

const BIN: &str = env!("CARGO_BIN_EXE_podssh");

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A target that reads what comes, answers `part` bytes, then resets its
/// connection (SO_LINGER of 0): its peer's read fails, with no end.
fn resetting(part: usize) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for conn in listener.incoming() {
            let Ok(mut conn) = conn else { return };
            std::thread::spawn(move || {
                let mut buf = [0u8; 4096];
                let _ = conn.read(&mut buf);
                let _ = conn.write_all(&vec![b'x'; part]);
                std::thread::sleep(Duration::from_millis(200));
                let linger = libc::linger { l_onoff: 1, l_linger: 0 };
                // SAFETY: a plain option of this test's own socket.
                unsafe {
                    libc::setsockopt(
                        conn.as_raw_fd(),
                        libc::SOL_SOCKET,
                        libc::SO_LINGER,
                        (&linger as *const libc::linger).cast(),
                        std::mem::size_of::<libc::linger>() as libc::socklen_t,
                    );
                }
                drop(conn);
            });
        }
    });
    port
}

#[test]
fn a_target_that_resets_ends_the_operator_with_74_and_says_the_cut() {
    let home = scratch("operator-cut");
    let _scratch = Scratch(home.clone());
    let target = format!("127.0.0.1:{}", resetting(1000));
    assert!(!BIN.contains('\''), "a path that the words cannot carry");
    let carrier = format!("exec:'{BIN}' node --carrier stdio box {target}");
    let mut child = live_harness::command(&home, &["operator", "--carrier", &carrier, "box"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the operator runs");
    // Its stdin stays open, so only the target's reset ends the session.
    let mut stdin = child.stdin.take().expect("stdin");
    let _ = stdin.write_all(b"a question\n");
    let mut out = child.stdout.take().expect("stdout");
    let mut err = child.stderr.take().expect("stderr");
    let reading = std::thread::spawn(move || {
        let (mut o, mut e) = (Vec::new(), String::new());
        let _ = out.read_to_end(&mut o);
        let _ = err.read_to_string(&mut e);
        (o, e)
    });
    let deadline = Instant::now() + LIMIT;
    let status = loop {
        if let Some(status) = child.try_wait().expect("wait") {
            break status;
        }
        if Instant::now() > deadline {
            let _ = child.kill();
            panic!("the operator did not end within {LIMIT:?} of its target's reset");
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    drop(stdin);
    let (out, err) = reading.join().unwrap();
    // Bytes moved, so the code is no cause: the line has its word.
    assert_eq!(status.code(), Some(74), "{} bytes came; {err}", out.len());
    assert!(err.contains("[cause: unavailable]"), "{err}");
    assert!(err.contains("the last bytes can be missing"), "{err}");
}

/// The carrier leg closes normally after its peer drops an established layer
/// without sending the layer's CLOSE. Only the layer can report this loss.
#[tokio::test]
async fn a_lost_layer_without_a_channel_or_resume_ends_with_69() {
    use podssh_relay::reverse::{self, Handler, Opening, SessionId};
    use podssh_relay::serve::reverse::carrier;
    use podssh_relay::session::{far, OsEntropy, Role, Sessions, Settings};
    use std::os::unix::net::UnixStream;
    use std::os::unix::process::CommandExt;
    use std::sync::{Arc, Mutex};
    use tokio::io::DuplexStream;

    struct Cut;
    impl Handler for Cut {
        type Stream = DuplexStream;

        fn open(&self, _: SessionId) -> Opening<DuplexStream> {
            Box::pin(async {
                let (leg, link) = tokio::io::duplex(4096);
                tokio::spawn(async move {
                    let sessions = Mutex::new(Sessions::new());
                    let accepted =
                        far::accept(link, Role::NODE, Settings::default(), &sessions, &mut OsEntropy).await.unwrap();
                    drop(accepted);
                });
                Ok(leg)
            })
        }
    }

    let home = Scratch(scratch("operator-cut-bare"));
    let (ours, theirs) = UnixStream::pair().unwrap();
    ours.set_nonblocking(true).unwrap();
    let node = tokio::net::UnixStream::from_std(ours).unwrap();
    let fd = theirs.as_raw_fd();
    let carrier = format!("fd:{fd}");
    let mut cmd =
        live_harness::command(&home.0, &["operator", "--no-e2e", "--no-resume", "--carrier", &carrier, "box"]);
    // SAFETY: fcntl changes only this socket in the child, before exec.
    unsafe {
        cmd.pre_exec(move || {
            if libc::fcntl(fd, libc::F_SETFD, 0) < 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    let mut child = tokio::process::Command::from(cmd)
        .stdin(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    drop(theirs);
    let _input = child.stdin.take();
    let server = async move {
        let socket = carrier::node_socket(node);
        carrier::greet(&socket).await.unwrap();
        reverse::serve(socket, Arc::new(Cut), reverse::settings(), &mut std::future::pending()).await
    };
    let node = tokio::spawn(server);
    let output = tokio::time::timeout(LIMIT, child.wait_with_output()).await.unwrap().unwrap();
    node.abort();
    let err = String::from_utf8_lossy(&output.stderr);
    assert_eq!(err.matches("with --no-resume the session ends").count(), 1, "{err}");
    assert_eq!(output.status.code(), Some(69), "{err}");
}

/// The same while stdin gives bytes without an end: the operator finds the
/// end of its layer in a write, and not in a read. That is a cut too, and no
/// clean end.
#[test]
fn a_cut_while_stdin_streams_is_no_clean_end() {
    let home = scratch("operator-cut-streams");
    let _scratch = Scratch(home.clone());
    let target = format!("127.0.0.1:{}", resetting(1000));
    let carrier = format!("exec:'{BIN}' node --carrier stdio box {target}");
    for run in 0..20 {
        let mut child = live_harness::command(&home, &["operator", "--carrier", &carrier, "box"])
            .stdin(Stdio::from(std::fs::File::open("/dev/zero").unwrap()))
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .expect("the operator runs");
        let started = Instant::now();
        while child.try_wait().unwrap().is_none() {
            if started.elapsed() > LIMIT {
                let _ = child.kill();
                panic!("run {run}: no end within {LIMIT:?}");
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let mut said = String::new();
        child.stderr.take().unwrap().read_to_string(&mut said).unwrap();
        assert_eq!(child.wait().unwrap().code(), Some(74), "run {run}: {said}");
    }
}
