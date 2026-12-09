//! The flag rows of `forward` (T-1168): the choice of the port and the connection flags of `ssh`
//! that reach one host, the same rows as `containers` has, with the same ids so that `SshArgs`
//! reads them. A module of its own so that `flags.rs` stays short.

use super::{row, FlagKind, FlagRow};

/// **`forward`.** `-b` is a `Host` block and not OpenSSH's bind address: the verb has no `-L`.
pub const FORWARD_FLAGS: &[FlagRow] = &[
    row(Some('b'), "block", Some("BLOCK"), FlagKind::Supported,
        "the Host block of ssh_config that names the host, in the place of the host word", None),
    row(None, "target", Some("PORT"), FlagKind::Supported,
        "forward this port of the host and ask it nothing: for a localhost:PORT that was seen in its output", None),
    row(None, "local-port", Some("PORT"), FlagKind::Supported,
        "the port here (default: the same port, and 8000 more for a port under 1024)", None),
    row(None, "list", None, FlagKind::Supported,
        "show the ports and forward none; also what a run with no terminal does", None),
    row(Some('p'), "port", Some("PORT"), FlagKind::Supported,
        "port to connect to; never a proxy port", None),
    row(Some('l'), "login-name", Some("USER"), FlagKind::Supported,
        "user to log in as; also user@host", None),
    row(Some('i'), "identity-file", Some("FILE"), FlagKind::Supported,
        "identity file, repeatable; also -oIdentityFile=", None),
    row(Some('o'), "option", Some("NAME=VALUE"), FlagKind::Supported,
        "an OpenSSH option, as -o Name=Value; repeatable", None),
    row(Some('F'), "config", Some("CONFIG"), FlagKind::Supported,
        "read this ssh_config file in place of ~/.ssh/config; none reads no file", None),
    row(Some('J'), "jump-host", Some("HOSTS"), FlagKind::Supported,
        "log in through these hosts first: [user@]host[:port][,...]", None),
    row(Some('v'), "verbose", None, FlagKind::Supported,
        "raise log level; repeatable", None),
    row(Some('q'), "quiet", None, FlagKind::Supported,
        "quiet: no messages from podssh itself, errors included", None),
    row(None, "relay-host", Some("HOSTS"), FlagKind::Supported,
        "relay hosts to try in order, HOST[:PORT][,...] (default: env PODSSH_RELAY, else the built-in relay and its pool)", None),
    row(None, "relay-failover", Some("MODE"), FlagKind::Supported,
        "how the relay hosts are tried: staggered (the default), parallel or serial; also env PODSSH_RELAY_FAILOVER", None),
    row(None, "relay-addr", Some("HOST=IP"), FlagKind::Supported,
        "use IP for HOST instead of DNS, HOST=IP[,...];
