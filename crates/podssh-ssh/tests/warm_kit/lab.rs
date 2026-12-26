//! Stock OpenSSH at the endpoint: the endpoint on a Unix socket of this
//! process, and `ssh` with the block that `podssh mux` prints, whose
//! `ProxyCommand` is this test's own program at [`connect_child`].

#![allow(dead_code)]

use std::fs::File;
use std::os::fd::FromRawFd;
use std::path::PathBuf;
use std::process::{Output, Stdio};
use std::sync::Arc;
use std::time::Duration;

use podssh_ssh::warm::endpoint::{self, Settings};
use podssh_ssh::warm::host_block::{host_block, known_hosts_line, Block, System};
use podssh_ssh::warm::upstream::Upstream;
use tokio::process::{Child, Command};

use super::far::Warm;
use super::warm_kit::{key, Scratch, Sshd};

/// Names the socket of the endpoint for [`connect_child`].
const SOCKET: &str = "WARM_TEST_SOCKET";

/// The longest that one program of a test may run.
pub const LIMIT: Duration = Duration::from_secs(60);

/// The `ProxyCommand`: this program run again as one test. ssh passes over
/// the lines of the harness, which come before the server's banner.
pub fn connect_child() {
    let Some(socket) = std::env::var_os(SOCKET) else { return };
    // The harness says on stdout that a test runs for over 60 s: its stdout
    // becomes stderr, and the copy keeps the descriptor.
    // SAFETY: each descriptor is this process's own, checked, and owned once.
    let (stdin, stdout) = unsafe {
        let (stdin, stdout) = (libc::dup(0), libc::dup(1));
        assert!(stdin >= 0 && stdout >= 0 && libc::dup2(2, 1) == 1, "the descriptors");
        (File::from_raw_fd(stdin), File::from_raw_fd(stdout))
    };
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().expect("a runtime");
    let _ = runtime.block_on(async {
        podssh_ssh::warm::connect::copy(tokio::net::UnixStream::connect(socket).await?, stdin, stdout).await
    });
    // The thread of stdin may wait in its read still.
    std::process::exit(0);
}

/// The near side: the endpoint of an upstream, and `ssh` that finds it.
pub struct Near {
    pub dir: Scratch,
    socket: PathBuf,
}

/// The near side of a warm connection to a stock sshd.
pub struct Lab {
    pub sshd: Sshd,
    pub warm: Warm,
    near: Near,
}

impl std::ops::Deref for Lab {
    type Target = Near;

    fn deref(&self) -> &Near {
        &self.near
    }
}

impl Lab {
    /// An endpoint on a warm connection with `places` sessions, `delay` away.
    pub async fn new(tag: &str, places: usize, delay: Option<Duration>) -> Option<Lab> {
        Lab::with(tag, places, delay, |warm| warm.over.clone()).await
    }

    /// The same with the upstream that `wrap` makes of the connection.
    pub async fn with<U: Upstream>(
        tag: &str,
        places: usize,
        delay: Option<Duration>,
        wrap: impl FnOnce(&Warm) -> Arc<U>,
    ) -> Option<Lab> {
        let sshd = Sshd::start(&format!("{tag}-far"), "")?;
        let warm = sshd.over(places, delay).await;
        let near = Near::new(tag, wrap(&warm));
        Some(Lab { sshd, warm, near })
    }
}

impl Near {
    pub fn new(tag: &str, upstream: Arc<dyn Upstream>) -> Near {
        let dir = Scratch::new(&format!("{tag} near"));
        let socket = dir.0.join("sock");
        let host_key = key();
        let known_hosts = dir.0.join("known hosts");
        std::fs::write(&known_hosts, known_hosts_line("warm-local", host_key.public_key()).unwrap()).unwrap();
        let me = std::env::current_exe().unwrap().display().to_string();
        let block = Block {
            host: "box1",
            connect: &[&me, "--exact", "connect_child", "--nocapture", "-q"],
            alias: "warm-local",
            known_hosts: known_hosts.to_str().unwrap(),
        };
        std::fs::write(dir.0.join("config"), host_block(&block, System::HERE).unwrap()).unwrap();
        let listener = tokio::net::UnixListener::bind(&socket).unwrap();
        tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                let (upstream, host_key) = (upstream.clone(), host_key.clone());
                tokio::spawn(async move {
                    let mut settings = Settings::new("box1");
                    settings.say_every = Duration::from_secs(1);
                    let _ = endpoint::serve(stream, upstream, &host_key, settings).await;
                });
            }
        });
        Near { dir, socket }
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.dir.0.join(name)
    }

    /// `program` with the block, `words` after it.
    pub fn command(&self, program: &str, words: &[&str]) -> Command {
        let mut command = Command::new(program);
        let config = self.path("config");
        match program {
            "rsync" => {
                command.arg("-e").arg(format!("ssh -F '{}'", config.display()));
            }
            "git" => {
                command.env("GIT_SSH_COMMAND", format!("ssh -F '{}'", config.display()));
                command.env("GIT_CONFIG_NOSYSTEM", "1").env("HOME", &self.dir.0);
            }
            _ => {
                command.arg("-F").arg(config);
            }
        }
        command.args(words).env(SOCKET, &self.socket).stdin(Stdio::null()).kill_on_drop(true);
        command
    }

    pub async fn run(&self, program: &str, words: &[&str]) -> Output {
        finished(self.command(program, words), &format!("{program} {words:?}")).await
    }

    /// [`Lab::run`], and it must end with 0.
    pub async fn ok(&self, program: &str, words: &[&str]) -> Output {
        let out = self.run(program, words).await;
        assert!(out.status.success(), "{program} {words:?}: {out:?}");
        out
    }

    /// ssh that stays with its forwards (`-N`), once `sign` shows in its
    /// `-v` output; the lines until then.
    pub async fn stays(&self, words: &[&str], sign: &str) -> (Child, String) {
        use tokio::io::{AsyncBufReadExt, BufReader};
        let mut command = self.command("ssh", &["-v", "-N"]);
        let mut child = command.args(words).arg("box1").stderr(Stdio::piped()).spawn().expect("ssh starts");
        let mut lines = BufReader::new(child.stderr.take().unwrap()).lines();
        let mut seen = String::new();
        let found = async {
            while let Ok(Some(line)) = lines.next_line().await {
                seen.push_str(&line);
                seen.push('\n');
                if line.contains(sign) {
                    return true;
                }
            }
            false
        };
        let found = tokio::time::timeout(LIMIT, found).await.unwrap_or(false);
        assert!(found, "ssh {words:?} never said {sign:?}:\n{seen}");
        // Its later lines are read, so that it never waits on them.
        tokio::spawn(async move { while let Ok(Some(_)) = lines.next_line().await {} });
        (child, seen)
    }
}

pub async fn finished(mut command: Command, what: &str) -> Output {
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    match tokio::time::timeout(LIMIT, command.output()).await {
        Ok(out) => out.unwrap_or_else(|e| panic!("{what}: {e}")),
        Err(_) => panic!("{what} did not end within {LIMIT:?}"),
    }
}

pub fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// Wait until `true_now` holds.
pub async fn until(what: &str, mut true_now: impl FnMut() -> bool) {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
    while !true_now() {
        assert!(tokio::time::Instant::now() < deadline, "never: {what}");
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

/// `n` bytes with no short period.
pub fn pattern(n: usize) -> Vec<u8> {
    (0..n as u32).map(|i| (i.wrapping_mul(2_654_435_761) >> 24) as u8).collect()
}
