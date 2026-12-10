//! `podssh serve --stdio` (T-107, milestone M5): podssh's own SSH server
//! for one connection on stdin and stdout, as `sshd -i`, so that OpenSSH's
//! client reaches it through a ProxyCommand and nothing listens (rule 2 of
//! `AGENTS.md`). The server is `podssh_ssh::server`; this file is the
//! command line: the authorized keys, the shell that sessions run (T-222),
//! the host key in its state file, the drop of each capability of the start
//! (T-698), then the connection, whose forwards the server dials (T-109),
//! until the client leaves or a signal stops it; SIGHUP reads the keys
//! again (T-117, `serve_keys.rs`), also under NAME (T-855).
//! The options of each key line are its rules (T-114): a line whose options
//! cannot all be honoured is passed over, and said. `--policy FILE` judges
//! each client's KEXINIT before authentication (T-838). `--share` offers
//! each login shell on a pty by two names (T-837). Under NAME, a shell that
//! its client detached is kept for `--keep-lease` (T-159, `serve_keep.rs`).
//! `--motd FILE` is the message of the day of a login shell on a tty
//! (T-119); `--shell-integration` marks its prompts and commands (T-120).
//! Where a probe finds systemd, each pty child runs in a transient scope of
//! its own (T-122). `--listen ADDR` serves each connection of a listener
//! that the user asks for (T-124, `serve_listen.rs`). `--audit-log FILE`
//! records each login, session and forward (T-116, `serve_audit.rs`).
//! `--totp FILE` asks each key for a one-time code (T-115, `serve_totp.rs`).
//! A client's `-R` is a pair of the relay, whose node runs here, with no
//! bind (T-123, `serve_forward.rs`). `--gateway FILE` sends each login to
//! the upstream of its route (T-836, `serve_gateway.rs`); `--gateway net:NAME`
//! takes the routes of the net's signed document (T-902); `--gateway
//! approve:URL` asks an approval service at each login (T-1087,
//! `serve_gateway_approve.rs`). A user certificate of a trusted CA logs in,
//! the revoked keys are refused, and the host key is offered with its
//! certificate (T-1078, `serve_cert_files.rs`, `serve_host.rs`). Each
//! session's program starts from a helper with no NoNewPrivs (T-1074,
//! `serve_privsep.rs`). NAME's node takes `podssh node`'s flags and a named
//! tunnel's token (T-1075, `serve_node.rs`).

use std::io::{IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use clap::ArgMatches;
use podssh_relay::cache::{self, Others};
use podssh_ssh::server::motd::{self, Motd};
use podssh_ssh::server::{host_key, HostKey, Keys, PtyMode, Say, Settings, StateFiles};

use crate::exit_codes::{EXIT_NOT_IMPLEMENTED, EXIT_USAGE};
use crate::relay_settings::Refusal;
use crate::serve_keys;

/// Every value `podssh serve` accepts, as typed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ServeArgs {
    pub stdio: bool,
    /// `podssh serve NAME`: the label of a pair, whose node this serves
    /// (T-107, Approach item 5).
    pub name: Option<String>,
    /// `--listen ADDR`, each one bound (T-124).
    pub listen: Vec<String>,
    /// `--max-connections N` (T-124).
    pub max_connections: Option<String>,
    /// `--pending-max N` and `--login-timeout SECS` (T-631).
    pub pending_max: Option<String>,
    pub login_timeout: Option<String>,
    pub host_key: Option<String>,
    pub authorized_key: Vec<String>,
    pub authorized_keys: Vec<String>,
    pub accept_env: Vec<String>,
    pub shell: Option<String>,
    pub no_shell: bool,
    pub no_forwarding: bool,
    /// `--allow-vsock`: a client's jump to a guest's vsock (T-1085).
    pub allow_vsock: bool,
    /// `--revoke-ends-sessions` (T-842).
    pub revoke_ends_sessions: bool,
    /// `--policy FILE`: a client policy (T-838).
    pub policy: Option<String>,
    /// `--share`: a login shell offered by name (T-837).
    pub share: bool,
    /// `--keep-lease TIME`: how long a detached shell waits (T-159).
    pub keep_lease: Option<String>,
    /// `--audit-log FILE`, `--audit-commands` and `--audit-verify FILE`
    /// (T-116).
    pub audit_log: Option<String>,
    pub audit_commands: bool,
    pub audit_verify: Option<String>,
    /// `--totp FILE` and `--totp-new FILE` (T-115).
    pub totp: Option<String>,
    pub totp_new: Option<String>,
    /// `--trusted-user-ca-keys`, `--cert-principals`, `--revoked-keys` and
    /// `--host-certificate` (T-1078).
    pub trusted_user_ca_keys: Option<String>,
    pub cert_principals: Option<String>,
    pub revoked_keys: Option<String>,
    pub host_certificate: Option<String>,
    /// `--gateway FILE`: the route table of a gateway (T-836); `net:NAME`,
    /// the routes of the net's document, with its flags (T-902).
    pub gateway: Option<String>,
    pub net: crate::serve_gateway_net::NetFlags,
    /// The flags of `--gateway approve:URL` (T-1087).
    pub approve: crate::serve_gateway_approve::ApproveFlags,
    pub pty: Option<String>,
    /// `--motd FILE`: the message of the day (T-119).
    pub motd: Option<String>,
    /// `--shell-integration`: the marks of a login shell (T-120).
    pub shell_integration: bool,
    /// `--publish-remote`: a client's -R as a pair of the relay (T-123, Q108).
    pub publish_remote: bool,
    /// `--remote-listen`: a client's -R as a listener on this host's
    /// loopback, which the user asks for (T-123, step 4).
    pub remote_listen: bool,
    /// `--print-unit`, `--system` and `--run-as USER`: a unit of systemd
    /// that runs serve NAME, printed (T-709).
    pub print_unit: bool,
    pub system: bool,
    pub run_as: Option<String>,
    /// `--privsep MODE`: a helper of the sessions (T-1074).
    pub privsep: Option<String>,
    /// The flags of `podssh node` that NAME's node takes (T-1075).
    pub node: crate::serve_node::NodeFlags,
    /// `--install`, `--detach`, `--reap` and `serve reload NAME` (T-1076).
    pub service: crate::serve_service::ServiceFlags,
    /// Set by `podssh up --service` only (no flag of serve): a user unit of
    /// systemd with lingering off has it turned on (T-1207).
    pub up_linger: bool,
    pub refused: Vec<(String, &'static str, &'static str)>,
}

impl ServeArgs {
    pub fn from_matches(matches: &ArgMatches, refused: Vec<(String, &'static str, &'static str)>) -> Self {
        let many = |id: &str| matches.get_many::<String>(id).map(|v| v.cloned().collect()).unwrap_or_default();
        ServeArgs {
            stdio: matches.get_flag("stdio"),
            name: matches.get_one::<String>("name").cloned(),
            listen: many("listen"),
            max_connections: matches.get_one::<String>("max-connections").cloned(),
            pending_max: matches.get_one::<String>("pending-max").cloned(),
            login_timeout: matches.get_one::<String>("login-timeout").cloned(),
            host_key: matches.get_one::<String>("host-key").cloned(),
            authorized_key: many("authorized-key"),
            authorized_keys: many("authorized-keys"),
            accept_env: many("accept-env"),
            shell: matches.get_one::<String>("shell").cloned(),
            no_shell: matches.get_flag("no-shell"),
            no_forwarding: matches.get_flag("no-forwarding"),
            allow_vsock: matches.get_flag("allow-vsock"),
            revoke_ends_sessions: matches.get_flag("revoke-ends-sessions"),
            policy: matches.get_one::<String>("policy").cloned(),
            share: matches.get_flag("share"),
            keep_lease: matches.get_one::<String>("keep-lease").cloned(),
            audit_log: matches.get_one::<String>("audit-log").cloned(),
            audit_commands: matches.get_flag("audit-commands"),
            audit_verify: matches.get_one::<String>("audit-verify").cloned(),
            totp: matches.get_one::<String>("totp").cloned(),
            totp_new: matches.get_one::<String>("totp-new").cloned(),
            trusted_user_ca_keys: matches.get_one::<String>("trusted-user-ca-keys").cloned(),
            cert_principals: matches.get_one::<String>("cert-principals").cloned(),
            revoked_keys: matches.get_one::<String>("revoked-keys").cloned(),
            host_certificate: matches.get_one::<String>("host-certificate").cloned(),
            gateway: matches.get_one::<String>("gateway").cloned(),
            net: crate::serve_gateway_net::NetFlags::of(matches),
            approve: crate::serve_gateway_approve::ApproveFlags::of(matches),
            pty: matches.get_one::<String>("pty").cloned(),
            motd: matches.get_one::<String>("motd").cloned(),
            shell_integration: matches.get_flag("shell-integration"),
            publish_remote: matches.get_flag("publish-remote"),
            remote_listen: matches.get_flag("remote-listen"),
            print_unit: matches.get_flag("print-unit"),
            system: matches.get_flag("system"),
            run_as: matches.get_one::<String>("run-as").cloned(),
            privsep: matches.get_one::<String>("privsep").cloned(),
            node: crate::serve_node::NodeFlags::of(matches),
            service: crate::serve_service::ServiceFlags::of(matches),
            up_linger: false,
            refused,
        }
    }
}

/// The host key's file, read with no link followed and closed to others,
/// and made whole by the cache, never over one that is there.
const FILES: StateFiles = StateFiles { read: read_secret, create: cache::create_private, dir: cache::private_dir };

fn read_secret(path: &Path) -> Result<Option<String>, String> {
    cache::read_own(path, Others::NoAccess)
}

pub fn run(args: &ServeArgs, err: &mut dyn Write) -> i32 {
    // The server's later parts, a shell and a pty, are Unix's.
    if cfg!(windows) {
        let _ = writeln!(err, "podssh serve: not on Windows: it serves a Unix host");
        return EXIT_NOT_IMPLEMENTED;
    }
    // The usage errors of --gateway too come before the bind (T-1261).
    let early = one_mode(args).and_then(|()| crate::serve_node::check(args));
    if let Err(refusal) = early.and_then(|()| crate::serve_gateway::usage(args)) {
        return refused(err, refusal);
    }
    // A NAME with no pair and no other road, before any line of the start (T-1233).
    if let Some(refusal) = args.name.as_deref().and_then(|name| crate::serve_node::pair_first(args, name)) {
        return refused(err, refusal);
    }
    // The addresses and the caps are checked before anything binds or reads.
    let caps = crate::serve_listen::Caps {
        max_connections: args.max_connections.as_deref(),
        pending_max: args.pending_max.as_deref(),
        login_timeout: args.login_timeout.as_deref(),
    };
    let listening = match crate::serve_listen::Plan::of(&args.listen, &caps) {
        Ok(plan) => plan,
        Err(refusal) => return refused(err, refusal),
    };
    let pty = match args.pty.as_deref().map(|v| (v, PtyMode::parse(v))) {
        None => PtyMode::Auto,
        Some((_, Some(mode))) => mode,
        Some((value, None)) => {
            let _ = writeln!(err, "podssh serve: --pty takes auto, notify, line, kernel or no, not {value:?}");
            return EXIT_USAGE;
        }
    };
    let keep_lease = match crate::serve_keep::lease(args.keep_lease.as_deref(), args.name.is_some()) {
        Ok(lease) => lease,
        Err(refusal) => return refused(err, refusal),
    };
    if args.no_shell && args.shell.is_some() {
        let _ = writeln!(err, "podssh serve: --shell and --no-shell: give one of them");
        return EXIT_USAGE;
    }
    if args.stdio && std::io::stdin().is_terminal() {
        let _ = writeln!(
            err,
            "podssh serve: --stdio speaks SSH on stdin, which is a terminal here: run it as a client's ProxyCommand"
        );
        return EXIT_USAGE;
    }
    // The sessions' helper, forked before the bind and the drop: it holds no
    // listener and keeps no NoNewPrivs (T-1074).
    let helper = match crate::serve_privsep::start(args, err) {
        Ok(helper) => helper,
        Err(refusal) => return refused(err, refusal),
    };
    // A listener binds first, as the relay role does: a port under 1024
    // needs the one capability that the drop takes (T-124). Its line waits
    // for `serve_listen::run`, once the keys guard it (T-1127).
    let bound = match listening.as_ref().map(crate::serve_listen::Bound::all).transpose() {
        Ok(bound) => bound,
        Err((code, line)) => {
            let _ = writeln!(err, "podssh serve: {line}");
            return code;
        }
    };
    let moment = if bound.is_some() { crate::harden::Moment::AfterBind } else { crate::harden::Moment::AtStart };
    // Nothing else of the start needs a privilege: each one held is dropped
    // before a file is read and before the runtime makes its threads.
    match crate::harden::give_up_at(&[], moment) {
        // The words are the tail of a line: here they stand alone.
        Ok(Some(line)) => {
            let line = line.trim_start_matches([',', ' ']);
            let _ = writeln!(err, "podssh serve: {line}");
        }
        Ok(None) => {}
        Err(refusal) => return refused(err, refusal),
    }
    let sources = match crate::serve_gateway::sources(args, default_file()) {
        Ok(sources) => crate::serve_node::with_net_login(args, sources),
        Err(refusal) => return refused(err, refusal),
    };
    let keys = match sources.read(err) {
        Ok(authorized) => crate::serve_keys_watch::watched(Keys::new(authorized), &sources),
        Err(refusal) => return refused(err, refusal),
    };
    let policy = match args.policy.as_deref().map(client_policy).transpose() {
        Ok(policy) => policy.map(Arc::new),
        Err(refusal) => return refused(err, refusal),
    };
    let audit = match crate::serve_audit::open(args) {
        Ok(audit) => audit,
        Err(refusal) => return refused(err, refusal),
    };
    let totp = match crate::serve_totp::open(args) {
        Ok(totp) => totp,
        Err(refusal) => return refused(err, refusal),
    };
    let mut settings = Settings {
        accept_env: args.accept_env.clone(),
        shell: args.shell.as_ref().map(PathBuf::from),
        // A gateway runs nothing here, whatever else is asked (T-836).
        no_shell: args.no_shell || args.gateway.is_some(),
        base_env: None,
        no_forwarding: args.no_forwarding,
        allow_vsock: args.allow_vsock,
        max_forwards: None,
        ptmx: None,
        devpts: None,
        pty,
        sftp_limit: None,
        // A listener's connection gets its own peer at its accept.
        peer: if args.stdio { peer_of_stdin() } else { None },
        // A refusal by a key's rules is said where serve's other lines go.
        say: Some(Say(Arc::new(|line: &str| {
            let _ = writeln!(std::io::stderr(), "podssh serve: {line}");
        }))),
        revoke_ends_sessions: args.revoke_ends_sessions,
        policy,
        share: args.share,
        motd: Some(args.motd.as_ref().map_or_else(Motd::default_file, Motd::named)),
        shell_integration: args.shell_integration,
        scope: None,
        // A client's -R: a pair of the relay for each, with no bind (T-123),
        // only where serve's user asks: each pair is a connection out (Q108);
        // or a listener on the loopback, which the user asks for, with the
        // pair behind it where both are on.
        remote: match (args.remote_listen, args.publish_remote.then(crate::serve_forward::publisher)) {
            (true, relay) => Some(crate::serve_listen_forward::publisher(relay)),
            (false, relay) => relay,
        },
        keep_lease,
        audit: audit.clone(),
        totp,
        gateway: sources.table(),
        approval: sources.approval(),
        host_certificate: None,
        helper,
        unlisted_hint: crate::serve_node::unlisted_hint(args, sources.files()),
    };
    // --allow-vsock where no vsock opens: refused before any client (T-1085).
    if let Err(refusal) = crate::serve_guest::at_start(args) {
        return refused(err, refusal);
    }
    // A listener for -R that PODSSH_LISTEN refuses: 78 before any client.
    if args.remote_listen
        && let Err(refusal) = crate::pipe::listen::allowed()
    {
        return refused(err, Refusal { message: format!("--remote-listen: {}", refusal.message), ..refusal });
    }
    // Before the host key, so a start that cannot serve makes none.
    if let Err(refusal) = crate::serve_shell::at_start(&settings, err) {
        return refused(err, refusal);
    }
    // A named message of the day that cannot be read is a mistake of the
    // setup (78), said before a client comes; /etc/motd may be missing.
    if let Some(file) = args.motd.as_deref()
        && let Err(why) = motd::check(Path::new(file))
    {
        return refused(err, Refusal::config(format!("--motd {why}")));
    }
    // Each pty child in a transient scope of its own, where a probe finds
    // systemd (T-122); else each stays in serve's cgroup, said once.
    if cfg!(target_os = "linux") && !settings.no_shell {
        match podssh_ssh::server::scope::probe() {
            Ok(tool) => settings.scope = Some(tool),
            Err(why) => {
                let _ = writeln!(err, "podssh serve: each session stays in serve's own cgroup: {why}");
            }
        }
    }
    // NAME with no pair, which no other road serves, and the node's flags
    // that need a read: said before a host key is made (T-1043, T-1075).
    if let Some(Err(refusal)) = args.name.as_deref().map(|name| crate::serve_node::before_key(args, name)) {
        return refused(err, refusal);
    }
    let found = match args.host_key.as_deref() {
        Some(file) => host_key::at(Path::new(file), &FILES),
        None => host_key::in_first(&cache::read_dirs(), &cache::candidate_dirs(), &FILES),
    };
    let HostKey { key, path, made } = match found {
        Ok(found) => found,
        Err(why) => return refused(err, Refusal::config(format!("the host key: {why}"))),
    };
    crate::serve_host::say_key(err, &key, &path, made);
    // The host key's certificate, checked against it (T-1078).
    settings.host_certificate = match crate::serve_host::certificate(args, &key, err) {
        Ok(cert) => cert,
        Err(refusal) => return refused(err, refusal),
    };
    // The run's first line, once it can serve; its last at each end below.
    if let Some(audit) = &audit {
        let mode = match (args.stdio, bound.is_some()) {
            (true, _) => "stdio",
            (false, true) => "listen",
            (false, false) => "node",
        };
        audit.started(mode);
    }
    let stopped = |outcome: &str| {
        if let Some(audit) = &audit {
            audit.stopped(outcome);
        }
    };
    // NAME: a node of the pair, whose sessions this process answers.
    if let Some(name) = &args.name {
        let control = podssh_ssh::server::Control::new();
        if !keep_lease.is_zero() {
            crate::serve_keep::at_start(&control, &path, name, err);
        }
        let served = crate::node_serve::Served { key, keys, settings: Arc::new(settings), control, sources };
        if !crate::node_serve::set(served) {
            let _ = writeln!(err, "podssh serve: one node of serve in a process");
            stopped("failed");
            return podssh_ssh::EXIT_FAILURE;
        }
        let node = crate::serve_node::node_of(args, name);
        let code = crate::node::run_node(&node, err);
        stopped(if code == 0 { "ok" } else { "failed" });
        return code;
    }
    if let Some(bound) = bound {
        // serve_listen's runtime ends inside it: each connection's last
        // lines are queued before the run's.
        let code = crate::serve_listen::run(bound, key, keys, settings, &sources, err);
        stopped(if code == 0 { "ok" } else { "failed" });
        return code;
    }
    let runtime = match tokio::runtime::Builder::new_current_thread().enable_all().build() {
        Ok(runtime) => runtime,
        Err(e) => {
            let _ = writeln!(err, "podssh serve: no runtime: {}", podssh_ws::text::said(&e));
            stopped("failed");
            return EXIT_NOT_IMPLEMENTED;
        }
    };
    // Its end tells OpenSSH's SIGHUP at a logout from an operator's (T-869).
    let (stdin, input) = crate::serve_end::watch(tokio::io::stdin(), true);
    let stream = tokio::io::join(stdin, crate::flushing::stdout());
    let serving = serve_keys::serve_until_stopped(stream, input, key, keys, Arc::new(settings), &sources, err);
    let served = runtime.block_on(serving);
    // Each -R's pair is stopped at the relay while the runtime runs (T-123).
    runtime.block_on(crate::serve_forward::end_all());
    // The runtime goes first: each connection's last lines are queued
    // before the run's.
    drop(runtime);
    match served {
        Ok(()) => {
            stopped("ok");
            0
        }
        Err(why) => {
            let _ = writeln!(err, "podssh serve: {why}");
            stopped("failed");
            podssh_ssh::EXIT_FAILURE
        }
    }
}

/// One of `--stdio`, NAME and `--listen` (T-124), else a usage error.
pub(crate) fn one_mode(args: &ServeArgs) -> Result<(), Refusal> {
    let listen = !args.listen.is_empty();
    match (args.stdio, &args.name, listen) {
        (false, None, false) => Err(Refusal::usage(
            "give --stdio, one SSH connection on stdin and stdout as the ProxyCommand of a client; NAME, the label of \
             a pair whose node this serves; or --listen ADDR",
        )),
        (true, Some(name), _) => Err(Refusal::usage(format!("--stdio and NAME {name:?}: give one of them"))),
        (true, None, true) => Err(Refusal::usage("--stdio and --listen: give one of them")),
        (false, Some(name), true) => Err(Refusal::usage(format!("NAME {name:?} and --listen: give one of them"))),
        _ if listen => Ok(()),
        _ => match [
            ("--max-connections", &args.max_connections),
            ("--pending-max", &args.pending_max),
            ("--login-timeout", &args.login_timeout),
        ]
        .into_iter()
        .find(|(_, value)| value.is_some())
        {
            Some((flag, _)) => Err(Refusal::usage(format!("{flag} bounds a listener: give --listen ADDR with it"))),
            None => Ok(()),
        },
    }
}

/// The client policy of `--policy FILE` (T-838). A policy of a server
/// would find a mismatch on each client, so it is refused at the start (78).
fn client_policy(path: &str) -> Result<podssh_ssh::policy::Policy, Refusal> {
    let policy = crate::policy::load(path)?;
    if !policy.client_policy {
        return Err(Refusal::config(format!(
            "--policy {path}: the policy {:?} judges a server; serve judges clients: give a file with client policy \
             = true",
            policy.name
        )));
    }
    Ok(policy)
}

fn refused(err: &mut dyn Write, refusal: Refusal) -> i32 {
    let _ = writeln!(err, "podssh serve: {}", refusal.message);
    refusal.code
}

/// The keys that may log in: each `--authorized-key`, each line of each
/// `--authorized-keys` file, else of `~/.ssh/authorized_keys`, each with
/// its rules (T-114). None at all refuses the start (78).
#[cfg(test)]
fn authorized(args: &ServeArgs, err: &mut dyn Write) -> Result<podssh_ssh::server::Authorized, Refusal> {
    serve_keys::Sources::of(&args.authorized_key, &args.authorized_keys, default_file())?.read(err)
}

pub(crate) use crate::serve_where::temporary;
use crate::serve_where::{default_file, peer_of_stdin};

#[cfg(test)]
#[path = "serve_tests.rs"]
mod tests;
