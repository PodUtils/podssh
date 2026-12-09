//! The flag rows of `serve` (T-107): podssh's own SSH server, over stdin
//! and stdout, its host key, and the keys that may log in; what a session
//! runs (T-108) and its shell (T-222); whether a client may forward (T-109);
//! whether a reload that takes a key out ends its sessions (T-842); a client
//! policy (T-838); a shell shared by name (T-837); a shell kept for a lease
//! (T-159); a unit of systemd that runs it (T-709); the message of the day
//! (T-119); the marks of a shell (T-120); listeners that the user asks for
//! (T-124); an audit log (T-116); a one-time code (T-115); a gateway to
//! private hosts by the login name (T-836), its routes from the net (T-902),
//! its logins decided by an approval service (T-1087); SSH certificates
//! (T-1078); the helper of the sessions (T-1074); serve NAME as a service, in
//! the background and as PID 1 (T-1076). Then the rows of `podssh node` that
//! `serve NAME` takes, each the row of node's table itself, and the token of a
//! named tunnel, `funnel`'s row (T-1075).

use super::{row, FlagKind, FlagRow};

/// `serve`: its own rows, the token of a named tunnel, then the rows of
/// [`FROM_NODE`], in that order.
pub const SERVE_FLAGS: &[FlagRow] = &SERVE_ROWS;

/// The rows of `podssh node` that `serve NAME` takes (T-1075), by their long
/// names: the pair and its relay, the session's layer, the node's key and
/// its door, the DERP road beside the pair's, the iroh road and its relays,
/// the quick tunnel, the serials of grants refused, the person at the
/// terminal and the hosts of Cloudflare Access. They are the rows of
/// `NODE_FLAGS`, so that `--help`, the parser and the manual say each one as
/// `podssh node` says it; a name that node's table does not have stops the
/// build. A road that does not carry serve's sessions yet (the tunnels of
/// Q78, the relay role, a carrier) is not taken, nor a flag of a TARGET (`--sshd`, `--exit`,
/// `--routes`, `--shares`, `--caller-line`, `--publish-tls`) or of a
/// service (`--detach`, `--install`, `--env-file`); `--net-url` and its kin
/// are serve's own rows, which the node of NAME reads too.
#[rustfmt::skip]
pub const FROM_NODE: &[&str] = &[
    "relay-addr", "ca-file", "pair-file", "plain", "resume-deadline", "spares", "key", "ephemeral-key", "allow",
    "no-e2e", "derp", "derp-server", "iroh", "iroh-relay", "quick-tunnel", "warp", "revoked", "ask", "access-host",
];

const LEN: usize = SERVE_OWN.len() + 1 + FROM_NODE.len();
const SERVE_ROWS: [FlagRow; LEN] = joined::<LEN>();

/// [`SERVE_OWN`], `--tunnel-token-file`, then each row of [`FROM_NODE`] as
/// node's table has it.
const fn joined<const N: usize>() -> [FlagRow; N] {
    let mut rows = [super::HELP_FLAG; N];
    let mut at = 0;
    while at < SERVE_OWN.len() {
        rows[at] = SERVE_OWN[at];
        at += 1;
    }
    rows[at] = super::funnel::TUNNEL_TOKEN_FILE;
    at += 1;
    let mut name = 0;
    while name < FROM_NODE.len() {
        rows[at] = node_row(FROM_NODE[name]);
        at += 1;
        name += 1;
    }
    assert!(at == N, "serve's table holds a row more or less than its parts");
    rows
}

/// The row of `podssh node`'s table whose long name is `long`.
const fn node_row(long: &str) -> FlagRow {
    let mut i = 0;
    while i < super::node::NODE_FLAGS.len() {
        if same(super::node::NODE_FLAGS[i].long, long) {
            return super::node::NODE_FLAGS[i];
        }
        i += 1;
    }
    panic!("serve takes a row of podssh node that node's table does not have");
}

/// Whether two names are the same, byte for byte, in a const context.
const fn same(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    let mut i = 0;
    while i < a.len() {
        if a[i] != b[i] {
            return false;
        }
        i += 1;
    }
    true
}

/// `serve`'s own rows.
#[rustfmt::skip]
const SERVE_OWN: &[FlagRow] = &[
    row(None, "stdio", None, FlagKind::Supported,
        "serve one SSH connection on stdin and stdout, as sshd -i, for a ProxyCommand; nothing listens", None),
    // A listener that the user asks for, after a bind that the host allows (T-124).
    row(None, "listen", Some("ADDR"), FlagKind::Supported,
        "serve each SSH connection that comes on ADDR: PORT on 127.0.0.1, ADDR:PORT on an address of this host ([::1]:PORT for IPv6), or unix:PATH, a socket of mode 0600; may be repeated; never with PODSSH_LISTEN=no", None),
    row(None, "max-connections", Some("N"), FlagKind::Supported,
        "with --listen: the connections at once, logged in or not; one more is refused with a disconnect, too many connections (default: 64)", None),
    // A deadline from the accept, and a cap on the clients not logged in (T-631).
    row(None, "pending-max", Some("N"), FlagKind::Supported,
        "with --listen: the connections at once that have not logged in; one more is refused as with --max-connections (default: 16)", None),
    row(None, "login-timeout", Some("SECS"), FlagKind::Supported,
        "with --listen: the seconds from a connection to its login, 1 to 3600; past them it ends, told why, however busy the client is (default: 60)", None),
    row(None, "host-key", Some("FILE"), FlagKind::Supported,
        "the host key: an OpenSSH private key with no passphrase, made there (Ed25519, mode 0600) when missing, never overwritten (default: serve_host_ed25519_key in the cache)", None),
    row(None, "authorized-key", Some("KEY"), FlagKind::Supported,
        "a public key that may log in, as a line of authorized_keys: TYPE BASE64 [COMMENT]; may be repeated", None),
    row(None, "authorized-keys", Some("FILE"), FlagKind::Supported,
        "a file of authorized_keys lines; may be repeated (default, with no key flag: ~/.ssh/authorized_keys)", None),
    // SSH certificates: user CAs, revoked keys and the host certificate (T-1078).
    row(None, "trusted-user-ca-keys", Some("FILE"), FlagKind::Supported,
        "a file of the public keys of CAs, one a line, as sshd's TrustedUserCAKeys: a user certificate of one logs in when it names a principal of --cert-principals, under its own options (force-command, source-address, the permit- extensions); read again on SIGHUP, where an empty or missing file trusts no CA", None),
    row(None, "cert-principals", Some("NAME,..."), FlagKind::Supported,
        "the principals that a user certificate must name, where no principals= of its cert-authority line names them; the login name grants nothing, as each login gets the account that runs serve (default: that account's name in the user database; with none, a CA without its principals refuses the start, 78)", None),
    row(None, "revoked-keys", Some("FILE"), FlagKind::Supported,
        "what never logs in, as sshd's RevokedKeys: a binary KRL of ssh-keygen -k, whose serials and key IDs hold for the CA of their section; or a text list of keys and certificates, with key:, hash:, serial: and id: lines (a serial or an ID for each CA); a file or a section that cannot be read refuses the start (78); read again on SIGHUP", None),
    row(None, "host-certificate", Some("FILE"), FlagKind::Supported,
        "the host key's certificate (ssh-keygen -s CA -h), offered beside the key to a client that trusts its CA by a @cert-authority line; one of another key, a user certificate or an expired one refuses the start (78)", None),
    row(None, "accept-env", Some("PATTERN"), FlagKind::Supported,
        "the names of a client's env requests that a session takes, with * and ?; may be repeated (default: LANG and LC_*); never LD_*, PATH, HOME, SHELL, ENV, BASH_ENV or IFS", None),
    row(None, "shell", Some("PATH"), FlagKind::Supported,
        "the shell of each session and command, the only one tried: a start where it does not run is refused (default: SHELL, then /bin/sh, /usr/bin/sh, /bin/bash, /usr/bin/bash, /bin/ash, /bin/dash)", None),
    row(None, "no-shell", None, FlagKind::Supported,
        "run no command and no shell: each such request is refused, and no shell is looked for", None),
    // A helper of the sessions, forked before the drop of privileges (T-1074).
    row(None, "privsep", Some("MODE"), FlagKind::Supported,
        "where each session's program starts (Linux): no, in serve, each session with NoNewPrivs; auto, the default, from a helper forked at the start, which holds no socket of the network and keeps no NoNewPrivs; so sudo, su and newuidmap work in a session, while serve itself keeps NoNewPrivs; but a fault of serve before a login could ask the helper for the same; where no helper can start (serve runs as root, or started with NoNewPrivs), in serve, said in one line; require, a helper or no start (78), and no upgrade of serve NAME (default: auto)", None),
    row(None, "pty", Some("MODE"), FlagKind::Supported,
        "what a pty request meets where no pty opens: auto, a devpts instance of serve's own, then a tty whose calls serve answers (Linux); then serve as the line discipline on pipes (echo, editing, Ctrl-C to the command); notify, the tty that serve answers with no pty tried, else the request refused; line, the line discipline with no pty tried; kernel, a real pty or a devpts instance, else the request refused; no, each pty request refused, as sshd's PermitTTY no (default: auto)", None),
    // The message of the day of a login shell on a tty (T-119).
    row(None, "motd", Some("FILE"), FlagKind::Supported,
        "the message of the day: shown before each login shell on a tty, never for a command, and not when ~/.hushlogin exists; at most 64 KiB, with no control character but tab and newline (default: /etc/motd, where it is there)", None),
    // The marks of OSC 133 and OSC 7 for a terminal (T-120).
    row(None, "shell-integration", None, FlagKind::Supported,
        "mark each login shell's prompts and commands for the terminal (OSC 133) and its directory (OSC 7): bash and zsh on a pty by a start file of serve's own that reads the user's, which serve never writes; the prompts and lines of serve's line discipline (default: no marks)", None),
    // A client's -R published at the relay, a pair for each (T-123, Q108).
    row(None, "publish-remote", None, FlagKind::Supported,
        "answer a client's -R (tcpip-forward) with a pair of the relay for each, at most 8 a connection, with no bind here (default: each -R is refused)", None),
    // A client's -R on a listener of the loopback, which the user asks for (T-123).
    row(None, "remote-listen", None, FlagKind::Supported,
        "answer a client's -R with a listener on this host's 127.0.0.1, at the port asked or one the system picks; where the bind fails, --publish-remote's pair if it is on (default: no listener)", None),
    row(None, "no-forwarding", None, FlagKind::Supported,
        "open no forward: each direct-tcpip channel that a client opens is refused (default: each forward dials its host and port from this host)", None),
    // A client's jump to a guest of this host by its vsock (T-1085).
    row(None, "allow-vsock", None, FlagKind::Supported,
        "open a guest's vsock for a client: a forward to vsock/CID:PORT (podssh ssh -J HOST vsock://CID:PORT, ssh -W vsock/CID:PORT) connects to that port of the guest; Linux only, checked at the start (default: each vsock/ target is refused)", None),
    row(None, "revoke-ends-sessions", None, FlagKind::Supported,
        "a SIGHUP that takes a key out of the authorized keys ends that key's open sessions, and a key's expiry-time= ends them at its time; one line names each key (default: a session goes on under the rules it logged in with)", None),
    // A login shell offered by two names, typed in or watched (T-837).
    row(None, "share", None, FlagKind::Supported,
        "offer each login shell on a pty by two names told once to its owner: one types in it, one watches it; each dies with the shell", None),
    // A shell kept after its client detached, for a lease (T-159).
    row(None, "keep-lease", Some("TIME"), FlagKind::Supported,
        "with NAME: how long a shell that its client detached (~d of podssh ssh) waits for a client, as 90s, 30m or 8h, 30 days at most; 0 keeps no shell (default: 24h)", None),
    // A client policy on each client's KEXINIT (T-838).
    super::policy::SERVE_POLICY,
    // The audit log, chained JSON lines (T-116).
    row(None, "audit-log", Some("FILE"), FlagKind::Supported,
        "append one JSON line for each login, session, forward, start and stop to FILE, mode 0600, each line chained to the one before by SHA-256; never a key, a token, the environment or session data", None),
    row(None, "audit-commands", None, FlagKind::Supported,
        "with --audit-log: also record each command line, which can hold a password (default: a command is recorded without its words)", None),
    // A one-time code after the key (T-115).
    row(None, "totp", Some("FILE"), FlagKind::Supported,
        "after a key, ask for the one-time code of the secret in FILE (base32, mode 0600) by keyboard-interactive: RFC 6238, 30 s, six digits, each code taken once", None),
    row(None, "totp-new", Some("FILE"), FlagKind::Supported,
        "make a new secret in FILE, mode 0600, never over a file that is there, print its path alone, and exit", None),
    // A gateway: the login name picks an upstream, logged in by a certificate (T-836).
    row(None, "gateway", Some("FILE"), FlagKind::Supported,
        "serve as a gateway: the login name picks a route of FILE, whose keys may take it. serve logs in at the route's pinned upstream by a certificate of its CA, and carries each session and forward there; nothing runs here. net:NAME takes the routes of the gateway NAME from the net's signed document that this host holds; approve:URL asks the approval service at URL for each login", None),
    // The routes of a gateway in the net's signed document (T-902).
    row(None, "gateway-ca", Some("FILE"), FlagKind::Supported,
        "with --gateway net:NAME: a CA's private key, mode 0600 with no passphrase, whose public half a route of the document names; may be repeated; a route whose CA is none of them is refused. With --gateway approve:URL: the one CA that signs each login's certificate", None),
    row(None, "net-url", Some("URL"), FlagKind::Supported,
        "with --gateway net:NAME, or NAME: take the net's document from URL, an https:// URL, as podssh node --net-url does: fetched at the start, unless the copy from it is younger than --net-ttl, then again each --net-ttl; with NAME, each door of the node reads that net too (default: NetUrl of the settings file)", None),
    row(None, "net-owner", Some("KEY"), FlagKind::Supported,
        "with --net-url: the owner that each document must have, its fingerprint SHA256:... or its public key (default: NetOwner of the settings file)", None),
    row(None, "net-ttl", Some("SECONDS"), FlagKind::Supported,
        "with --net-url: fetch the document again each SECONDS, 60 to 86400 (default 300)", None),
    row(None, "net-stale", Some("SECONDS"), FlagKind::Supported,
        "with --net-url: read the copy for SECONDS more past --net-ttl while its server fails, 0 to 604800 (default 3600); past that, the gateway, and the node's door of the net, let nobody in", None),
    // An approval service in place of routes (T-1087).
    row(None, "gateway-token", Some("FILE"), FlagKind::Supported,
        "with --gateway approve:URL: the file of the service's bearer token, mode 0600, trimmed; sent as Authorization: Bearer and never printed", None),
    row(None, "gateway-via-key", Some("FILE"), FlagKind::Supported,
        "with --gateway approve:URL: the file of the key, mode 0600, trimmed, 32 characters at least, that signs the PODSSH-VIA preamble of the service's WebSocket lane (HMAC-SHA256); without it each preamble is refused", None),
    row(None, "gateway-hold", Some("SECS"), FlagKind::Supported,
        "with --gateway approve:URL: how long a session with no pty waits for the operator, 1 to 3600 (default: 30)", None),
    row(None, "gateway-hold-pty", Some("SECS"), FlagKind::Supported,
        "with --gateway approve:URL: how long a session with a pty, and a login with no key, waits for the operator, 1 to 3600 (default: 600)", None),
    row(None, "gateway-upstream-net", Some("NET"), FlagKind::Supported,
        "with --gateway approve:URL: a network, ADDRESS/BITS, that a granted upstream may be in; may be repeated; an upstream in none of them is refused (default: 100.64.0.0/10)", None),
    row(None, "gateway-label", Some("WORD"), FlagKind::Supported,
        "with --gateway approve:URL: the first word of each line that the client is shown, 1 to 32 of A-Z a-z 0-9 . _ - (default: podssh)", None),
    row(None, "audit-verify", Some("FILE"), FlagKind::Supported,
        "check the chain of the audit log FILE, print what it found and the last line's SHA-256, and exit: 0 when it holds, 65 when a line was changed, 66 when FILE cannot be read", None),
    // A unit of systemd that runs serve NAME, printed (T-709).
    row(None, "print-unit", None, FlagKind::Supported,
        "with NAME: print the unit of systemd that --install would write, on stdout, and write nothing: a user unit, or with --system --run-as USER a system unit", None),
    // serve NAME as a service of the host (T-1076).
    row(None, "install", None, FlagKind::Supported,
        "with NAME: make serve NAME with these flags a service of this user, which starts it again whenever it ends, as a probe finds one: a user unit of systemd, else a LaunchAgent, else a line of the crontab at boot and one each 5 minutes; no token is written into it; with --system, a system unit", None),
    row(None, "uninstall", None, FlagKind::Supported,
        "with NAME: remove the service that --install made for serve NAME, its file of variables and its lock, and nothing else", None),
    row(None, "system", None, FlagKind::Supported,
        "with --install, --uninstall or --print-unit: a system unit, /etc/systemd/system/pod-agent-serve-NAME.service, that runs as the user of --run-as, with the hardening that leaves its sessions as sshd's; --install and --uninstall need root", None),
    row(None, "run-as", Some("USER"), FlagKind::Supported,
        "with --system: the user that serve runs as, a user of /etc/passwd other than root; the unit names its HOME, its login shell and its XDG_RUNTIME_DIR, /run/user/UID by the number", None),
    super::node::UNIT_NAME,
    row(None, "env-file", Some("FILE"), FlagKind::Supported,
        "with NAME: read serve's variables from FILE, a private file of NAME=VALUE lines, before anything else; hold FILE.lock while it runs, so that a second start ends at once: the file that --install writes", None),
    // In the background, where no init runs (T-1076).
    row(None, "detach", None, FlagKind::Supported,
        "with NAME: go to the background once the node is online, as podssh itself; for a serve that must outlive a logout or a reboot, --install", None),
    row(None, "restart", None, FlagKind::Supported,
        "with --detach: a small process in the background starts serve again whenever it ends; the wait grows from about 1 s to about 30 s, one line each time; it never gives up, but stops after 64, 77 or 78, or a stop of that process", None),
    super::detach::DETACH_NAME,
    // A reaper of orphaned processes, as PID 1 of a container (T-1076).
    row(None, "reap", None, FlagKind::Supported,
        "start serve as a child of this process, which reaps each orphaned process of the sessions (a subreaper on Linux); it passes SIGTERM, SIGINT, SIGHUP, SIGQUIT, SIGUSR1 and SIGUSR2 on to serve, and exits with serve's code; on by itself as PID 1", None),
];
