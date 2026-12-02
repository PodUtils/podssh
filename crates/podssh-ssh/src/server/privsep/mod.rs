//! The privilege separation of `podssh serve` (T-1074, GitHub #370): the
//! process that serves the network keeps `NoNewPrivs` and gives up its
//! capabilities (T-698), and each session's program starts from a helper
//! that serve forks before that drop, so that `sudo`, `su`, `newuidmap` and
//! `newgidmap` work in a session as under sshd.
//!
//! The helper (`helper.rs`, its start in `fork.rs`) holds no socket of the
//! network: at its start it closes each descriptor but its end of a private
//! `SOCK_SEQPACKET` socketpair, and puts the null device on 0, 1 and 2. It
//! takes one kind of request (`codec.rs`): a program, its argv\[0\], its
//! arguments, its environment and its directory, with its standard files
//! (three pipes, or a pty's slave) and a socket for the replies passed by
//! `SCM_RIGHTS`; each part has a bound, and a request that breaks one is
//! refused. It runs each as the account that runs serve, with each signal's
//! default action: it never changes its uid, holds no capability, leads a
//! session of its own, and ends with serve (`PR_SET_PDEATHSIG`, and a check
//! of its parent at each request); a thread of serve reaps it.
//!
//! What it does not do: it cannot tell a request after a login from a
//! request of a serve that a fault took over, as sshd's monitor can, which
//! does the authentication itself. So a fault of serve's network process
//! that runs code before a login gets, through the helper, an exec with no
//! `NoNewPrivs`: a set-user-ID `sudo` of a NOPASSWD rule, `newuidmap` within
//! the account's subordinate ids. That is why serve forks it only where
//! `--privsep auto` or `require` asks.
//!
//! A tty that serve answers (`notify/`, T-776) runs where serve runs: its
//! filter needs `NoNewPrivs`.

pub mod codec;

#[cfg(target_os = "linux")]
mod client;
#[cfg(target_os = "linux")]
mod fork;
#[cfg(target_os = "linux")]
mod helper;
#[cfg(target_os = "linux")]
mod sys;

#[cfg(target_os = "linux")]
pub use client::{Child, Ends, Failure, Reader, Writer, FIRST_WAIT};
#[cfg(target_os = "linux")]
pub use fork::start;

use std::ffi::OsString;
use std::path::PathBuf;

/// A program of a session, as either path starts it: here by
/// [`Spec::command`], or by the helper from [`Spec::request`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Spec {
    pub program: PathBuf,
    pub arg0: OsString,
    pub args: Vec<OsString>,
    /// The whole environment: nothing of serve's own is added.
    pub env: Vec<(OsString, OsString)>,
    pub cwd: PathBuf,
}

#[cfg(unix)]
impl Spec {
    /// The command of this program in this process: its standard files
    /// and its session are the caller's.
    pub fn command(&self) -> tokio::process::Command {
        let mut cmd = tokio::process::Command::new(&self.program);
        cmd.arg0(&self.arg0).args(&self.args).env_clear().envs(self.env.iter().map(|(k, v)| (k, v)));
        cmd.current_dir(&self.cwd);
        cmd
    }

    /// The helper's request for this program, in a session of its own,
    /// with fd 0 its controlling tty where `session` says so, and held for
    /// a scope (T-122) where `hold` is true.
    pub fn request(&self, session: codec::Session, hold: bool) -> codec::Request {
        use std::os::unix::ffi::OsStrExt;
        fn bytes(s: &std::ffi::OsStr) -> Vec<u8> {
            s.as_bytes().to_vec()
        }
        codec::Request {
            session,
            hold,
            program: bytes(self.program.as_os_str()),
            arg0: bytes(&self.arg0),
            cwd: bytes(self.cwd.as_os_str()),
            args: self.args.iter().map(|a| bytes(a)).collect(),
            vars: self.env.iter().map(|(k, v)| (bytes(k), bytes(v))).collect(),
        }
    }
}

/// The way to serve's helper, shared by each session of the process. None
/// is made on a system other than Linux, where serve keeps no
/// `NoNewPrivs` apart.
#[derive(Clone)]
pub struct Helper {
    #[cfg(target_os = "linux")]
    control: std::sync::Arc<client::Control>,
}

impl std::fmt::Debug for Helper {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Helper")
    }
}
