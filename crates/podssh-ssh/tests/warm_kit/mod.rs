//! A stock OpenSSH server on this machine's loopback for the tests of a warm
//! connection, and podssh's client logged in to it, with a delay between
//! them where a test asks for one. A host with no sshd says that the test
//! did not run.

#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

use podssh_ssh::keygen::{self, KeyKind};
use podssh_ssh::russh::keys::{PrivateKey, PublicKey};
use podssh_ssh::{Agent, Connection, Hop, Log, LogLevel, Options, StrictHostKeyChecking};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

/// A directory of a test, removed at its end.
pub struct Scratch(pub PathBuf);

impl Scratch {
    pub fn new(tag: &str) -> Scratch {
        let dir = std::env::temp_dir().join(format!("podssh-warm-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("a scratch directory");
        Scratch(dir)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub fn key() -> PrivateKey {
    keygen::generate(KeyKind::Ed25519, "test").expect("a key")
}

/// Write `key` for its owner alone, as OpenSSH asks.
pub fn write_key(path: &Path, key: &PrivateKey) {
    let text = key.to_openssh(Default::default()).expect("the key's text");
    std::fs::write(path, text.as_bytes()).expect("the key's file");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600)).expect("mode 0600");
    }
}

pub fn line_of(key: &PublicKey) -> String {
    key.to_openssh().expect("the public key's text")
}

/// A server that runs until it is dropped.
pub struct Sshd {
    child: Child,
    pub port: u16,
    pub dir: Scratch,
    pub user: String,
}

impl Drop for Sshd {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

pub fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0").and_then(|l| l.local_addr()).expect("a free port").port()
}

fn this_user() -> Option<String> {
    let out = Command::new("id").arg("-un").output().ok()?;
    Some(String::from_utf8(out.stdout).ok()?.trim().to_string()).filter(|u| !u.is_empty())
}

impl Sshd {
    /// The server, with the lines `more` in its configuration; None, said on
    /// stderr, where none can run.
    pub fn start(tag: &str, more: &str) -> Option<Sshd> {
        let program = Path::new("/usr/sbin/sshd");
        let Some(user) = this_user().filter(|_| program.is_file()) else {
            eprintln!("did not run: no sshd or no user name here");
            return None;
        };
        let dir = Scratch::new(tag);
        let at = |name: &str| dir.0.join(name);
        let login = key();
        write_key(&at("host_key"), &key());
        write_key(&at("id"), &login);
        std::fs::write(at("authorized"), line_of(login.public_key())).expect("the authorized key");
        let port = free_port();
        let mut text = format!(
            "ListenAddress 127.0.0.1\nPort {port}\nHostKey {}\nAuthorizedKeysFile {}\nStrictModes no\nUsePAM no\n\
             PasswordAuthentication no\nKbdInteractiveAuthentication no\nPidFile none\nAcceptEnv WARM_*\n\
             Subsystem sftp internal-sftp\nMaxStartups 200\nLogLevel DEBUG1\n{more}",
            at("host_key").display(),
            at("authorized").display()
        );
        // OpenSSH 9.8 and later penalise a source of many sessions; older
        // ones do not know the keyword.
        std::fs::write(at("config"), &text).expect("the configuration");
        let mut knows = Command::new(program);
        knows.arg("-t").arg("-f").arg(at("config")).args(["-o", "PerSourcePenalties=no"]);
        if knows.stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success()) {
            text.push_str("\nPerSourcePenalties no\n");
            std::fs::write(at("config"), &text).expect("the configuration");
        }
        let log = std::fs::File::create(at("log")).expect("the server's log");
        let child = Command::new(program)
            .args(["-D", "-e", "-f"])
            .arg(at("config"))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(log)
            .spawn()
            .expect("sshd starts");
        let server = Sshd { child, port, dir, user };
        let deadline = Instant::now() + Duration::from_secs(15);
        while std::net::TcpStream::connect(("127.0.0.1", port)).is_err() {
            let said = std::fs::read_to_string(server.dir.0.join("log")).unwrap_or_default();
            assert!(Instant::now() < deadline, "sshd did not listen within 15 s: {said}");
            std::thread::sleep(Duration::from_millis(20));
        }
        Some(server)
    }

    /// podssh's client logged in to this server, each byte `delay` late each
    /// way where one is given.
    pub async fn connect(&self, delay: Option<Duration>) -> Connection {
        self.connect_over(Link { delay: delay.unwrap_or_default(), rate: None }).await
    }

    /// The same over `link`.
    pub async fn connect_over(&self, link: Link) -> Connection {
        let tcp = tokio::net::TcpStream::connect(("127.0.0.1", self.port)).await.expect("sshd is there");
        tcp.set_nodelay(true).expect("no delay");
        let hop = Hop { user: Some(self.user.clone()), host: "warm.test".into(), port: self.port, tls: false };
        let mut opts = Options::new(hop, self.user.clone());
        opts.connect_timeout = Duration::from_secs(20);
        opts.strict_host_key_checking = StrictHostKeyChecking::No;
        opts.user_known_hosts = vec![self.dir.0.join("known_hosts")];
        opts.identity_files = vec![self.dir.0.join("id")];
        opts.agent = Agent::Off;
        opts.batch_mode = true;
        opts.window_cap = podssh_ssh::pace::road::DIRECT_CAP;
        let log = Arc::new(Log::to_file(LogLevel::Info, &self.dir.0.join("client.log")).expect("a log"));
        let logged_in = match link.delay.is_zero() {
            true => podssh_ssh::run::connect_hops(tcp, &opts, &log).await,
            false => podssh_ssh::run::connect_hops(link.carry(tcp), &opts, &log).await,
        };
        let mut handles = logged_in.unwrap_or_else(|e| panic!("the login failed: {e}"));
        handles.pop().expect("a connection")
    }
}

/// A path on which each byte is `delay` late each way, in order, and `rate`
/// bytes a second pass each way, or any number.
#[derive(Debug, Clone, Copy)]
pub struct Link {
    pub delay: Duration,
    pub rate: Option<u32>,
}

impl Link {
    /// The near end of `stream` behind this path.
    pub fn carry<S>(self, stream: S) -> tokio::io::DuplexStream
    where
        S: AsyncRead + AsyncWrite + Send + 'static,
    {
        let (near, link) = tokio::io::duplex(1 << 16);
        let (near_read, near_write) = tokio::io::split(link);
        let (far_read, far_write) = tokio::io::split(stream);
        tokio::spawn(self.one_way(near_read, far_write));
        tokio::spawn(self.one_way(far_read, near_write));
        near
    }

    async fn one_way(self, mut from: impl AsyncRead + Unpin, mut to: impl AsyncWrite + Unpin) {
        let (queue, mut queued) = tokio::sync::mpsc::unbounded_channel::<(tokio::time::Instant, Vec<u8>)>();
        let take = async move {
            let mut buf = vec![0u8; 64 * 1024];
            // When the last byte before left the narrowest place of the path.
            let mut left = tokio::time::Instant::now();
            while let Ok(n @ 1..) = from.read(&mut buf).await {
                left = left.max(tokio::time::Instant::now());
                if let Some(rate) = self.rate {
                    left += Duration::from_secs_f64(n as f64 / f64::from(rate));
                }
                if queue.send((left + self.delay, buf[..n].to_vec())).is_err() {
                    return;
                }
            }
        };
        let give = async move {
            while let Some((at, bytes)) = queued.recv().await {
                tokio::time::sleep_until(at).await;
                if to.write_all(&bytes).await.is_err() {
                    return;
                }
            }
            let _ = to.shutdown().await;
        };
        tokio::join!(take, give);
    }
}

/// The middle of `times`.
pub fn middle(times: &mut [Duration]) -> Duration {
    times.sort();
    times[times.len() / 2]
}
