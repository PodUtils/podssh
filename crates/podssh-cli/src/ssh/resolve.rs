//! From the command line to a connection: destination, user, files, request,
//! transport. Everything is decided here, before anything connects, so a bad
//! command line fails at once with a usage error.

use std::path::PathBuf;
use std::time::Duration;

use podssh_relay::relay;
use podssh_ssh::{Hop, LogLevel, Options, Request, RequestTty};
use podssh_ws::Trust;

use super::args::SshArgs;
use super::hop::{host_rule, request};
use super::options::{parse_port, Settings};
use super::tokens::{jump_token, lower_host, Tokens, USER_REFUSES};
use crate::relay_settings::Refusal;
// Its old home, for the callers that name it here.
pub use super::hop::parse_hop;

// How the first hop is reached: in its own file, as each road adds to it.
pub use super::transport_kind::Transport;

/// A command line, resolved.
#[derive(Debug, Clone)]
pub struct Resolved {
    pub(crate) warm: Option<crate::mux::login::Login>,
    pub(crate) bulk_login: Option<Box<crate::mux::login::Login>>,
    pub options: Options,
    pub transport: Transport,
    pub log_file: Option<PathBuf>,
    /// Rounds over the relay hosts, or dials with `--direct`
    /// (`ConnectionAttempts`, 1 by default as in OpenSSH).
    pub connection_attempts: u32,
    /// Notes for the log once it exists (ignored options and the like),
    /// shown with -v.
    pub notes: Vec<String>,
    /// Warnings the user should see without -v.
    pub warnings: Vec<String>,
    /// `--persist`: what a new connection after a loss keeps (T-178, T-042).
    pub persist: Option<super::persist::Kept>,
    /// `--persist-forever`: no limit of attempts after a loss (T-391).
    pub persist_forever: bool,
    /// `-N` with a forward kept through a loss with no flag (T-1167): no limit after a loss, and a
    /// first connection that fails is final, as without `--persist`.
    pub persist_default: bool,
    /// `--allow-open` (T-1169).
    pub allow_open: bool,
    /// What `-G` prints as it was given.
    pub shown: super::dump::Shown,
    /// `-L` and `-D` (T-038), bound before anything connects, and whether
    /// one with no address listens on each address (`-g`, `GatewayPorts`).
    pub local: Vec<super::local_spec::LocalSpec>,
    pub gateway_ports: bool,
    /// `StreamLocalBindUnlink`: a socket path of -L or -D that a stale socket
    /// holds is replaced; else it is refused, as in OpenSSH.
    pub stream_local_unlink: bool,
    /// `-M`, `-S`, `-O` and the control keywords (T-039).
    pub control: super::control::Plan,
    /// `--record FILE` (T-033), made as the run starts.
    pub record: Option<PathBuf>,
    /// `-X` and `-Y` (T-037), probed as the run starts.
    pub x11: Option<super::x11::Plan>,
    /// `--upgrade` (T-167): what the move to a temporary node needs.
    pub upgrade: Option<super::upgrade::Upgrade>,
    /// No `ServerAliveInterval` was given: a far end that the road finds
    /// to run the resumable layer turns SSH's keepalives off (T-300).
    pub alive_default: bool,
    /// `-f`, `--detach` or `ForkAfterAuthentication` (T-380).
    pub detach: bool,
    /// The clause that says the destination, a bare word, is no member of
    /// the net held, for a failure that the name did not resolve (T-1180).
    pub not_a_member: Option<String>,
}
// The environment, in its own file for the length of this one (T-379).
pub use super::resolve_env::{account_name, effective_uid, local_user, Env, LocalUser, UserFrom, USER_VARIABLES};
pub(super) use super::resolve_env::{ca_file, tls_trust};

/// Resolve `args`; `Err` is the message of a refusal.
pub fn resolve(args: &SshArgs, env: &Env) -> Result<Resolved, String> {
    resolve_or_refuse(args, env).map_err(|refusal| refusal.message)
}

/// Resolve `args`; `Err` is a refusal with its exit code: 64 for the command
/// line, 78 for a bad `PODSSH_RELAY`.
pub fn resolve_or_refuse(args: &SshArgs, env: &Env) -> Result<Resolved, Refusal> {
    let mut settings = Settings::default();
    for raw in args.options.iter().chain(&args.long_options) {
        settings.apply(raw)?;
    }
    let destination = args.destination.as_deref().ok_or("missing destination: podssh ssh [user@]host [command]")?;
    // Braces and a group of one host give that host; of more, the hint is
    // `podssh each` (T-184).
    let destination = &crate::hosts::one(destination, &env.settings.groups)?;
    let node = super::node::destination(destination)?;
    let iroh = super::iroh::destination(destination)?;
    let tunnel = super::cloudflare::destination(destination)?;
    let cloud = super::cloud::destination(destination)?;
    let derp = super::derp::destination(destination)?;
    let target = match (&node, &iroh, &tunnel) {
        (Some((user, label, _)), ..) => Hop { user: user.clone(), host: label.clone(), port: 22, tls: false },
        (None, Some(dest), _) => Hop { user: dest.user.clone(), host: dest.shown.clone(), port: 22, tls: false },
        (None, None, Some((user, host))) => Hop { user: user.clone(), host: host.clone(), port: 22, tls: false },
        (None, None, None) => match (&cloud, &derp) {
            (Some((user, road)), _) => Hop { user: user.clone(), host: road.host(), port: road.port(), tls: false },
            (None, Some(dest)) => Hop { user: dest.user.clone(), host: dest.shown.clone(), port: 22, tls: false },
            (None, None) => parse_hop(destination)?,
        },
    };
    if args.iroh_ticket.is_some() && node.is_none() {
        return Err("--iroh-ticket is for a node://NAME destination, whose pair it races with".into());
    }
    if args.derp_ticket.is_some() && node.is_none() {
        return Err("--derp-ticket is for a node://NAME destination, whose pair it races with".into());
    }
    if args.opentunnel_name.is_some() && node.is_none() {
        return Err("--opentunnel-name is for a node://NAME destination, whose pair it races with".into());
    }
    if args.pinggy_name.is_some() && node.is_none() {
        return Err("--pinggy-name is for a node://NAME destination, whose pair it races with".into());
    }
    if args.tunnel_url.is_some() && node.is_none() {
        return Err("--tunnel-url is for a node://NAME destination, whose pair it races with".into());
    }
    if args.derp_server.is_some() && node.is_none() && derp.is_none() {
        return Err("--derp-server is for a derp:TICKET or node://NAME destination".into());
    }
    let iroh_road = iroh.is_some() || args.iroh_ticket.is_some();
    if args.iroh_relay.is_some() && !iroh_road {
        return Err("--iroh-relay is for an iroh:TICKET destination, or --iroh-ticket".into());
    }
    // Read before anything connects: a bad file is 78 (T-838).
    let algorithm_policy = args.policy.as_deref().map(crate::policy::load).transpose()?;
    // The file's blocks for the host as typed (T-043): under the command
    // line, but for `User` and `Port`, which `user@host` and `host:PORT`
    // also beat.
    let source = super::config::file(args.config.as_deref(), env.ssh_config.as_deref(), env.home.as_deref());
    let so_far = |file: &Settings| super::tokens::include_tokens(args, &settings, &target, env, file);
    let ctx = super::config::Context {
        host: &target.host,
        home: env.home.as_deref(),
        system: env.system_config.as_deref(),
        tokens: &so_far,
        given: super::config::Given {
            host_name: settings.host_name.as_deref(),
            user: args.login.as_deref().or(settings.user.as_deref()).or(target.user.as_deref()),
            local_user: env.user.as_deref(),
            tag: args.tag.as_deref().or(settings.tag.as_deref()),
            command: args.command.join(" "),
            past_mux: args.past_mux,
            session: match (args.no_command || args.stdio_forward.is_some(), args.subsystem) {
                (true, _) => Some("none"),
                (false, true) => Some("subsystem"),
                (false, false) => settings.session_type.as_deref(),
            },
        },
    };
    let filed = super::config::read(&source, &ctx, settings.for_files()).map_err(Refusal::config)?;
    // A bare word that the net does not know and no `Host` line names (T-1180).
    let unknown_net = crate::net::lookup::unknown(&target.host).filter(|_| {
        let listed = super::config::host_names(&source, &ctx).unwrap_or_default();
        !listed.iter().any(|h| h.eq_ignore_ascii_case(&target.host))
    });
    let (file_user, file_port) = (filed.user.clone(), filed.port);
    // Each hop of -J reads its own blocks, under these (T-290).
    let cli = settings.clone();
    let settings = settings.then_file(filed);
    let host = match settings.host_name.as_deref() {
        Some(name) => {
            let name = super::tokens::host_name(name, &target.host)?;
            host_rule(&name, &name).map_err(|why| format!("HostName {why}"))?;
            name
        }
        None => target.host.clone(),
    };
    let port = match &args.port {
        Some(p) => parse_port(p).ok_or_else(|| format!("-p {p}: not a port"))?,
        None => settings.port.or(Some(target.port).filter(|p| *p != 22)).or(file_port).unwrap_or(22),
    };
    let proxy_jump = args.jump.as_deref().or(settings.proxy_jump.as_deref());
    let (jump, jump_options, jump_tunnel) = match proxy_jump {
        None | Some("none") => (Vec::new(), Vec::new(), None),
        Some(list) => super::jump::hops(list, args, &cli, env)?,
    };
    // The channel's flags, and --no-resume of the layer (T-612), are for a
    // destination of two podssh ends (T-087); --upgrade takes this client's
    // key for its temporary node (T-167).
    let channel = [
        ("--client-key", args.client_key.is_some() && !args.upgrade),
        ("--iroh-key", args.iroh_key.is_some() && !args.upgrade),
        ("--node-key", args.node_key.is_some()),
        ("--no-e2e", args.no_e2e),
        ("--no-resume", args.no_resume),
        ("--grant", args.grant.is_some()),
        ("--bearer", args.bearer.is_some()),
    ];
    // A cf://HOST name may be a podssh node's quick tunnel (T-300), as the
    // destination or as the first hop of -J, whose node takes the same keys
    // (T-347); an exit's road ends at its node too (T-431).
    let cf_hop = matches!(jump_tunnel, Some(super::jump::Tunnel::Cloudflare(_) | super::jump::Tunnel::Node(..)));
    let ends = [node.is_some(), iroh.is_some(), tunnel.is_some(), cf_hop, derp.is_some(), args.exit.is_some()];
    if let Some((flag, _)) = channel.iter().find(|(_, given)| *given).filter(|_| !ends.contains(&true)) {
        return Err(format!(
            "{flag} is for a node://NAME, iroh:TICKET, derp:TICKET or cf://HOST destination, a cf://HOST first \
             hop of -J, or --exit NAME"
        )
        .into());
    }

    // The `%` tokens, with OpenSSH's values for this connection; `%r` once
    // the user is known.
    let mut tokens = Tokens {
        home: env.home.clone(),
        host: lower_host(&host),
        original: target.host.clone(),
        port,
        remote_user: String::new(),
        local_user: env.user.clone(),
        local_host: env.local_host.clone(),
        uid: env.uid,
        alias: settings.host_key_alias.as_deref().map(str::to_ascii_lowercase).unwrap_or_else(|| target.host.clone()),
        jump: jump_token(proxy_jump),
    };
    // OpenSSH expands a `User` of `-o` or of a file, and takes `-l` and
    // `user@host` as they are.
    let user = match (&args.login, &settings.user, &target.user, &file_user) {
        (Some(login), ..) => login.clone(),
        (None, Some(user), ..) => tokens.text("-o User=", user, USER_REFUSES)?,
        (None, None, Some(user), _) => user.clone(),
        (None, None, None, Some(user)) => tokens.text("User ", user, USER_REFUSES)?,
        (None, None, None, None) => env.login_user(None)?,
    };
    tokens.remote_user = user.clone();
    // `none` is no command, as OpenSSH clears it, and holds as a first
    // value: `-o RemoteCommand=none` goes past a file's command.
    let remote_command = settings.remote_command.as_deref().filter(|c| !c.eq_ignore_ascii_case("none"));
    let remote_command = remote_command.map(|c| tokens.text("RemoteCommand ", c, &[])).transpose()?;
    let expand = |setting: &str, p: &str| tokens.expand(setting, p);
    // A refusal of a value of a file names its line, with 78.
    let placed = |why: String| super::given::placed(&settings.origins, why);
    let login =
        super::login::login(&args.identity_files, &settings, &tokens, env, args.print_config).map_err(placed)?;

    let request = request(args, &settings, remote_command.as_deref())?;
    let request_tty = if matches!(request, Request::StdioForward(_) | Request::Nothing) || args.no_tty {
        RequestTty::No
    } else {
        match args.tty {
            0 => settings.request_tty.unwrap_or(RequestTty::Auto),
            1 => RequestTty::Yes,
            _ => RequestTty::Force,
        }
    };
    let escape_char = match &args.escape_char {
        Some(e) => podssh_ssh::escape::parse_escape_char(e)
            .ok_or_else(|| format!("-e {e}: expected none, a character or ^X"))?,
        None => settings.escape_char.unwrap_or(Some(b'~')),
    };
    let agents = super::agents::choose(args.forward_agent, &settings, &expand).map_err(placed)?;
    let control = super::control::plan(args, &settings, &expand).map_err(placed)?;
    let mut log_level = settings.log_level.unwrap_or(LogLevel::Info);
    if args.quiet > 0 {
        log_level = LogLevel::Quiet;
    } else if args.verbose > 0 {
        log_level = log_level.max(LogLevel::from_flags(args.verbose, 0));
    }

    let family = match (args.ipv4, args.ipv6, settings.address_family) {
        (true, true, _) => return Err("-4 and -6 cannot be used together".into()),
        (true, _, _) => Some(4),
        (_, true, _) => Some(6),
        (_, _, Some(4)) => Some(4),
        (_, _, Some(6)) => Some(6),
        _ => None,
    };
    let first = jump.first().map(|h| h.host.clone()).unwrap_or_else(|| host.clone());
    let ask = |label, route| super::node::Ask {
        label,
        route,
        args,
        host_name: settings.host_name.is_some(),
        port: args.port.is_some() || settings.port.is_some(),
        jumps: jump.len(),
        family,
        forward: matches!(request, Request::StdioForward(_)),
        connect_timeout: settings.connect_timeout,
    };
    let transport = if args.jump_proxy.is_some() || args.jump_host_key.is_some() {
        let other = ends.contains(&true) || cloud.is_some() || jump_tunnel.is_some() || family.is_some();
        super::dialed::check(super::dialed::Road::Tunnel, &jump, &host)?;
        super::exec_proxy::carrier(args, &settings, &jump, other, &control)?
    } else if let Some(super::options::ProxyCommand::Exec(cmd)) = &settings.proxy_command {
        let other = ends.contains(&true) || cloud.is_some() || !jump.is_empty() || family.is_some();
        super::exec_proxy::road(cmd, args, &settings, &tokens, other, &control)?
    } else if let (Some(super::options::ProxyCommand::File(given)), None) = (&settings.proxy_command, &args.jump) {
        let other = ends.contains(&true) || cloud.is_some();
        super::file_proxy::road(given, args, &settings, &tokens, env, other)?
    } else if let Some((_, label, route)) = &node {
        super::node::resolved(&ask(label, route.as_deref()), env, destination.starts_with(super::node::SCHEME))?
    } else if let Some(dest) = &iroh {
        let trust = ca_file(args, env).map_or(Trust::Default, |file| Trust::File(file.into()));
        super::iroh::transport(dest, &ask(&dest.shown, None), trust)?
    } else if let Some(dest) = &derp {
        let trust = ca_file(args, env).map_or(Trust::Default, |file| Trust::File(file.into()));
        super::derp::transport(dest, &ask(&dest.shown, None), trust)?
    } else if let Some((_, host)) = &tunnel {
        super::cloudflare::transport(&ask(host, None), env)?
    } else if let Some((_, road)) = &cloud {
        super::cloud::transport(road, &ask(&road.shown(), None), env, port)?
    } else if let Some(first) = &jump_tunnel {
        // The first hop is a tunnel (T-347, T-351): the road reaches it, and
        // the destination's port and HostName are the next hop's.
        let (label, port) = (first.label(), jump[0].port);
        let at = super::node::Ask { jumps: 0, port: false, host_name: false, ..ask(&label, None) };
        super::dialed::check(super::dialed::Road::Tunnel, &jump, &host)?;
        first.transport(&at, env, port)?
    } else if args.direct {
        // -4 and -6, and each host that this host or a hop dials (T-503).
        super::dialed::direct(family, &jump, &host)?;
        Transport::Direct
    } else {
        super::exit_road::refuse_relay(args, env)?; // before a relay list is parsed
        crate::lease_file::install(args.lease_file.as_deref(), None)?;
        let relays = crate::relay_settings::relays_from(args.relay_host.as_deref(), env.relay.clone(), &env.settings)?;
        let failover = crate::relay_settings::failover_from(
            args.relay_failover.as_deref(),
            env.relay_failover.clone(),
            &env.settings,
        )?;
        super::dialed::check(super::dialed::Road::Relay, &jump, &host)?;
        // The relay dials a literal as it is; a family of the other kind
        // cannot apply to it.
        match family {
            Some(4) if relay::is_ipv6_literal(&first) => {
                return Err(format!("-4 asks the relay for IPv4, but {first} is an IPv6 address").into())
            }
            Some(6) if first.parse::<std::net::Ipv4Addr>().is_ok() => {
                return Err(format!("-6 asks the relay for IPv6, but {first} is an IPv4 address").into())
            }
            _ => {}
        }
        let trust = tls_trust(args, env);
        // The direct road after the relay hosts (T-363): not with a relay
        // that the user named; with -4 or -6 it dials that family alone
        // (T-253). Forwarders (T-369), Shadowsocks servers (T-373), a
        // proxy over TLS (T-439), VLESS (T-440) or wstunnel (T-441) take its place.
        let direct = crate::relay_settings::direct_from(env.direct.clone(), &env.settings)?;
        let then_direct = direct && !relays.explicit;
        let relay = Transport::Relay { relays, trust, family, failover, then_direct };
        super::servers::or_relay(args, env, relay)?
    };

    // A node runs the resumable layer, whose heartbeat finds a dead link and
    // keeps the relay's idle cut away; SSH's own keepalives would end a
    // session that the layer carries onto a new link (T-154).
    let resumable = super::layer_alive::known_before_connect(&transport);
    let keepalive_interval = match settings.alive_interval {
        Some(0) => None,
        Some(s) => Some(Duration::from_secs(s)),
        None if resumable => None,
        None => Some(Duration::from_secs(60)),
    };
    // T-502's notes of what podssh does not use, then T-500's of where the
    // login name came from.
    let notes: Vec<String> = super::noted::of(&settings).into_iter().chain(env.user_note()).collect();
    let mut warnings: Vec<String> = agents.warning.clone().into_iter().chain(super::noted::said(&settings)).collect();
    // A key file of -i that is not there, said before the connection as
    // OpenSSH warns of it; the run goes on, as the agent or another key may
    // log in (T-1108).
    warnings.extend(args.identity_files.iter().filter_map(|given| {
        let path = tokens.expand("-i ", given).ok()?;
        let gone = matches!(std::fs::metadata(&path), Err(e) if e.kind() == std::io::ErrorKind::NotFound);
        gone.then(|| format!("-i {given}: there is no file at {}; the login goes on without it", path.display()))
    }));
    let idle = relay::idle_secs(&podssh_relay::pool::in_use());
    if resumable {
        if keepalive_interval.is_some() {
            warnings.push(super::layer_alive::WARNING.to_string());
        }
    } else if matches!(transport, Transport::Relay { .. }) && keepalive_interval.is_none_or(|d| d.as_secs() >= idle) {
        warnings.push(format!(
            "ServerAliveInterval is off or at least {idle} s: the relay closes a connection after {idle} s without traffic"
        ));
    }

    // OpenSSH opens -E FILE with the name as typed.
    let log_file = args.log_file.as_deref().map(PathBuf::from);
    // A node is named `node://NAME` in the messages and the known hosts; a
    // node of the iroh road, `iroh:` and its key; of the DERP road, `derp:`
    // and its key.
    let shown = match (&node, &iroh, &derp) {
        (Some((_, label, route)), ..) => super::node::shown(label, route.as_deref()),
        (None, Some(dest), _) => dest.shown.clone(),
        (None, None, Some(dest)) => dest.shown.clone(),
        (None, None, None) => cloud.as_ref().map_or_else(|| host.clone(), |(_, road)| road.shown()),
    };
    let mut options = Options::new(Hop { user: None, host: shown, port, tls: target.tls }, user.clone());
    options.tls_trust = tls_trust(args, env);
    // A changed key's warning names a relay only where one is (T-1132).
    options.direct_road = matches!(transport, Transport::Direct);
    // OpenSSH looks a host key up, and records it, under the alias in lowercase.
    options.host_key_alias = settings.host_key_alias.as_deref().map(str::to_ascii_lowercase);
    options.jump = jump;
    options.jump_options = jump_options;
    for hop in &mut options.jump_options {
        hop.log_level = log_level;
    }
    login.apply(&mut options, &settings);
    options.agent = agents.identity.clone();
    options.forward_agent = agents.forward.clone();
    options.host_key_fingerprints = super::exec_proxy::fingerprints(args)?;
    options.algorithm_policy = algorithm_policy.map(|p| podssh_ssh::policy::Judge::new(p, false));
    options.keepalive_interval = keepalive_interval;
    options.request = request;
    options.request_tty = request_tty;
    options.escape_char = escape_char;
    options.set_env = settings.set_env.clone();
    options.send_env = settings.send_env.clone();
    options.compression = args.compression || settings.compression.unwrap_or(false);
    options.log_level = log_level;
    options.stdin_null = args.stdin_null || settings.stdin_null.unwrap_or(false);
    // Ctrl-C with no remote pty sends `signal INT` first (T-293).
    options.interrupt_signal = !args.no_signal;
    // Local echo, asked of the far end at the session's start (T-160).
    options.predict = args.predict;
    // The far end's screen as frames, asked the same way (T-303).
    options.frames = args.frames || args.frames_scroll;
    options.frames_scroll = args.frames_scroll;
    let stream = matches!(options.request, Request::StdioForward(_));
    let permit = settings.permit_local_command;
    options.local_command = super::local_command::plan(settings.local_command.as_deref(), permit, &tokens, stream)?;
    let forwards = super::local_spec::forwards(args, &settings, stream)?;
    options.remote_forwards = forwards.remote;
    options.exit_on_forward_failure = settings.exit_on_forward_failure.unwrap_or(false);
    let shown = super::dump::Shown {
        host: target.host.clone(),
        hostname: lower_host(&host),
        family,
        pubkey: settings.pubkey.unwrap_or(true),
        password: settings.password.unwrap_or(true),
        kbd_interactive: settings.kbd_interactive.unwrap_or(true),
        preferred: settings.preferred_auth.as_ref().map(|m| m.iter().map(|m| m.name()).collect::<Vec<_>>().join(",")),
        remote_command,
        proxy_jump: proxy_jump.filter(|j| *j != "none").map(str::to_string),
        exec_proxy: settings.proxy_command.as_ref().and_then(|given| given.program(args.jump.is_some())),
        home: env.home.clone(),
        identity_agent: agents.shown_identity,
        forward_agent: agents.shown_forward,
        clear_all_forwardings: forwards.cleared,
        tag: args.tag.clone().or_else(|| settings.tag.clone()),
        local_command: settings.local_command.clone(),
        permit_local_command: permit.unwrap_or(false),
        x11: super::x11::shown(args, &settings),
        noted: settings.noted.iter().map(|g| (g.name.to_ascii_lowercase(), g.value.clone())).collect(),
    };
    let mut resolved = Resolved {
        warm: None,
        bulk_login: None,
        options,
        transport,
        log_file,
        connection_attempts: settings.connection_attempts.unwrap_or(1),
        notes,
        warnings,
        persist: None,
        persist_forever: false,
        persist_default: false,
        allow_open: args.allow_open,
        shown,
        local: forwards.local,
        gateway_ports: args.gateway_ports || settings.gateway_ports.unwrap_or(false),
        stream_local_unlink: settings.stream_local_bind_unlink.unwrap_or(false),
        control,
        record: None,
        x11: None,
        upgrade: None,
        alive_default: settings.alive_interval.is_none(),
        detach: args.detach || settings.fork_after_authentication.unwrap_or(false),
        // A HostName of the command line or a file makes the word an alias.
        not_a_member: unknown_net
            .filter(|_| settings.host_name.is_none() && node.is_none())
            .map(|net| crate::net::lookup::unknown_line(&target.host, &net)),
    };
    super::login::explicit(args, &mut resolved.options)?;
    super::dial_program::check(args, &resolved.transport)?;
    super::node::note_relay(env, &mut resolved);
    super::persist::check(args, &mut resolved)?;
    super::servers::check(args, &mut resolved)?;
    super::upgrade::check(args, env, &mut resolved)?;
    super::elevate::check(args, &mut resolved)?;
    super::recording::check(args, &mut resolved)?;
    super::attach::check(args, &mut resolved)?;
    super::expect::check(args, &mut resolved)?;
    // X11 goes on a session alone, as OpenSSH asks for it; a run with it
    // makes a connection of its own, as a master's session would not ask.
    if !matches!(resolved.options.request, Request::StdioForward(_) | Request::Nothing) {
        resolved.x11 = super::x11::plan(args, &settings);
    }
    if resolved.x11.is_some() && resolved.control.path.take().is_some() {
        resolved.notes.push("X11 forwarding makes a connection of its own: ControlPath has no effect".into());
    }
    Ok(resolved)
}
