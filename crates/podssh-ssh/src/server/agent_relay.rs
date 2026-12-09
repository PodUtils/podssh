//! One `SSH_AUTH_SOCK` for each login shell on a pty (T-1166): a Unix socket
//! of mode 0600 in a directory of mode 0700 that the shell's environment
//! names, relayed to the agent of the client that has the shell now. A
//! program that connects gets a new `auth-agent@openssh.com` channel to that
//! client, whose podssh joins it to the agent that `-A` names; keys never
//! travel, and serve sees the requests and the signatures, as with
//! OpenSSH's `-A`. The socket belongs to the shell, not to a connection: a
//! kept shell (T-159) keeps it across a detach and an attach, and the next
//! client that asks for agent forwarding becomes its operator. With no
//! operator, each request gets the agent's refusal at once, never a hang.
//!
//! A new request type of the resumable layer's control channel was not
//! needed: the SSH channel that agent forwarding already is does the same
//! work, and the layer's crate is a taken one (Rule Q3).

// Windows runs no program (`podssh serve` is a Unix host's): a stand-in.
#![cfg_attr(not(unix), allow(dead_code))]

#[cfg(unix)]
pub(super) use real::{with_agent, Relay};
// Its tests use `with_agent`; on Windows no program does.
#[cfg(not(unix))]
#[allow(unused_imports)]
pub(super) use stub::{with_agent, Relay};

/// The name of the variable that holds the socket's path.
pub(super) const VARIABLE: &str = "SSH_AUTH_SOCK";

/// Whether `PODSSH_LISTEN`'s value lets serve bind the socket: as each
/// listener of podssh, `no` turns it off; a value that is neither yes nor no
/// turns it off too, as a socket that the user did not mean is worse than
/// none (exception 1 of rule 2 of `AGENTS.md`).
fn listening(value: Option<&str>) -> Result<(), String> {
    let Some(value) = value else { return Ok(()) };
    match value.trim().to_ascii_lowercase().as_str() {
        "" | "yes" | "on" | "true" | "1" => Ok(()),
        _ => Err(format!("PODSSH_LISTEN={} turns listening off", value.escape_debug())),
    }
}

#[cfg(unix)]
mod real {
    use std::ffi::{OsStr, OsString};
    use std::path::{Path, PathBuf};
    use std::sync::{Arc, Mutex, Weak};
    use std::time::Duration;

    use russh::server::Handle;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::{UnixListener, UnixStream};
    use tokio::sync::Semaphore;
    use tokio::task::AbortHandle;

    use super::super::remote_forward::Forwarded;
    use super::VARIABLE;

    /// The most connections to the socket served at once: a program that
    /// opens more is closed, so it cannot make the client open channels
    /// without end.
    const MOST: usize = 8;

    /// How long the client may take to confirm an agent channel.
    const OPEN_LIMIT: Duration = Duration::from_secs(10);

    /// How long one connection may last: a program of the agent protocol asks
    /// and goes; a connection that holds on is closed.
    const LIFE: Duration = Duration::from_secs(300);

    /// How long a refused connection may wait for its next request.
    const REFUSE_LIMIT: Duration = Duration::from_secs(30);

    /// How long one side may still talk once the other has ended.
    const GRACE: Duration = Duration::from_secs(5);

    /// The longest request that is read to be refused, as OpenSSH's agent
    /// bounds a message: a longer one ends the connection.
    const FRAME_MAX: usize = 256 * 1024;

    /// SSH_AGENT_FAILURE in a frame of the agent protocol.
    const FAILURE: [u8; 5] = [0, 0, 0, 1, 5];

    struct Inner {
        dir: PathBuf,
        path: PathBuf,
        /// The client whose agent answers now, if any.
        operator: Mutex<Option<Handle>>,
        /// The bound socket, until [`Relay::start`] takes it.
        listener: Mutex<Option<std::os::unix::net::UnixListener>>,
        task: Mutex<Option<AbortHandle>>,
    }

    /// A shell's socket. The last clone that drops ends the task and removes
    /// the socket and its directory.
    #[derive(Clone)]
    pub(in super::super) struct Relay(Arc<Inner>);

    impl std::fmt::Debug for Relay {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("Relay")
        }
    }

    impl Drop for Inner {
        fn drop(&mut self) {
            if let Some(task) = self.task.get_mut().unwrap_or_else(|p| p.into_inner()).take() {
                task.abort();
            }
            let _ = std::fs::remove_file(&self.path);
            let _ = std::fs::remove_dir(&self.dir);
        }
    }

    fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
        mutex.lock().unwrap_or_else(|p| p.into_inner())
    }

    impl Relay {
        /// Bind a socket in a new private directory under the child's
        /// `TMPDIR` (else `/tmp`); if that fails, under `/tmp`. Err: the
        /// words for serve's log, and the shell starts without the socket.
        pub(in super::super) fn bind(tmpdir: Option<&OsStr>) -> Result<Relay, String> {
            super::listening(std::env::var("PODSSH_LISTEN").ok().as_deref())?;
            let first = super::super::marks::tmp_of(tmpdir);
            match bind_in(&first) {
                Ok(relay) => Ok(relay),
                Err(why) if first != Path::new("/tmp") => bind_in(Path::new("/tmp")).map_err(|_| why),
                Err(why) => Err(why),
            }
        }

        /// The socket's path, for `SSH_AUTH_SOCK`.
        pub(in super::super) fn path(&self) -> &Path {
            &self.0.path
        }

        /// The client that answers now, or none: the previous one is let go.
        pub(in super::super) fn set_operator(&self, operator: Option<Handle>) {
            *lock(&self.0.operator) = operator;
        }

        fn operator(&self) -> Option<Handle> {
            lock(&self.0.operator).clone()
        }

        /// Serve the socket, in a task of the runtime that calls this; a
        /// second call does nothing.
        pub(in super::super) fn start(&self) {
            let Some(std_listener) = lock(&self.0.listener).take() else { return };
            let listener = match UnixListener::from_std(std_listener) {
                Ok(listener) => listener,
                Err(_) => return,
            };
            let task = tokio::spawn(accept(listener, Arc::downgrade(&self.0)));
            *lock(&self.0.task) = Some(task.abort_handle());
        }
    }

    fn bind_in(tmp: &Path) -> Result<Relay, String> {
        let dir = private_dir(tmp)?;
        let path = dir.join("agent.sock");
        let made = (|| {
            let listener = std::os::unix::net::UnixListener::bind(&path)?;
            std::fs::set_permissions(&path, std::os::unix::fs::PermissionsExt::from_mode(0o600))?;
            listener.set_nonblocking(true)?;
            Ok::<_, std::io::Error>(listener)
        })();
        match made {
            Ok(listener) => Ok(Relay(Arc::new(Inner {
                dir,
                path,
                operator: Mutex::new(None),
                listener: Mutex::new(Some(listener)),
                task: Mutex::new(None),
            }))),
            Err(e) => {
                let _ = std::fs::remove_file(&path);
                let _ = std::fs::remove_dir(&dir);
                Err(format!("no socket for the agent in {}: {}", tmp.display(), podssh_ws::text::said(&e)))
            }
        }
    }

    /// A new directory under `tmp` with a name that no other process takes
    /// (`mkdtemp`: a pid is not unique across PID namespaces), mode 0700.
    fn private_dir(tmp: &Path) -> Result<PathBuf, String> {
        use std::os::unix::ffi::{OsStrExt, OsStringExt};
        let mut template = tmp.join("podssh-agent-XXXXXX").into_os_string().into_vec();
        if template.contains(&0) {
            return Err("no socket for the agent: a NUL in the directory's name".into());
        }
        template.push(0);
        // SAFETY: a writable buffer ending with NUL, which mkdtemp fills in place.
        let made = unsafe { libc::mkdtemp(template.as_mut_ptr().cast()) };
        if made.is_null() {
            let e = std::io::Error::last_os_error();
            return Err(format!("no directory for the agent in {}: {}", tmp.display(), podssh_ws::text::said(&e)));
        }
        template.pop();
        Ok(PathBuf::from(OsStr::from_bytes(&template)))
    }

    /// Accept each connection of the socket until the relay is dropped.
    async fn accept(listener: UnixListener, inner: Weak<Inner>) {
        let slots = Arc::new(Semaphore::new(MOST));
        loop {
            let stream = match listener.accept().await {
                Ok((stream, _)) => stream,
                // A transient failure (no descriptor left): wait, not spin.
                Err(_) => {
                    tokio::time::sleep(Duration::from_millis(100)).await;
                    continue;
                }
            };
            let Some(inner) = inner.upgrade() else { return };
            // The operator is read now, and the relay is not held by the
            // connection: its end removes the socket.
            let operator = Relay(inner).operator();
            let Ok(permit) = slots.clone().try_acquire_owned() else { continue };
            tokio::spawn(async move {
                let _permit = permit;
                one(stream, operator).await;
            });
        }
    }

    /// One connection: to the operator's agent through a new channel, or
    /// refused when there is none or it does not answer.
    async fn one(stream: UnixStream, operator: Option<Handle>) {
        let Some(handle) = operator else { return refuse(stream).await };
        match tokio::time::timeout(OPEN_LIMIT, handle.channel_open_agent()).await {
            Ok(Ok(channel)) => {
                let far = Box::pin(Forwarded::new(channel, handle));
                let _ = tokio::time::timeout(LIFE, crate::agent_forward::splice(far, stream, GRACE)).await;
            }
            _ => refuse(stream).await,
        }
    }

    /// Answer each request with SSH_AGENT_FAILURE, as an agent that holds
    /// no key and signs nothing: `ssh-add -l` then fails at once.
    async fn refuse(mut stream: UnixStream) {
        let _ = tokio::time::timeout(REFUSE_LIMIT, refusals(&mut stream)).await;
    }

    /// Read a frame, drop its body, answer; until the peer ends, sends a
    /// frame longer than [`FRAME_MAX`], or a write fails.
    async fn refusals(stream: &mut UnixStream) -> Option<()> {
        loop {
            let mut head = [0u8; 4];
            stream.read_exact(&mut head).await.ok()?;
            let mut left = usize::try_from(u32::from_be_bytes(head)).ok().filter(|n| *n <= FRAME_MAX)?;
            let mut sink = [0u8; 4096];
            while left > 0 {
                let n = left.min(sink.len());
                stream.read_exact(&mut sink[..n]).await.ok()?;
                left -= n;
            }
            stream.write_all(&FAILURE).await.ok()?;
        }
    }

    /// `env` with the socket as `SSH_AUTH_SOCK`: serve's own value, if any,
    /// never reaches the child, as it would be the host's agent.
    pub(in super::super) fn with_agent(env: Vec<(OsString, OsString)>, path: &Path) -> Vec<(OsString, OsString)> {
        let kept = env.into_iter().filter(|(name, _)| name != VARIABLE);
        kept.chain([(OsString::from(VARIABLE), path.as_os_str().to_os_string())]).collect()
    }
}

#[cfg(not(unix))]
mod stub {
    use std::ffi::{OsStr, OsString};
    use std::path::Path;

    use russh::server::Handle;

    #[derive(Clone, Debug)]
    pub(in super::super) struct Relay;

    impl Relay {
        pub(in super::super) fn bind(_: Option<&OsStr>) -> Result<Relay, String> {
            Err("not on this system: podssh serve runs programs on a Unix host".into())
        }
        pub(in super::super) fn path(&self) -> &Path {
            Path::new("")
        }
        pub(in super::super) fn set_operator(&self, _: Option<Handle>) {}
        pub(in super::super) fn start(&self) {}
    }

    pub(in super::super) fn with_agent(env: Vec<(OsString, OsString)>, _: &Path) -> Vec<(OsString, OsString)> {
        env
    }
}

#[cfg(all(test, unix))]
#[path = "agent_relay_tests.rs"]
mod tests;
