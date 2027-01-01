//! The flag rows of `mux` (T-1082): how long a mux stays with no client,
//! the forward of `forward add` and `rm`, `-t` and `-n` of `exec`, and the
//! connection flags of `ssh` that `start` reads. A module of its own so that
//! `flags.rs` stays short; the rules of the table are in [`super`].

use super::{row, FlagKind, FlagRow};

pub(super) const JUMP_LOGIN: FlagRow = row(None, "jump-login", Some("none"), FlagKind::Supported,
    "use only the SSH none method on the first jump, without keys or an agent", None);

pub(super) const LOGIN_METHOD: FlagRow = row(None, "login-method", Some("none"), FlagKind::Supported,
    "use only the SSH none method at the destination, without keys or an agent", None);

pub(super) const JUMP_PROXY: FlagRow = row(None, "jump-proxy", Some("exec:COMMAND"), FlagKind::Supported,
    "start a program directly for the first hop of -J, with --jump-login none and --jump-host-key", None);

pub(super) const JUMP_HOST_KEY: FlagRow = row(None, "jump-host-key", Some("SHA256:HASH|any"), FlagKind::Supported,
    "require this first-hop fingerprint for --jump-proxy, or explicitly accept any carrier key", None);

pub(super) const DIAL_ENV: FlagRow = row(None, "dial-env", Some("NAME[=VALUE]"), FlagKind::Supported,
    "repeat to set public values or require an inherited name for exec: (inherits the parent environment except PODSSH_MUX_MACHINE)", None);

pub(super) const DIAL_ENV_FILE: FlagRow = row(None, "dial-env-file", Some("FILE"), FlagKind::Supported,
    "read private NAME=VALUE lines from this absolute path on every exec: dial, suppress program stderr, store only the path", None);

pub(super) const SHARE_CARRIER: FlagRow = row(None, "share-carrier", None, FlagKind::Supported,
    "mux home: share one matching exec: jump across at most 32 channels, without PODSSH_MUX_MACHINE", None);

/// **`mux`.** One warm connection for each host, held in the background:
/// `start` makes it, and `exec`, `forward`, `check`, `stop` and `list` use
/// it. The rows share their ids with `ssh`'s, so `SshArgs` reads them from
/// `mux`'s matches too.
pub const MUX_FLAGS: &[FlagRow] = &[
    row(None, "mux-key", Some("NAME"), FlagKind::Supported,
        "name this mux by a stable handle shared by aliases of the host", None),
    row(None, "control-persist", Some("yes|no|TIME"), FlagKind::Supported,
        "start: how long the mux stays with no client, as ControlPersist: a time such as 600, 10m or 1h30m; yes (the default) keeps it until stop, and on Unix with no --home until the end of its connection; no is the same", None),
    row(None, "no-reconnect", None, FlagKind::Supported,
        "start: the mux ends with its connection; without it a mux of a home, and each on Windows, makes a lost connection again", None),
    row(None, "start", None, FlagKind::Supported,
        "connect: where no mux of HOST runs, start one with the flags of start given here, ask nothing, and give up after --wait SECONDS (default 60); one that was stopped stays so; ssh-config writes it into its block", None),
    row(None, "no-start", None, FlagKind::Supported,
        "exec, connect and ssh-config: start no mux; where none of HOST runs, or it ends while the command waits, exec gives 69 and nothing was sent; ssh-config writes it into its block", None),
    row(None, "home", Some("DIR"), FlagKind::Supported,
        "the muxes of the installation at DIR, in place of this user's own: start makes the directory, and no two installations meet; also env PODSSH_MUX_HOME", None),
    row(None, "ahead", Some("N"), FlagKind::Supported,
        "start, and add and change of a home: how many sessions the mux keeps open for the next commands, from 0 to 8 (default 3): a command that finds one open takes one round trip in place of two", None),
    row(None, "lock-file", Some("FILE"), FlagKind::Supported,
        "start with --home or on Windows, ssh-config for such a start, and add and change of a home: while FILE exists, each new command, forward and stream is refused with 77 before anything is sent, and the first line of FILE says why; none: no such file", None),
    row(None, "wait", Some("SECONDS"), FlagKind::Supported,
        "start: give up with 75 when the machine is not connected by then, and leave nothing (a home of machines goes on); exec: how long the command may wait to be sent, as -o ConnectTimeout; check and stop: how long a mux that does not answer is waited for (default 60; stop NAME of a machine of a home: 10)", None),
    row(None, "id", Some("NAME"), FlagKind::Supported,
        "exec: a name for the command, of 1 to 64 letters, digits, dots, underscores and hyphens (default: 16 random hex digits): the result says it, and remove and stop name by it what may still run", None),
    row(None, "result", Some("FILE"), FlagKind::Supported,
        "exec: write one JSON object to FILE at the end: whether the command was sent, its status or its signal, and why podssh failed", None),
    row(Some('L'), "forward-local", Some("SPEC"), FlagKind::Supported,
        "start, forward add and rm, tunnel add and remove: a local forward, [bind_address:]port:host:hostport, as podssh ssh -L; the mux serves it on its connection", None),
    row(Some('D'), "dynamic-forward", Some("SPEC"), FlagKind::Supported,
        "start, forward add and rm, tunnel add and remove: a SOCKS proxy on [bind_address:]port, as podssh ssh -D", None),
    row(Some('R'), "forward-remote", Some("SPEC"), FlagKind::Supported,
        "start, forward add and rm, tunnel add and remove: a remote forward, [bind_address:]port:host:hostport, as podssh ssh -R; a mux of a home asks for it again after each break, and until its port is free", None),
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
    JUMP_LOGIN,
    LOGIN_METHOD,
    JUMP_PROXY,
    JUMP_HOST_KEY,
    DIAL_ENV,
    DIAL_ENV_FILE,
    SHARE_CARRIER,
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
    // A home of machines (src/mux/home/).
    row(None, "json", None, FlagKind::Supported,
        "the commands of the machines of a home, and check: one JSON document on stdout, of the contract's version 1", None),
    row(None, "drain", Some("SECONDS"), FlagKind::Supported,
        "remove and stop NAME: take nothing new, and wait this long, from 0 to 86400, for the commands that were sent; 79 names those that may still run or start", None),
    row(None, "all", None, FlagKind::Supported,
        "start and stop with --home: each machine of the home, and the guard over them; exec: run the command on each machine, as --each does", None),
    row(None, "processes", Some("one|each|solo"), FlagKind::Supported,
        "start --all: one engine for all machines (default), or each in its own. Solo runs without a separate supervisor or live takeover. The home keeps the choice", None),
    row(None, "host-key", Some("KEY"), FlagKind::Supported,
        "add and change: the one host key that is taken from the machine: a public key's line, or a file that holds it", None),
    row(None, "until-idle", Some("TIME"), FlagKind::Supported,
        "start: the home ends by itself, the guard too, once nothing used it for TIME (90, 10m, 1h); a standing tunnel is use; none ends that", None),
    row(None, "each", Some("NAMES"), FlagKind::Supported,
        "exec: run one command on each of these machines at once, with a comma between the names, and write one JSON line for each", None),
    row(None, "prune", None, FlagKind::Supported,
        "apply: remove each machine and tunnel that the file does not name", None),
    row(None, "replace", None, FlagKind::Supported,
        "add: where NAME is another machine already, put this one in its place in one step; what waits for the old one is not sent", None),
    row(None, "while-pid", Some("PID"), FlagKind::Supported,
        "start: the home ends by itself once this process is gone; another process that gets its number later does not count; none ends that", None),
    row(None, "idle-limit", Some("TIME"), FlagKind::Supported,
        "add and change: end a connection that nobody used for TIME, and its dial program; the next command connects again; 0 or none: it stays", None),
    row(None, "valid-until", Some("TIME"), FlagKind::Supported,
        "add and change: from TIME on nothing new goes to the machine (77), and its connection ends with what runs; seconds since 1970, or as 2027-01-02T03:04:05Z; none: no end", None),
    row(None, "silent-limit", Some("TIME"), FlagKind::Supported,
        "add and change: how long a silent machine keeps its commands (default 10m, longer while a session waits for its road, 0 for ever)", None),
    row(None, "dial-limit", Some("TIME"), FlagKind::Supported,
        "add and change: how long one try to reach the machine may take (default 4m; 0: no limit)", None),
    row(None, "fallback", Some("WORDS"), FlagKind::Supported,
        "add and change: the words of podssh ssh for a further way to the machine, as one argument; repeatable; none: no further way", None),
    row(None, "alias", Some("NAME"), FlagKind::Supported,
        "add and change: one more name of the machine; repeatable; none: no other name", None),
];
