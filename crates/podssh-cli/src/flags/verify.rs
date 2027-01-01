//! The flag rows of `verify-access` (T-1077): the flags that a login needs
//! and the relay's, with the ids of `ssh` so that its arguments are read the
//! same way; the keys of a node's end-to-end channel; the roads to check,
//! the bound of each, and the JSON of the rows. A module of its own so that
//! `flags.rs` stays short; the rules of the table are in [`super`].

use super::{optional, row, FlagKind, FlagRow};

/// **`verify-access`.** Each road of a target, checked from end to end.
#[rustfmt::skip]
pub const VERIFY_FLAGS: &[FlagRow] = &[
    row(Some('p'), "port", Some("PORT"), FlagKind::Supported,
        "the host's port", None),
    row(Some('l'), "login-name", Some("USER"), FlagKind::Supported,
        "user to log in as; also user@host", None),
    row(Some('i'), "identity-file", Some("FILE"), FlagKind::Supported,
        "identity file, repeatable", None),
    row(Some('J'), "jump-host", Some("HOSTS"), FlagKind::Supported,
        "log in through these hosts first: [user@]host[:port][,...]", None),
    super::proxy_command::ALLOW,
    row(Some('F'), "config", Some("CONFIG"), FlagKind::Supported,
        "read this ssh_config file in place of ~/.ssh/config; none reads no file", None),
    row(Some('o'), "option", Some("NAME=VALUE"), FlagKind::Supported,
        "an OpenSSH option, as -o Name=Value; repeatable", None),
    row(Some('4'), "ipv4-only", None, FlagKind::Supported,
        "use IPv4 only: the relay's ?family=4, or the addresses that --direct dials", None),
    row(Some('6'), "ipv6-only", None, FlagKind::Supported,
        "use IPv6 only: the relay's ?family=6, or the addresses that --direct dials", None),
    row(Some('v'), "verbose", None, FlagKind::Supported,
        "raise log level; repeatable", None),
    row(Some('q'), "quiet", None, FlagKind::Supported,
        "quiet: no messages from podssh itself, errors included", None),
    row(None, "relay-host", Some("HOSTS"), FlagKind::Supported,
        "relay hosts to try in order, HOST[:PORT][,...] (default: env PODSSH_RELAY, else the built-in relay and its pool)", None),
    row(None, "relay-addr", Some("HOST=IP"), FlagKind::Supported,
        "use IP for HOST instead of DNS, HOST=IP[,...]; also env PODSSH_RELAY_ADDR (for hosts with no DNS)", None),
    row(None, "ca-file", Some("FILE"), FlagKind::Supported,
        "trust only the CA certificates in FILE for the relay (default: env SSL_CERT_FILE, else system and built-in roots)", None),
    row(None, "direct", None, FlagKind::Supported,
        "the host's one road is TCP, through HTTPS_PROXY when one is set; with neither it nor a relay named, the direct road is the relay's fallback", None),
    row(None, "pair-file", Some("FILE"), FlagKind::Supported,
        "node://NAME: the pair in FILE, or its operator's part, not the one stored under NAME", None),
    row(None, "client-key", Some("FILE"), FlagKind::Supported,
        "node://NAME: this client's key in FILE for the end-to-end channel, made when missing (default: client.key in the cache)", None),
    row(None, "node-key", Some("KEY"), FlagKind::Supported,
        "node://NAME: the node's key, or its fingerprint SHA256:..., in place of the pins of known-nodes", None),
    row(None, "road", Some("ROAD"), FlagKind::Supported,
        "check this road alone, by the word of its row (pair, iroh, relay, direct, ...), repeatable or ROAD,ROAD; each named is required, a fallback too", None),
    row(None, "json", None, FlagKind::Supported,
        "the rows as one JSON object on stdout, also after a failure: each road with its steps in milliseconds, the node's key and the error", None),
    optional(row(None, "timeout", Some("DURATION"), FlagKind::Supported,
        "the bound of each road, as a duration (30s, 2m), 10m at most; never required (default: env PODSSH_TIMEOUT, else 60s)", None)),
];
