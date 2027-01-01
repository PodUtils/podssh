//! `podssh serve NAME`'s node (T-1075): the flags of `podssh node` that
//! serve takes (`flags::FROM_NODE`, the rows of node's own table), read into
//! the node's arguments, so that the node of NAME runs as `podssh node NAME`
//! runs with them; and the token of a named tunnel of Cloudflare's,
//! `--tunnel-token-file`, read as `podssh funnel` reads it (T-1081). Each is
//! NAME's: with `--stdio` or `--listen`, a usage error (64). The token, the
//! steps that `podssh node` takes before its run (the hosts of Cloudflare
//! Access, the serials of grants refused, the person at the terminal) and
//! the check of a road (T-1043) come before the host key, so that a start
//! that cannot serve makes none.

use clap::ArgMatches;

use crate::node::NodeArgs;
use crate::relay_settings::Refusal;
use crate::serve::ServeArgs;

/// The node's flags of `serve`, as typed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NodeFlags {
    /// The rows of `FROM_NODE`, in the fields of `podssh node`; NAME, the
    /// net's flags and each field of another row stay unset here.
    pub node: NodeArgs,
    /// `--tunnel-token-file FILE`: a named tunnel, the quick tunnel's road.
    pub tunnel_token_file: Option<String>,
}

impl NodeFlags {
    /// The node's flags of `matches`; one field for each name of `FROM_NODE`,
    /// which a test holds.
    pub fn of(matches: &ArgMatches) -> NodeFlags {
        let get = |id: &str| matches.get_one::<String>(id).cloned();
        let on = |id: &str| matches.get_flag(id);
        let many = |id: &str| matches.get_many::<String>(id).map(|v| v.cloned().collect()).unwrap_or_default();
        let node = NodeArgs {
            access_hosts: many("access-host"),
            relay_addr: get("relay-addr"),
            ca_file: get("ca-file"),
            pair_file: get("pair-file"),
            plain: on("plain"),
            resume_deadline: get("resume-deadline"),
            spares: get("spares"),
            key: get("key"),
            ephemeral_key: on("ephemeral-key"),
            allow: get("allow"),
            no_e2e: on("no-e2e"),
            derp: on("derp"),
            derp_server: get("derp-server"),
            iroh: on("iroh"),
            iroh_relay: get("iroh-relay"),
            quick_tunnel: on("quick-tunnel"),
            warp: on("warp"),
            revoked: get("revoked"),
            ask: on("ask"),
            ..NodeArgs::default()
        };
        NodeFlags { node, tunnel_token_file: get("tunnel-token-file") }
    }

    /// The first of these flags given, as typed; none when none was.
    pub fn given(&self) -> Option<&'static str> {
        let n = &self.node;
        let each = [
            (self.tunnel_token_file.is_some(), "--tunnel-token-file"),
            (!n.access_hosts.is_empty(), "--access-host"),
            (n.relay_addr.is_some(), "--relay-addr"),
            (n.ca_file.is_some(), "--ca-file"),
            (n.pair_file.is_some(), "--pair-file"),
            (n.plain, "--plain"),
            (n.resume_deadline.is_some(), "--resume-deadline"),
            (n.spares.is_some(), "--spares"),
            (n.key.is_some(), "--key"),
            (n.ephemeral_key, "--ephemeral-key"),
            (n.allow.is_some(), "--allow"),
            (n.no_e2e, "--no-e2e"),
            (n.derp, "--derp"),
            (n.derp_server.is_some(), "--derp-server"),
            (n.iroh, "--iroh"),
            (n.iroh_relay.is_some(), "--iroh-relay"),
            (n.quick_tunnel, "--quick-tunnel"),
            (n.warp, "--warp"),
            (n.revoked.is_some(), "--revoked"),
            (n.ask, "--ask"),
        ];
        each.into_iter().find(|(set, _)| *set).map(|(_, flag)| flag)
    }
}

/// Each flag of the node is NAME's: one with `--stdio` or `--listen` is a
/// usage error (64) that names it. NAME that is no label, and two flags
/// that cannot go together, are 64 too: each is said here, before any line
/// of the start, as 64 means that serve did nothing.
pub(crate) fn check(args: &ServeArgs) -> Result<(), Refusal> {
    let Some(name) = args.name.as_deref() else {
        return match args.node.given() {
            Some(flag) => Err(Refusal::usage(format!(
                "{flag} is a flag of the node of serve NAME: give NAME, the label of a pair, in place of --stdio or \
                 --listen"
            ))),
            None => Ok(()),
        };
    };
    crate::pairs::check_label(name)?;
    let node = node_of(args, name);
    // A tunnel of Cloudflare's goes beside the pair's road and the DERP road
    // (`node_serve_roads`), never beside the iroh road, whose node is its own.
    if node.quick_tunnel && node.iroh {
        return Err(Refusal::usage(
            "--iroh and a tunnel of Cloudflare's (--quick-tunnel or --tunnel-token-file) are two roads that one node \
             of serve does not hold at once: give one; the pair's road and --derp go beside either",
        ));
    }
    if node.revoked.is_some() && node.no_e2e {
        return Err(Refusal::usage(
            "--revoked names grants, which the end-to-end channel carries, and --no-e2e turns it off",
        ));
    }
    Ok(())
}

/// The node of NAME as `podssh node NAME` runs it with these flags: the
/// net's flags are serve's own rows, which the node reads too (its reader
/// of a URL is one for the process, so a gateway of the net that started it
/// shares it); the token's tunnel is the quick tunnel's road, named.
pub(crate) fn node_of(args: &ServeArgs, name: &str) -> NodeArgs {
    let typed = &args.node.node;
    NodeArgs {
        name: Some(name.to_string()),
        net_url: args.net.url.clone(),
        net_owner: args.net.owner.clone(),
        net_ttl: args.net.ttl.clone(),
        net_stale: args.net.stale.clone(),
        quick_tunnel: typed.quick_tunnel || args.node.tunnel_token_file.is_some(),
        ..typed.clone()
    }
}

/// The refusal of serve NAME with no pair stored and no other road (78; 64
/// for a label the store cannot take), said before the first line of the
/// start: a read of the node's flags that makes and starts nothing (T-1233).
pub(crate) fn pair_first(args: &ServeArgs, name: &str) -> Option<Refusal> {
    crate::node_serve::no_road(&node_of(args, name))
}

/// What serve NAME's node needs before the host key is made: the token of
/// `--tunnel-token-file` (78 for a file that others can read, or a link),
/// the steps of `podssh node` before its run, and a road that can carry
/// serve's sessions (T-1043). `Ok` when the start may go on. The words of
/// the command line were checked at the start ([`check`]).
pub(crate) fn before_key(args: &ServeArgs, name: &str) -> Result<(), Refusal> {
    let node = node_of(args, name);
    // Read before anything connects; the token goes in no line.
    if let Some(path) = args.node.tunnel_token_file.as_deref() {
        crate::node_serve::name_tunnel(crate::funnel::read_token(path)?);
    }
    // The hosts of Cloudflare Access on the pair's road (T-718), as `podssh node` takes them.
    crate::access::take_flags(&node.access_hosts)?;
    // The serials of grants that the door refuses (T-226); serve mints none,
    // so this keeps the file and writes nothing.
    let mut none = std::io::sink();
    let mut also_none = std::io::sink();
    if let Some(code) = crate::grants::node(&node, &mut none, &mut also_none) {
        return Err(Refusal { message: "--revoked: the node's grants could not be read".to_string(), code });
    }
    // A person at the terminal (T-638), before serve says anything more.
    crate::node_ask::check(&node)?;
    if let Some(refusal) = crate::node_serve::no_road(&node) {
        return Err(refusal);
    }
    // What a reload reads again, and which road it cycles (T-1076).
    let flags = crate::node::key_flags(&node).ok();
    let place = flags.as_ref().and_then(|f| crate::channel::node_place(name, f.key.as_deref(), f.ephemeral).ok());
    let allow = flags.and_then(|flags| flags.allow);
    let token = args.node.tunnel_token_file.as_deref();
    crate::serve_cycle::start(name, node.pair_file.as_deref(), token, allow, place);
    Ok(())
}

/// The words that serve NAME adds to its line of a key that no line lists
/// (T-1220): the node's door let the client in by its podssh key, which is
/// no login. `files` are the keys' files (named, or the default). None for
/// a serve with no node, a gateway (its routes are its keys), or a node of
/// `--no-e2e`, whose door takes no key.
pub(crate) fn unlisted_hint(args: &ServeArgs, files: &[(std::path::PathBuf, bool)]) -> Option<String> {
    if args.name.is_none() || args.gateway.is_some() || args.node.node.no_e2e {
        return None;
    }
    let lists = match files {
        [] => "a --authorized-key of this serve".to_string(),
        files => files.iter().map(|(path, _)| path.display().to_string()).collect::<Vec<_>>().join(" or "),
    };
    Some(format!(
        "the node's door let this client in by its podssh key, as a member of the net or a key of --allow, but a \
         login takes an SSH key that {lists} lists: add this key's public line there"
    ))
}

/// serve NAME, with its channel, on a host that holds a net: a start with
/// no authorized key is no refusal, as a rule `ssh` of the net's policy may
/// let a member in (T-1228); the node's line of its net says how many.
/// Each other serve keeps the refusal of a set with no key (78).
pub(crate) fn with_net_login(args: &ServeArgs, sources: crate::serve_keys::Sources) -> crate::serve_keys::Sources {
    let node = args.name.is_some() && args.gateway.is_none() && !args.node.node.no_e2e;
    // One whose document went starts too: a member that connects brings it.
    let had = || {
        let own = crate::node::key_flags(&args.node.node).ok()?;
        let place = crate::channel::node_place(args.name.as_deref()?, own.key.as_deref(), own.ephemeral).ok()?;
        crate::net::netted::gone(&crate::net::latch::know_at(&place)?)
    };
    if node && crate::net::store::on() && (matches!(crate::net::store::held(), Ok(Some(_))) || had().is_some()) {
        sources.net_login()
    } else {
        sources
    }
}

/// The node's flags as the words of a unit (`--print-unit`, T-709): each
/// file by `absolute`, as a unit does not start in this directory; each
/// value as it is. `--ask` needs a person at a terminal, which a unit has
/// not (64).
pub(crate) fn words(
    flags: &NodeFlags,
    absolute: &dyn Fn(&str, &str) -> Result<String, Refusal>,
) -> Result<Vec<String>, Refusal> {
    let n = &flags.node;
    if n.ask {
        return Err(Refusal::usage("--print-unit with --ask: a unit has no terminal where a person answers"));
    }
    let mut words = Vec::new();
    let files = [
        ("--tunnel-token-file", &flags.tunnel_token_file),
        ("--ca-file", &n.ca_file),
        ("--pair-file", &n.pair_file),
        ("--key", &n.key),
        ("--allow", &n.allow),
        ("--revoked", &n.revoked),
    ];
    for (flag, file) in files {
        if let Some(file) = file {
            words.extend([flag.to_string(), absolute(flag, file)?]);
        }
    }
    for host in &n.access_hosts {
        words.extend(["--access-host".to_string(), host.clone()]);
    }
    let values = [
        ("--relay-addr", &n.relay_addr),
        ("--resume-deadline", &n.resume_deadline),
        ("--spares", &n.spares),
        ("--derp-server", &n.derp_server),
        ("--iroh-relay", &n.iroh_relay),
    ];
    for (flag, value) in values {
        if let Some(value) = value {
            words.extend([flag.to_string(), value.clone()]);
        }
    }
    let switches = [
        ("--plain", n.plain),
        ("--ephemeral-key", n.ephemeral_key),
        ("--no-e2e", n.no_e2e),
        ("--derp", n.derp),
        ("--iroh", n.iroh),
        ("--quick-tunnel", n.quick_tunnel),
        ("--warp", n.warp),
    ];
    for (flag, on) in switches {
        if on {
            words.push(flag.to_string());
        }
    }
    Ok(words)
}

#[cfg(test)]
#[path = "serve_node_tests.rs"]
mod tests;
