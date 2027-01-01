//! The flag rows of `operator`: those of a pair, and those of the end-to-end
//! channel (T-087, T-088): this operator's key, the node's key in place of
//! the pins, and the switch that turns the channel off. And the bound on a
//! pipe's open, `--ConnectTimeout`, of `operator`, `proxy` and `pipe` (T-589),
//! with its other name `--timeout` (T-613); and `--carrier` of the other
//! clients of a node (T-595).

use super::{optional, row, FlagKind, FlagRow};

/// `operator` (T-084): a pipe, whose `--timeout` bounds its open alone, never
/// its run (T-613); and the channel's flags.
pub const PAIR_FLAGS: &[FlagRow] = &[
    row(None, "relay-addr", Some("HOST=IP"), FlagKind::Supported,
        "use IP for HOST instead of DNS, HOST=IP[,...]; also env PODSSH_RELAY_ADDR (for hosts with no DNS)", None),
    row(None, "ca-file", Some("FILE"), FlagKind::Supported,
        "trust only the CA certificates in FILE (default: env SSL_CERT_FILE, else system and built-in roots)", None),
    row(None, "pair-file", Some("FILE"), FlagKind::Supported,
        "use the pair in FILE, a private file, not the one stored under NAME (operator: its operator's part will do)", None),
    row(None, "client-key", Some("FILE"), FlagKind::Supported,
        "this operator's key in FILE, made when missing (default: client.key in the cache), which a node's allowlist may name", None),
    row(None, "node-key", Some("KEY"), FlagKind::Supported,
        "the node's key, or its fingerprint SHA256:..., in place of the pins of known-nodes", None),
    row(None, "no-e2e", None, FlagKind::Supported,
        "carry the bytes with no end-to-end channel, to a node that runs none either; the relay then sees them; a node that runs the channel is refused (70), and its preamble never reaches stdout", None),
    super::node::OWN_DEADLINE,
    // A session that ends with its link (T-612).
    super::node::OPERATOR_NO_RESUME,
    super::node::HOLD_STDIN,
    // A grant used once (T-226), or a bearer in its place (T-834).
    super::grant::OPERATOR_GRANT, super::grant::OPERATOR_BEARER,
    // The hosts of Cloudflare Access on the pair's road (T-718).
    super::node::ACCESS_HOST,
    OPERATOR_CONNECT_TIMEOUT, TIMEOUT,
    // The node at the other end of a stream that exists already (T-595).
    row(None, "carrier", Some("ADDR"), FlagKind::Supported,
        "reach the node at the other end of ADDR, a stream that exists already, with no relay and no pair: exec:CMD, a program started with no shell, as exec:'ssh -T HOST podssh node --carrier stdio NAME TARGET', or fd:N (Unix); or s3:FILE, the node's bucket of the S3 API (see FILES); or dns:FILE, the node's DNS road (see FILES); NAME is then the label under which the node's key is pinned", None),
];

/// `--carrier ADDR` of `ssh`, `cp`, `mv`, `scp` and `sftp` (T-595), and of
/// their `--exit NAME` (T-614).
pub const SSH_CARRIER: FlagRow = row(None, "carrier", Some("ADDR"), FlagKind::Supported,
    "node://NAME: reach the node at the other end of ADDR, a stream that exists already, as its one road, with no relay and no pair: exec:CMD, a program started with no shell, as exec:'ssh -T HOST podssh node --carrier stdio NAME TARGET', or fd:N (Unix); or s3:FILE, the node's bucket of the S3 API; or dns:FILE, the node's DNS road; NAME is then the label under which the node's key is pinned; with --exit NAME, the exit at the other end of ADDR dials the host", None);

/// `--carrier ADDR` of `proxy node://NAME` (T-595), as `operator` takes it,
/// and of `proxy --exit NAME` (T-614).
pub const PROXY_CARRIER: FlagRow = row(None, "carrier", Some("ADDR"), FlagKind::Supported,
    "node://NAME: reach the node at the other end of ADDR, a stream that exists already, with no relay and no pair, as podssh operator --carrier does: exec:CMD, a program started with no shell, fd:N (Unix), s3:FILE or dns:FILE; NAME is then the label under which the node's key is pinned; with --exit NAME HOST PORT, the exit at the other end of ADDR dials HOST PORT", None);

/// `--carrier ADDR` of `pipe`'s `node:` side (T-595), and of its exit
/// (T-614).
pub const PIPE_CARRIER: FlagRow = row(None, "carrier", Some("ADDR"), FlagKind::Supported,
    "node: and udp:node:: reach the node at the other end of ADDR, a stream that exists already, with no relay and no pair, as podssh operator --carrier does: exec:CMD, a program started with no shell, fd:N (Unix), s3:FILE or dns:FILE; each client of a listening side is a session of the one stream; with --exit NAME, relay: starts at the exit at the other end of ADDR, with no node: side", None);

/// `--ConnectTimeout` of `operator` (T-589).
pub const OPERATOR_CONNECT_TIMEOUT: FlagRow = row(None, "ConnectTimeout", Some("SECONDS"), FlagKind::Supported,
    "the bound on the time to the session's open, 1 to 86400: the relay's answer, the node's ready, and the handshakes of the layer and of the channel, each within its own limit too; past it one line names the step that waited, and the exit is 69; never the bytes after the open", None);
/// `--ConnectTimeout` of `proxy` (T-589).
pub const PROXY_CONNECT_TIMEOUT: FlagRow = row(None, "ConnectTimeout", Some("SECONDS"), FlagKind::Supported,
    "the bound on the time to the session's open, 1 to 86400: the relay's answer (each host's dial, TLS, the upgrade, its dial of HOST), or that of the road in its place; or the steps of node://NAME as operator has them; past it one line names the step that waited, and the exit is 69; never the bytes after the open", None);
/// `--ConnectTimeout` of `pipe` (T-589).
pub const PIPE_CONNECT_TIMEOUT: FlagRow = row(None, "ConnectTimeout", Some("SECONDS"), FlagKind::Supported,
    "node: and relay:: the bound on the time to the session's open, as operator and proxy take it, with no listening side; ssh:: each hop's ConnectTimeout too, and with no node: or relay: side the hops' alone", None);

/// `--timeout` of `operator` and `proxy` (T-613): another name of their
/// `--ConnectTimeout`, a bound on the open alone, so never required.
pub const TIMEOUT: FlagRow = optional(row(None, "timeout", Some("DURATION"), FlagKind::Supported,
    "another name of --ConnectTimeout, as a duration (30s, 2m, 1h) rounded up to whole seconds, a day at most; it bounds the session's open and never its bytes; --ConnectTimeout wins when both are given; never required (default: env PODSSH_TIMEOUT)", None));
/// `--timeout` of `pipe` (T-613).
pub const PIPE_TIMEOUT: FlagRow = optional(row(None, "timeout", Some("DURATION"), FlagKind::Supported,
    "node:, relay: and ssh:: another name of --ConnectTimeout, as a duration (30s, 2m, 1h) rounded up to whole seconds, a day at most; --ConnectTimeout wins when both are given; never required (default: env PODSSH_TIMEOUT, for a node: or relay: side of a pipe that does not listen)", None));

#[cfg(test)]
mod tests {
    use super::super::VERBS;

    /// A row that says it is another name of `--X` sits in a command that
    /// takes `--X` (T-1278: `ssh`'s help named a `--timeout` that `ssh` does
    /// not take); `ssh` takes `--ConnectTimeout` and no `--timeout`.
    #[test]
    fn a_help_names_only_the_flags_of_its_own_command() {
        for verb in VERBS {
            let takes = |name: &str| verb.flags.iter().any(|row| row.long == name);
            for row in verb.flags {
                let Some(rest) = row.help.split("another name of --").nth(1) else { continue };
                let named = rest.split(|c: char| !c.is_ascii_alphanumeric()).next().unwrap_or_default();
                assert!(takes(named), "{} --{}: names --{named}, which it does not take", verb.name, row.long);
            }
        }
        let ssh = VERBS.iter().find(|verb| verb.name == "ssh").expect("the ssh verb");
        assert!(ssh.flags.iter().any(|row| row.long == "ConnectTimeout"));
        assert!(!ssh.flags.iter().any(|row| row.long == "timeout"), "ssh takes no --timeout");
    }
}
