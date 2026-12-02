//! The SSH server of `podssh serve` (T-107, milestone M5): russh's server
//! over one stream that the caller gives, its host key in a state file, and
//! public-key authentication against the authorized keys.
//!
//! It never listens: the stream is the caller's (stdin and stdout for
//! `--stdio`, as `sshd -i`; a node's session; a connection that the
//! listener of `--listen` accepted, under the caps and the deadline of
//! `listen.rs`, T-124 and T-631). A command and a shell
//! run on pipes (T-108), with the shell that T-222 finds, or on a pty where
//! a master opens at the request (T-110); direct-tcpip dials from this host
//! (T-109); the `sftp` subsystem is served in the process (T-112). Where no
//! pty opens (T-111), the request is refused with the reply that the client
//! waits for. The options of each key line (`command=`, `no-pty`,
//! `permitopen=`, `from=`, `restrict`...) limit what it may do (T-114).
//! A stop says why to each client and hangs up each child, and the keys
//! can be read again while it serves (T-117, `stop.rs`); a reload that takes
//! a key out ends its sessions when asked (T-842, `live.rs`). The algorithms
//! that it offers are one stated set (T-841, `algorithms.rs`); an RSA host
//! key signs through aws-lc-rs, never russh's `rsa` (T-856, `host_sign.rs`);
//! a client policy refuses a client by its KEXINIT before authentication
//! (T-838, `policy_gate.rs`). With `--share`, a login shell on a pty or on
//! serve's own tty (T-861) is offered by two names, one that types and one that watches (T-837,
//! `share.rs`); its owner deletes or rotates a name by the subsystem
//! `share@podssh` (T-860, `share_ctl.rs`). A login shell on a pty can
//! outlive its channel when its client asks: it is kept for a lease, and a
//! later login of the same key joins it by name (T-159, `kept.rs`), with
//! the modes and a redraw where its terminal may be new (T-161,
//! `kept_screen.rs`). A login shell on a tty is shown the message of the
//! day first (T-119, `motd.rs`), and with `--shell-integration` its prompts
//! and commands are marked (T-120, `marks.rs`). Where systemd is there, each pty child runs in a
//! transient scope of its own (T-122, `scope.rs`). A client's `-R` is
//! published with no bind where the settings give a way (T-123,
//! `remote_forward.rs`). `--audit-log FILE` records the logins, sessions
//! and forwards as chained JSON lines (T-116, `audit/`); `--totp FILE` asks
//! each key for a one-time code after it (T-115, `totp/`). With
//! `--gateway FILE` the login name picks an upstream, where serve logs in
//! with a certificate of its own, and each channel is carried there
//! (T-836, `gateway/`), or an approval service names it (T-1087).
//! A user certificate of a CA that `--trusted-user-ca-keys` or a
//! `cert-authority` line names logs in, and `--revoked-keys` refuses the
//! keys of its list; the host key is offered with its certificate where
//! `--host-certificate` gives one (T-1078, `user_cert.rs`, `revoked.rs`).
//! Where serve forked its helper, each program starts there, with no
//! `NoNewPrivs` (T-1074, `privsep/`, `spawned.rs`).

pub mod algorithms;
pub mod audit;
mod authorized;
mod channel;
#[cfg(unix)]
mod child;
mod direct;
// direct-tcpip to a guest's vsock, with --allow-vsock (T-1085).
mod direct_guest;
pub mod env;
// The pty's screen as frames, for a channel that asked (T-303).
mod frames;
pub mod gateway;
mod handler;
mod host_cert;
pub mod host_key;
mod host_sign;
mod kept;
mod kept_ask;
mod kept_join;
mod kept_record;
mod kept_replay;
#[cfg(unix)]
mod kept_run;
mod kept_screen;
mod kept_shelf;
#[cfg(unix)]
mod line;
pub mod listen;
pub mod live;
pub mod marks;
pub mod motd;
#[cfg(all(target_os = "linux", any(target_arch = "x86_64", target_arch = "aarch64")))]
pub mod notify;
pub mod options;
mod policy_gate;
mod program;
// The reports of local echo, from a pty's channel (T-160).
#[cfg(unix)]
mod predict;
// The count of local echo, which a shared shell's seats take too (T-896).
mod predict_count;
// A session's program started with no NoNewPrivs, by a helper (T-1074).
pub mod privsep;
#[cfg(unix)]
pub mod pty;
#[cfg(unix)]
mod pty_child;
#[cfg(target_os = "linux")]
pub mod pty_devpts;
mod pty_grant;
mod pty_mode;
pub mod remote_forward;
pub mod revoked;
pub mod rules;
pub mod scope;
#[cfg(unix)]
pub mod sftp;
pub mod share;
mod share_ctl;
#[doc(hidden)]
pub mod share_measure;
// Local echo's reports from a shell shared by name (T-896).
mod share_told;
mod share_view;
#[cfg(unix)]
pub mod shell;
#[cfg(unix)]
mod spawned;
mod start;
pub mod stop;
pub mod totp;
pub mod window;

use std::borrow::Cow;
use std::ffi::OsString;
use std::net::IpAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use russh::keys::PrivateKey;
use russh::{MethodKind, MethodSet, SshId};
use tokio::io::{AsyncRead, AsyncWrite};

pub use authorized::{parse_line, Admission, Authorized, Line, Read, SKEW as CERTIFICATE_SKEW};
pub use direct::{DIAL_LIMIT, MAX_FORWARDS};
pub use host_cert::host_certificate;
pub use host_key::{HostKey, StateFiles};
pub use kept::{KILL_AFTER, PER_KEY, RING, TOTAL};
pub use live::{Ended, Reloaded};
pub use options::{Permit, Rules};
pub use pty_mode::PtyMode;
pub use rules::Context;
pub use stop::{Control, Keys, Stage};

/// How often the server asks a silent client whether it is there, as the
/// relay's own keepalive does (`docs/relay.md`).
pub const KEEPALIVE: Duration = Duration::from_secs(60);

/// The server's settings: public keys alone (russh's default also offers
/// passwords), the window of podssh's client (to start: [`window`]), no cut of an idle session
/// (russh's default cuts at 600 s), a keepalive, the algorithms of
/// podssh's own stated set, never russh's default of the day (T-841), and
/// the signer of the host key, which keeps an RSA key from russh (T-856).
pub fn config(host_key: PrivateKey) -> russh::server::Config {
    let signer = host_sign::HostSigner::of(&host_key);
    russh::server::Config {
        server_id: SshId::Standard(Cow::Owned(server_id())),
        methods: MethodSet::from(&[MethodKind::PublicKey][..]),
        keys: vec![host_key],
        preferred: algorithms::SERVED,
        window_size: crate::run::WINDOW,
        inactivity_timeout: None,
        keepalive_interval: Some(KEEPALIVE),
        // OpenSSH's client asks with `none` first, to learn the methods: an
        // answer to it tells nothing, so it need not wait.
        auth_rejection_time_initial: Some(Duration::ZERO),
        host_key_signer: Some(Arc::new(signer)),
        ..russh::server::Config::default()
    }
}

/// serve's version line, without its CR LF: russh's and a listener's
/// refusal say the same (T-124).
fn server_id() -> String {
    format!("SSH-2.0-podssh_{}", env!("CARGO_PKG_VERSION").replace('-', "_"))
}

/// What a session may run (T-108, T-222): the `env` requests let in, the
/// shell, and the environment that each child starts from; and whether a
/// client may forward (T-109).
#[derive(Debug, Clone, Default)]
pub struct Settings {
    /// `--accept-env`'s patterns; none takes [`env::DEFAULT_ACCEPT`].
    pub accept_env: Vec<String>,
    /// `--shell`: the one shell, strict; none searches (T-222).
    pub shell: Option<PathBuf>,
    /// `--no-shell`: no command and no shell run.
    pub no_shell: bool,
    /// The environment of each child before its own variables; None reads
    /// this process's at each start, as a test gives one of its own.
    pub base_env: Option<Vec<(OsString, OsString)>>,
    /// `--no-forwarding`: each direct-tcpip channel is refused.
    pub no_forwarding: bool,
    /// `--allow-vsock`: a direct-tcpip channel to `vsock/CID` opens that
    /// guest's vsock (T-1085); else it is refused.
    pub allow_vsock: bool,
    /// The most forwards open at once on one connection; None is
    /// [`MAX_FORWARDS`], as a test gives a smaller bound.
    pub max_forwards: Option<usize>,
    /// The masters that a `pty-req` tries; None is `pty::PTMX`, as a test
    /// names a missing one to see the refusal on a host that has a pty.
    pub ptmx: Option<Vec<PathBuf>>,
    /// Whether a `pty-req` that no master of `ptmx` serves tries a devpts
    /// instance of podssh's own (T-775); None is yes with the default
    /// masters and no with a test's, so that a test's missing master
    /// still sees the refusal.
    pub devpts: Option<bool>,
    /// Where a `pty-req` meets no pty: `Auto` makes serve the line
    /// discipline (T-111) with the default masters, and with a test's
    /// `ptmx` refuses as before; `Line` always does, with no pty tried;
    /// `No` refuses (`--pty`).
    pub pty: PtyMode,
    /// The time limit of each file-system call of the SFTP server (T-112);
    /// None is `sftp::CALL_LIMIT`, as a test gives a shorter one.
    pub sftp_limit: Option<Duration>,
    /// The client's address, for the `from=` of a key line (T-114): a TCP
    /// socket's peer where serve's stream is one; None for a pipe, where
    /// no `from=` matches.
    pub peer: Option<IpAddr>,
    /// Where serve says a line for its operator: a key that a line refused,
    /// a request that a key's rules refused. None says nothing.
    pub say: Option<Say>,
    /// `--revoke-ends-sessions` (T-842): a reload that takes a key out ends
    /// that key's sessions, and a key's `expiry-time=` ends them at its
    /// time. Off, a session goes on under the rules it logged in with.
    pub revoke_ends_sessions: bool,
    /// `--policy FILE` (T-838): a client whose first KEXINIT the policy
    /// does not pass is refused before authentication. None judges nothing.
    pub policy: Option<Arc<crate::policy::Policy>>,
    /// `--share` (T-837): each login shell on a pty is offered by two names,
    /// told once to its owner. Off, the login name selects nothing.
    pub share: bool,
    /// The message of the day of a login shell on a tty (T-119): the CLI's
    /// `--motd FILE`, else `/etc/motd`. None shows none, as a test needs on
    /// a host whose `/etc/motd` it does not know.
    pub motd: Option<motd::Motd>,
    /// `--shell-integration` (T-120): a login shell on a tty gets the marks
    /// of OSC 133 and OSC 7. Off, nothing is added.
    pub shell_integration: bool,
    /// What moves each pty child into a transient scope of its own (T-122):
    /// found by the CLI's probe of systemd at the start. None starts each
    /// child where serve is, as on a host with no systemd.
    pub scope: Option<scope::Tool>,
    /// What publishes a client's `-R` with no bind (T-123); None refuses
    /// each `tcpip-forward`, as russh's default did.
    pub remote: Option<remote_forward::Publisher>,
    /// `--keep-lease` (T-159): how long a login shell on a pty that its
    /// client detached waits for a client; zero keeps no shell.
    pub keep_lease: Duration,
    /// `--audit-log FILE` (T-116): each login, session and forward as a
    /// chained JSON line. None records nothing.
    pub audit: Option<Arc<audit::Audit>>,
    /// `--totp FILE` (T-115): a key that passed must give a one-time code
    /// by keyboard-interactive. None asks for none.
    pub totp: Option<Arc<totp::Totp>>,
    /// `--gateway FILE` (T-836): the route table; each login goes upstream,
    /// and nothing runs here. None serves this host.
    pub gateway: Option<Arc<gateway::Table>>,
    /// `--gateway approve:URL` (T-1087): the service that decides each login.
    pub approval: Option<Arc<gateway::approve::Approval>>,
    /// `--host-certificate FILE` (T-1078): the host key's certificate,
    /// offered beside the key to a client that asks for one. None offers
    /// the key alone.
    pub host_certificate: Option<russh::keys::Certificate>,
    /// serve's helper (T-1074): each session's program starts there, with
    /// no `NoNewPrivs`. None starts each in this process.
    pub helper: Option<privsep::Helper>,
}

/// A sink for serve's lines (its stderr, for the CLI).
#[derive(Clone)]
pub struct Say(pub Arc<dyn Fn(&str) + Send + Sync>);

impl std::fmt::Debug for Say {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Say")
    }
}

impl Settings {
    /// The environment that each child starts from.
    pub fn base(&self) -> Vec<(OsString, OsString)> {
        self.base_env.clone().unwrap_or_else(|| std::env::vars_os().collect())
    }

    /// Say `line` where the settings say lines.
    pub fn say(&self, line: &str) {
        if let Some(Say(say)) = self.say.as_ref() {
            say(line);
        }
    }
}

/// Serve one SSH connection over `stream` until the client leaves, with
/// the default [`Settings`]. `Err` is why the connection failed, in words
/// for a line of the caller.
pub async fn serve<S>(stream: S, host_key: PrivateKey, authorized: Arc<Authorized>) -> Result<(), String>
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    serve_with(stream, host_key, authorized, Arc::new(Settings::default())).await
}

/// [`serve`] with the settings of the command line.
pub async fn serve_with<S>(
    stream: S,
    host_key: PrivateKey,
    authorized: Arc<Authorized>,
    settings: Arc<Settings>,
) -> Result<(), String>
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    serve_under(stream, host_key, Keys::from(authorized), settings, Control::new()).await
}

/// [`serve_with`] under the caller's `control` (T-117): its stop ends the
/// connection with a reason and hangs up each child, and `keys` is the set
/// that a reload replaces, shared with each other connection of the server.
/// A stop is a clean end: `Ok`.
pub async fn serve_under<S>(
    stream: S,
    host_key: PrivateKey,
    keys: Keys,
    settings: Arc<Settings>,
    control: Control,
) -> Result<(), String>
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    serve_inner(stream, host_key, keys, settings, control, None).await
}

/// [`serve_under`] for a connection that a listener let in (T-124,
/// T-631): its places under the caps are held for its life, and with no
/// login by its deadline it ends, the client told why. That end is `Err`,
/// a line for serve's log.
pub async fn serve_admitted<S>(
    stream: S,
    host_key: PrivateKey,
    keys: Keys,
    settings: Arc<Settings>,
    control: Control,
    admitted: listen::Admitted,
) -> Result<(), String>
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let listen::Admitted { all, login } = admitted;
    let ended = serve_inner(stream, host_key, keys, settings, control, Some(login)).await;
    drop(all);
    ended
}

async fn serve_inner<S>(
    stream: S,
    host_key: PrivateKey,
    keys: Keys,
    settings: Arc<Settings>,
    control: Control,
    login: Option<listen::Login>,
) -> Result<(), String>
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    // No key, no login: the caller refuses the start first, and this holds
    // it for each other caller. A gateway's keys are its routes' or service's.
    if keys.is_empty() && settings.gateway.is_none() && settings.approval.is_none() {
        return Err("no authorized key: nobody could log in".into());
    }
    let stage = control.watch();
    if *stage.borrow() != Stage::Serving {
        return Ok(());
    }
    // An approval gateway reads the first lines itself (T-1087).
    let (stream, approval) =
        gateway::approve::preamble::arrive_for(stream, settings.approval.as_ref(), settings.peer).await?;
    let mut config = config(host_key);
    config.methods = gateway::approve::methods(approval.is_some()).unwrap_or(config.methods);
    // russh offers a certificate only with its own key, which the start
    // checked (`host_key::host_certificate`).
    config.certificates = settings.host_certificate.iter().cloned().collect();
    let config = Arc::new(config);
    // In the server's table from the first byte: a reload that comes during
    // the login still finds the connection (T-842).
    let conn = control.live.join(settings.peer);
    let revoked = conn.watch();
    // A client policy judges the client's KEXINIT as it passes (T-838); a
    // refusal ends the connection as a revoke does.
    let stream = policy_gate::Gated::new(stream, &conn, &settings);
    let watched = Watched { control: &control, conn: &conn, stage, revoked, login };
    let (ctl, joined) = (control.clone(), conn.clone());
    match (settings.gateway.clone(), approval) {
        (None, None) => drive(config, stream, handler::Served::new(keys, settings, ctl, joined), watched).await,
        (table, up) => drive(config, stream, gateway::Gateway::new(table, up, settings, ctl, joined), watched).await,
    }
}

/// What a connection's run watches beside the client: the server's stop,
/// the end of this connection by a reload, and a listener's deadline.
struct Watched<'a> {
    control: &'a Control,
    conn: &'a live::Conn,
    stage: tokio::sync::watch::Receiver<Stage>,
    revoked: tokio::sync::watch::Receiver<Option<String>>,
    login: Option<listen::Login>,
}

/// Run `handler`'s connection over `stream` until the client leaves, a stop
/// or a reload ends it, or a listener's deadline passes.
async fn drive<S, H>(
    config: Arc<russh::server::Config>,
    stream: S,
    handler: H,
    watched: Watched<'_>,
) -> Result<(), String>
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    H: russh::server::Handler<Error = russh::Error> + Send + 'static,
{
    let Watched { control, conn, mut stage, mut revoked, login } = watched;
    let started = russh::server::run_stream(config, stream, handler);
    // A listener's deadline holds from the accept: russh waits for the
    // client's version line with no bound of its own here (T-631).
    let started = match login.as_ref().map(|login| (login.at, login.silent())) {
        None => started.await,
        Some((at, silent)) => tokio::time::timeout_at(at, started).await.map_err(|_| silent)?,
    };
    let mut running = started.map_err(|e| ended(&e))?;
    let handle = running.handle();
    let reaped = listen::reaped(login, conn.logged_in());
    let result = tokio::select! {
        result = &mut running => result,
        () = stop::reached(&mut stage, Stage::Stopping) => {
            stop::wind_down(handle, control, &control.groups, stop::STOPPING, running).await;
            return Ok(());
        }
        // The key was taken out by a reload, or expired: this connection
        // alone ends, as a stop ends each.
        told = live::ended(&mut revoked) => {
            stop::wind_down(handle, control, conn.groups(), &told, running).await;
            return Ok(());
        }
        // No login by the listener's deadline: the client hears the limit,
        // and serve's log gets the same line.
        told = reaped => {
            stop::wind_down(handle, control, conn.groups(), &told, running).await;
            return Err(format!("{}: closed", told.trim_start_matches("podssh serve: ")));
        }
    };
    match result {
        Ok(()) => Ok(()),
        // The client's own end of the connection.
        Err(russh::Error::Disconnect | russh::Error::HUP) => Ok(()),
        Err(russh::Error::IO(e)) => closed(&e, conn.accepted()),
        Err(e) => Err(ended(&e)),
    }
}

/// An I/O error at the end of a connection (T-869). A client that closed
/// the stream after its login ended it: OpenSSH closes with no DISCONNECT
/// after a refused forward (`early eof`), and leaves before reading serve's
/// last bytes (`Broken pipe`), each at a normal end. Before a login it is
/// one true line; any other error is a failure.
fn closed(e: &std::io::Error, accepted: bool) -> Result<(), String> {
    use std::io::ErrorKind::{BrokenPipe, ConnectionAborted, ConnectionReset, UnexpectedEof};
    match e.kind() {
        BrokenPipe | ConnectionAborted | ConnectionReset | UnexpectedEof if accepted => Ok(()),
        BrokenPipe | ConnectionAborted | ConnectionReset | UnexpectedEof => {
            Err(format!("the client closed the connection before it logged in ({})", podssh_ws::text::said(&e)))
        }
        _ => Err(format!("the SSH connection failed: {}", podssh_ws::text::said(&e))),
    }
}

/// The words of a connection that failed.
fn ended(e: &russh::Error) -> String {
    format!("the SSH connection failed: {}", podssh_ws::text::said(&e))
}

#[cfg(test)]
mod tests {
    use std::io::{Error, ErrorKind};

    use super::closed;

    /// Each kind of a client's close, after a login and before one; any
    /// other error stays a failure (T-869).
    #[test]
    fn a_close_by_the_client_after_its_login_is_its_end() {
        let kinds =
            [ErrorKind::UnexpectedEof, ErrorKind::BrokenPipe, ErrorKind::ConnectionReset, ErrorKind::ConnectionAborted];
        for kind in kinds {
            let e = Error::new(kind, "the words");
            assert_eq!(closed(&e, true), Ok(()), "{kind:?}");
            let said = closed(&e, false).expect_err("before a login");
            assert!(said.starts_with("the client closed the connection before it logged in"), "{kind:?}: {said}");
        }
        for accepted in [true, false] {
            let said = closed(&Error::new(ErrorKind::InvalidData, "bad mac"), accepted).expect_err("a failure");
            assert_eq!(said, "the SSH connection failed: bad mac");
        }
    }
}
