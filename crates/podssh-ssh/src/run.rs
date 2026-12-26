//! A whole `podssh ssh` run: the SSH handshake over the caller's stream, each
//! `-J` hop in turn, authentication, then the request. Returns the process
//! exit code.

use std::borrow::Cow;
use std::sync::Arc;

use russh::client::Handle;
use russh::Disconnect;
use tokio::io::{AsyncRead, AsyncWrite};

use crate::handler::Client;
use crate::handshake::{Record, Wait};
use crate::hostkey::Policy;
use crate::known_hosts;
use crate::log::Log;
use crate::options::{Agent, Hop, Options, Request};
use crate::relay_stream::{RelayEnd, RelayStatus};
use crate::retry::{Phase, Retry};
use crate::{auth, forward, retry, session};

// The wait of -N, and its end at Ctrl-C (T-866).
#[path = "run_wait.rs"]
mod wait;

/// podssh's own failures, as OpenSSH's: connection, host key, authentication,
/// and a session that ends without an exit status.
pub const EXIT_FAILURE: i32 = 255;

/// The SSH window that a channel opens with, and the most on a road whose
/// hold for a slow podssh is not known: a window is what the relay holds
/// (its check, `1013` at 2 MiB, does not operate: T-062). The window that the
/// path asks, and each road's cap, are [`crate::pace`]'s (T-661, T-662).
pub(crate) const WINDOW: u32 = 512 * 1024;

/// The most channels of one connection of podssh's client: OpenSSH's own
/// bound (`CHANNELS_MAX_CHANNELS`), where russh's 1024 would refuse a user's
/// busy forward. An open channel costs a few KiB.
pub(crate) const MAX_CHANNELS: usize = 16 * 1024;

/// Run `opts` over `stream`, which reaches the first `-J` hop or, without one,
/// the destination. `relay` is the relay leg's status, when there is one, so a
/// failure can say what the relay reported.
pub async fn run<S>(stream: S, opts: &Options, relay: Option<RelayStatus>, log: Arc<Log>) -> i32
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let outcome = run_outcome(stream, opts, relay, log.clone()).await;
    for line in &outcome.lines {
        log.error(line);
    }
    outcome.code
}

/// How a run ended: its exit code, whether a new connection may try it
/// again (T-025), and the lines of a failure, not yet said, as a try says
/// them in its own words.
#[derive(Debug)]
pub struct Outcome {
    pub code: i32,
    pub retry: Option<Retry>,
    pub lines: Vec<String>,
}

/// [`run`], with its outcome given back instead of said.
pub async fn run_outcome<S>(stream: S, opts: &Options, relay: Option<RelayStatus>, log: Arc<Log>) -> Outcome
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    retry::begin();
    match run_inner(stream, opts, &log).await {
        Ok(code) => Outcome { code, retry: None, lines: Vec::new() },
        // A verdict that ended the connection is final: no try again.
        Err(message) if opts.algorithm_policy.as_ref().is_some_and(|j| j.ended()) => {
            let code = opts.algorithm_policy.as_ref().map_or(EXIT_FAILURE, |j| j.print(&message));
            Outcome { code, retry: None, lines: vec![message] }
        }
        Err(message) => {
            let first = opts.jump.first().unwrap_or(&opts.destination);
            let target = podssh_ws::dial::authority(&first.host, first.port);
            let end = relay.and_then(|r| r.get());
            // The class of `--result-file` (T-054): the relay's abnormal
            // close first, as the lines below name it first.
            match &end {
                Some(RelayEnd::Failed(_)) => crate::outcome::failure_is("relay"),
                Some(RelayEnd::Closed { code: Some(code), .. }) if *code != 1000 => crate::outcome::failure_is("relay"),
                _ if retry::phase() >= Phase::Ready => crate::outcome::failed("session"),
                _ => crate::outcome::failed("connect"),
            }
            let lines = failure_lines(&message, end.as_ref(), &target);
            Outcome { code: EXIT_FAILURE, retry: retry::retry_phase(retry::phase(), end.as_ref()), lines }
        }
    }
}

/// The lines of a failed run. When the relay ended the session abnormally,
/// that is the cause, whatever the SSH client saw after it: the first line
/// names the hop that broke and keeps the relay's code and reason as they
/// are, and a second line says what may help. Else the message, and the
/// relay's own words when it closed with a reason.
pub fn failure_lines(message: &str, relay: Option<&RelayEnd>, target: &str) -> Vec<String> {
    let label = message.split_once(": ").map_or(message, |(label, _)| label);
    let (leg, why) = match relay {
        Some(RelayEnd::Closed { code: Some(code), reason }) if *code != 1000 => {
            (podssh_ws::session::forward_close(Some(*code), reason), format!("relay close {code}: {reason}"))
        }
        Some(RelayEnd::Failed(why)) => (podssh_ws::session::ForwardClose::Client, why.to_string()),
        _ => {
            let mut lines = vec![message.to_string()];
            lines.extend(relay.and_then(RelayEnd::explain));
            return lines;
        }
    };
    let mut lines = vec![format!("{label}: {} ({why})", leg.what(target, "podssh"))];
    let reason = match relay {
        Some(RelayEnd::Closed { reason, .. }) => reason.as_str(),
        _ => "",
    };
    lines.extend(podssh_ws::session::Remedy::remedy(leg, reason).map(|r| r.into_owned()));
    lines
}

/// Why a hop could not be reached or logged in to: a command that maps
/// failures to exit codes (`cp`) reads which.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HopError {
    /// The connection, the forward to the hop, or the handshake failed, or
    /// the login broke before an answer.
    Unreachable(String),
    /// podssh did not accept the host key.
    HostKey(String),
    /// The server refused each way of logging in.
    Auth(String),
    /// The destination refused a forward of `-R`, with `ExitOnForwardFailure`.
    Forward(String),
    /// `--policy` ended the connection before any authentication (T-838):
    /// a mismatch, no reading, or a probe; the judge holds the verdict.
    Policy(String),
}

impl std::fmt::Display for HopError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            HopError::Unreachable(m)
            | HopError::HostKey(m)
            | HopError::Auth(m)
            | HopError::Forward(m)
            | HopError::Policy(m) => {
                write!(f, "{m}")
            }
        }
    }
}

impl std::error::Error for HopError {}

impl HopError {
    /// Its class in `--result-file` (T-054).
    pub fn class(&self) -> &'static str {
        match self {
            HopError::Unreachable(_) => "connect",
            HopError::HostKey(_) => "host-key",
            HopError::Auth(_) => "auth",
            HopError::Forward(_) => "forward",
            HopError::Policy(_) => "policy",
        }
    }
}

/// The SSH connection to each `-J` hop in turn, the destination last, each
/// authenticated: for a session (`ssh`) and for SFTP (`cp`). Every handle
/// stays alive until the end, since each hop's channel runs inside the
/// previous hop's connection.
pub async fn connect_hops<S>(stream: S, opts: &Options, log: &Arc<Log>) -> Result<Vec<Handle<Client>>, HopError>
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    crate::outcome::fresh();
    let hops: Vec<(&Hop, Cow<'_, Options>)> = opts
        .jump
        .iter()
        .enumerate()
        .map(|(i, hop)| (hop, hop_options(opts, i)))
        .chain(std::iter::once((&opts.destination, Cow::Borrowed(opts))))
        .collect();
    let last = hops.len() - 1;
    let mut handles: Vec<Handle<Client>> = vec![connect(stream, hops[0].0, last == 0, &hops[0].1, log).await?];
    for (i, (hop, hop_opts)) in hops.iter().enumerate().skip(1) {
        let previous = handles.last().expect("one handle per hop so far");
        // Within the hop's ConnectTimeout, on a stream that tells whether
        // anything answered behind the hop (T-462).
        let reach = crate::hop::Reach::new(display(hops[i - 1].0), hop, hop_opts.connect_timeout);
        let channel = reach.open(previous, hop, log).await?;
        let heard = channel.heard();
        handles.push(reach.login(heard, connect(channel, hop, i == last, hop_opts, log), log).await?);
    }
    Ok(handles)
}

/// Close each connection, the destination first.
pub async fn disconnect_all(handles: &[Handle<Client>]) {
    for handle in handles.iter().rev() {
        let _ = handle.disconnect(Disconnect::ByApplication, "", "en").await;
    }
}

async fn run_inner<S>(stream: S, opts: &Options, log: &Arc<Log>) -> Result<i32, String>
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let session_follows = !matches!(opts.request, Request::Nothing | Request::StdioForward(_));
    let login = Options { session_follows, ..opts.clone() };
    let handles = connect_hops(stream, &login, log).await.map_err(|e| {
        crate::outcome::failed(e.class());
        podssh_ws::text::said(&e)
    })?;
    run_handles(handles, opts, log).await
}

/// The request of `opts` on `handles`, each hop logged in, and each
/// connection closed at its end; `--upgrade` runs it on the connection that
/// probed the server (T-167).
pub(crate) async fn run_handles(
    mut handles: Vec<Handle<Client>>,
    opts: &Options,
    log: &Arc<Log>,
) -> Result<i32, String> {
    let host = display(&opts.destination);
    // After the login and before the request, as OpenSSH runs it (T-191).
    crate::local_command::run(opts, log).await;
    let result = match &opts.request {
        Request::StdioForward(target) => {
            retry::reached(Phase::Requested);
            let handle = handles.last().expect("the destination");
            with_master(handle, opts, log, async { Ok(forward::stdio(handle, target, log).await) }, Ok(0)).await
        }
        Request::Nothing => {
            // The wait of -N is its request: a drop after it is no failure
            // to try again.
            retry::reached(Phase::Requested);
            wait::nothing(&mut handles, opts, log, &host).await
        }
        _ => {
            let handle = handles.last().expect("the destination");
            let session =
                crate::local::alongside(handle, &opts.local_forwards, log, session::run(handle, opts, &host, log));
            with_master(handle, opts, log, session, Ok(0)).await
        }
    };
    // What each forward carried (T-041), with -v.
    for line in crate::tally::lines() {
        log.verbose(&line);
    }
    disconnect_all(&handles).await;
    result
}

/// Whether this run serves a control socket (T-039).
fn masters(opts: &Options) -> bool {
    #[cfg(unix)]
    return opts.control.is_some();
    #[cfg(not(unix))]
    {
        let _ = opts;
        false
    }
}

/// `work` on `handle`, with the run's control master served meanwhile
/// (T-039); `ended` when a client said `-O exit`, or the master was idle
/// for its `ControlPersist`.
async fn with_master<T>(
    handle: &Handle<Client>,
    opts: &Options,
    log: &Arc<Log>,
    work: impl std::future::Future<Output = T>,
    ended: T,
) -> T {
    #[cfg(unix)]
    {
        let control = opts.control.as_ref().and_then(crate::mux::ControlSlot::take);
        match crate::mux::alongside(handle, control, log, work).await {
            crate::mux::Mastered::Done(out) => out,
            crate::mux::Mastered::Ended(why) => {
                log.verbose(&format!("the control master ended the run: {why:?}"));
                ended
            }
        }
    }
    #[cfg(not(unix))]
    {
        let _ = (handle, opts, log, ended);
        work.await
    }
}

/// The options of hop `i` of `-J`: its own, when the caller resolved them
/// (T-290), with the run's memory of its logins, which each hop shares as
/// it did before; else the connection's.
fn hop_options(opts: &Options, i: usize) -> Cow<'_, Options> {
    match opts.jump_options.get(i) {
        Some(own) => {
            let mut own = own.clone();
            own.remembered = opts.remembered.clone();
            // The road is the connection's: each hop rides it (T-661).
            (own.window_cap, own.load) = (opts.window_cap, opts.load);
            Cow::Owned(own)
        }
        None => Cow::Borrowed(opts),
    }
}

/// The name that `known_hosts` files the key of `hop` under (T-030): `host`,
/// or `[host]:port` off port 22, each hop its own; `HostKeyAlias` as it is,
/// with no port, as OpenSSH files it, when `opts` are the hop's own: the
/// destination's, or a jump hop's from its own blocks (T-290). A jump hop
/// never takes the destination's alias: its key is another server's.
/// `podssh status` names a destination's key by it too (T-1132).
pub fn hop_key_name(hop: &Hop, is_destination: bool, opts: &Options) -> String {
    match &opts.host_key_alias {
        Some(alias) if is_destination || opts.destination == *hop => alias.clone(),
        _ => known_hosts::host_name(&hop.host, hop.port),
    }
}

/// The SSH handshake and login for one hop; for an `ssh+tls://` hop
/// (T-372), over TLS checked for its host first, on the stream that reached
/// it: TCP, or a channel of the hop before it.
pub(crate) async fn connect<S>(
    stream: S,
    hop: &Hop,
    is_destination: bool,
    opts: &Options,
    log: &Arc<Log>,
) -> Result<Handle<Client>, HopError>
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    if !hop.tls {
        return login(stream, hop, is_destination, opts, log).await;
    }
    let label = display(hop);
    log.verbose(&format!("TLS with {label}, its certificate checked for {}", hop.host));
    match podssh_ws::tls_over(stream, &hop.host, &opts.tls_trust, opts.connect_timeout).await {
        Ok(tls) => login(tls, hop, is_destination, opts, log).await,
        Err(e) => Err(HopError::Unreachable(format!("{label}: TLS: {}", podssh_ws::text::said(&e)))),
    }
}

async fn login<S>(
    stream: S,
    hop: &Hop,
    is_destination: bool,
    opts: &Options,
    log: &Arc<Log>,
) -> Result<Handle<Client>, HopError>
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let user = hop.user.clone().unwrap_or_else(|| opts.user.clone());
    let policy = Policy {
        name: hop_key_name(hop, is_destination, opts),
        strict: opts.strict_host_key_checking,
        user_files: opts.user_known_hosts.clone(),
        no_user_file: opts.no_user_known_hosts,
        global_files: opts.global_known_hosts.clone(),
        batch_mode: opts.batch_mode,
        pin: if is_destination { opts.host_key_pin.clone() } else { None },
        fingerprints: if is_destination { opts.host_key_fingerprints.clone() } else { Vec::new() },
        // A jump hop is reached over the same road as the first hop.
        direct_road: opts.direct_road,
    };
    let size = crate::pace::packet::Size::new(opts.load);
    let mut config = client_config(opts, &policy);
    config.packet_size_now = Some(size.shared());
    config.session_with_login = is_destination && opts.session_follows;
    let config = Arc::new(config);
    // Only the destination may use the agent (-A) and the display (-X),
    // never a jump hop.
    let forwarded = if is_destination { opts.forward_agent.clone() } else { Agent::Off };
    let x11 = if is_destination { opts.forward_x11.clone() } else { None };
    // A hop's channel carries the next connection, which paces its own (T-661).
    let pace = crate::pace::Pace::new(!is_destination, opts.window_cap).carrying(opts.load, size);
    let client = Client::new(policy, log.clone()).forwarding_agent(forwarded).forwarding_x11(x11);
    let client = client.limiting(&opts.algorithms).pacing(pace);
    // The policy judges the destination alone, as -A and -X serve it alone.
    let judge = if is_destination { opts.algorithm_policy.clone() } else { None };
    let client = client.judging(judge.clone());
    let client = client.listening(is_destination.then(|| crate::outcome::here().listeners()));
    // What the handshake sees, for its line when it does not finish (T-588).
    let record = Record::default();
    let client = client.recording(record.clone());
    let (refusal, disconnect, forwards) = (client.refusal(), client.disconnect(), client.forwards());
    let agent = client.agent_forward();
    if is_destination {
        crate::remote::set_destination(forwards.clone());
    }
    let label = display(hop);
    log.verbose(&format!("SSH handshake with {label}"));
    // The road's words are the first hop's, and a node has no -J.
    let road = opts.road.as_ref().filter(|_| opts.jump.is_empty());
    let wait = Wait { label: &label, limit: opts.connect_timeout, road, log };
    let handshake = russh::client::connect_stream(config, record.watch(stream), client);
    let started = std::time::Instant::now();
    let mut handle = match wait.run(&record, handshake).await {
        Err(timed_out) => return Err(HopError::Unreachable(timed_out)),
        Ok(Err(russh::Error::UnknownKey)) => {
            let why = refusal.lock().unwrap_or_else(|e| e.into_inner()).take();
            if judge.as_ref().is_some_and(|j| j.ended()) {
                let why = why.unwrap_or_else(|| "the policy ended the connection".into());
                return Err(HopError::Policy(format!("{label}: {why}")));
            }
            // russh refuses this one itself, before podssh's check.
            let not_a_host = "host key verification failed: the server showed a user certificate as its host key";
            return Err(HopError::HostKey(why.unwrap_or_else(|| not_a_host.into())));
        }
        Ok(Err(e)) => {
            // The server's own words, when it sent a disconnect, name the
            // cause better than the closed stream does.
            let said = disconnect.lock().unwrap_or_else(|e| e.into_inner()).take();
            let other = record.other_line();
            return Err(HopError::Unreachable(match said {
                Some(said) => format!("{label}: the server ended the connection: {said}"),
                // Another service answered, then closed (a reset too): name
                // its line as a server that stays open is named.
                None if other.is_some() => format!(
                    "{label}: no SSH version line came; the server sent {:?} and closed the connection",
                    other.unwrap_or_default()
                ),
                // What happened, not the closed stream's words (T-821): a
                // proxy on the way can take a target that it cannot reach.
                None if record.nothing_came() && closed(&e) => format!(
                    "{label}: the connection was taken and then closed after {:.1} s with no byte of the server",
                    started.elapsed().as_secs_f64()
                ),
                None => format!("{label}: {}", describe(&e)),
            }));
        }
        Ok(Ok(handle)) => handle,
    };
    // The first key exchange's binding, before the server can ask for the
    // agent: `-A` binds the agent with it (T-279).
    if let Some(binding) = handle.agent_session_binding() {
        agent.set_binding(binding);
    }
    crate::remote::keep(&handle, &forwards);
    retry::reached(Phase::Auth);
    let method = auth::authenticate(&mut handle, &user, &hop.host, hop.port, opts, log).await.map_err(|e| match e {
        // A server that ended the connection after too many failures says
        // so in its disconnect; the refusal keeps it (T-1237).
        auth::AuthError::Refused(m) => match disconnect.lock().unwrap_or_else(|e| e.into_inner()).take() {
            Some(said) => HopError::Auth(format!("{m}\n  the server ended the connection: {said}")),
            None => HopError::Auth(m),
        },
        auth::AuthError::Broke(m) => {
            // A disconnect that the server sent says why; a request that
            // met the closed session says only "Channel send error".
            let said = disconnect.lock().unwrap_or_else(|e| e.into_inner()).take();
            HopError::Unreachable(match said {
                Some(said) => format!("{label}: the server ended the connection: {said}"),
                None => m,
            })
        }
    })?;
    log.verbose(&format!("authenticated to {label} as {user}"));
    if is_destination {
        retry::reached(Phase::Ready);
        crate::outcome::logged_in(record.version(), method);
    }
    // The forwards of `-R` are the destination's; asked again after each new
    // connection of a run (`--persist`).
    if is_destination && !opts.remote_forwards.is_empty() {
        retry::reached(Phase::Requested);
        crate::remote::request(&handle, &forwards, opts, log).await?;
    }
    Ok(handle)
}

/// `host`, or `host:port` when the port is not 22 (`[v6]:port` for an
/// IPv6 address); a hop of TLS by its scheme, `ssh+tls://host:port`.
pub(crate) fn display(hop: &Hop) -> String {
    if hop.tls {
        format!("ssh+tls://{}", podssh_ws::dial::authority(&hop.host, hop.port))
    } else if hop.port == 22 {
        hop.host.clone()
    } else {
        podssh_ws::dial::authority(&hop.host, hop.port)
    }
}

use crate::run_words::closed;
pub use crate::run_words::describe;

#[path = "run_config.rs"]
mod config;
use config::client_config;

#[cfg(test)]
#[path = "run_tests.rs"]
mod tests;
