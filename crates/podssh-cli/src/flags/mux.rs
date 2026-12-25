//! The flag rows of `mux` (T-1082): how long a mux stays with no client,
//! the forward of `forward add` and `rm`, `-t` and `-n` of `exec`, and the
//! connection flags of `ssh` that `start` reads. A module of its own so that
//! `flags.rs` stays short; the rules of the table are in [`super`].

use super::{row, FlagKind, FlagRow};

/// **`mux`.** One warm connection for each host, held in the background:
/// `start` makes it, and `exec`, `forward`, `check`, `stop` and `list` use
/// it. The rows share their ids with `ssh`'s, so `SshArgs` reads them from
/// `mux`'s matches too.
pub const MUX_FLAGS: &[FlagRow] = &[
    row(None, "control-persist", Some("yes|no|TIME"), FlagKind::Supported,
        "start: how long the mux stays with no client, as ControlPersist: a time such as 600, 10m or 1h30m; yes (the default) keeps it until stop, and on Unix with no --home until the end of its connection; no is the same", None),
    row(None, "no-reconnect", None, FlagKind::Supported,
        "start: the mux ends with its connection; without it a mux of a home, and each on Windows, makes a lost connection again", None),
    row(None, "home", Some("DIR"), FlagKind::Supported,
        "the muxes of the installation at DIR, in place of this user's own: start makes the directory, and no two installations meet; also env PODSSH_MUX_HOME", None),
    row(None, "ahead", Some("N"), FlagKind::Supported,
        "start: how many sessions the mux keeps open for the next commands, from 0 to 8 (default 3): a command that finds one open takes one round trip in place of two", None),
    row(None, "result", Some("FILE"), FlagKind::Supported,
        "exec: write one JSON object to FILE at the end: whether the command was sent, its status or its signal, and why podssh failed", None),
    row(Some('L'), "forward-local", Some("SPEC"), FlagKind::Supported,
        "start, forward add and rm: a local forward, [bind_address:]port:host:hostport, as podssh ssh -L; the mux serves it on its connection", None),
    row(Some('D'), "dynamic-forward", Some("SPEC"), FlagKind::Supported,
        "start, forward add and rm: a SOCKS proxy on [bind_address:]port, as podssh ssh -D", None),
    row(Some('t'), "force-tty", None, FlagKind::Supported,
        "exec: ask for a pty for the command (on Unix; a mux on Windows carries no pty)", None),
    row(Some('n'), "stdin-null", None, FlagKind::Supported,
        "exec: no stdin: the command reads the null device", None),
    row(Some('p'), "port", Some("PORT"), FlagKind::Supported,
        "start: port to connect to", None),
    row(Some('l'), "login-name", Some("USER"), FlagKind::Supported,
        "start: user to log in as; also user@host", None),
    row(Some('i'), "identity-file", Some("FILE"), FlagKind::Supported,
        "start: identity file, repeatable; also -oIdentityFile=", None),
    row(Some('o'), "option", Some("NAME=VALUE"), FlagKind::Supported,
        "start: an OpenSSH option, as -o Name=Value; repeatable", None),
    row(Some('F'), "config", Some("CONFIG"), FlagKind::Supported,
        "start: read this ssh_config file in place of ~/.ssh/config; none reads no file", None),
    row(Some('J'), "jump-host", Some("HOSTS"), FlagKind::Supported,
        "start: log in through these hosts first: [user@]host[:port][,...]", None),
    row(Some('v'), "verbose", None, FlagKind::Supported,
        "raise log level; repeatable", None),
    row(Some('q'), "quiet", None, FlagKind::Supported,
        "quiet: no messages from podssh itself, errors included", None),
    row(None, "relay-host", Some("HOSTS"), FlagKind::Supported,
        "start: relay hosts to try in order, HOST[:PORT][,...] (default: env PODSSH_RELAY, else the built-in relay and its pool)", None),
    row(None, "relay-failover", Some("MODE"), FlagKind::Supported,
        "start: how the relay hosts are tried: staggered (the default), parallel or serial; also env PODSSH_RELAY_FAILOVER", None),
    row(None, "relay-addr", Some("HOST=IP"), FlagKind::Supported,
        "start: use IP for HOST instead of DNS, HOST=IP[,...]; also env PODSSH_RELAY_ADDR (for hosts with no DNS)", None),
    row(None, "ca-file", Some("FILE"), FlagKind::Supported,
        "start: trust only the CA certificates in FILE for the relay (default: env SSL_CERT_FILE, else system and built-in roots)", None),
    row(None, "direct", None, FlagKind::Supported,
        "start: connect without the relay: TCP, through HTTPS_PROXY when one is set", None),
    // The flags of a node (T-1156), with the words of `ssh`'s.
    row(None, "pair-file", Some("FILE"), FlagKind::Supported,
        "start: node://NAME: the pair in FILE, or its operator's part, not the one stored under NAME", None),
    row(None, "client-key", Some("FILE"), FlagKind::Supported,
        "start: node://NAME and a node's cf://HOST: this client's key in FILE, made when missing (default: client.key in the cache)", None),
    row(None, "node-key", Some("KEY"), FlagKind::Supported,
        "start: node://NAME and a node's cf://HOST: the node's key, or its fingerprint SHA256:..., in place of the pins of known-nodes", None),
    row(None, "no-e2e", None, FlagKind::Supported,
        "start: node://NAME: no end-to-end channel, to a node that runs none either; the relay then sees each byte", None),
    row(None, "no-resume", None, FlagKind::Supported,
        "start: node://NAME: no resume; the mux's session ends with its link, and the node keeps nothing of it after a loss", None),
];
