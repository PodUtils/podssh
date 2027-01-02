//! The flag rows of the copy verbs: `cp` and `mv`, and their `scp` and
//! `sftp` aliases. A module of its own so that `flags.rs` stays short; the
//! rules of the table are in [`super`].

use super::{row, FlagKind, FlagRow};

/// `--result-file` of the copies (T-486): the keys of `ssh --result-file`
/// in their meaning, and the files; `scp` takes it too.
pub(super) const RESULT_FILE: FlagRow = row(None, "result-file", Some("FILE"), FlagKind::Supported,
    "at the end, one JSON object in FILE: the exit, the failure and its words, the files sent, unchanged, skipped, deleted and failed, their bytes each way, and the relay", None);

/// **`cp` / `mv` and their `scp` / `sftp` aliases.** `cp` copies files over
/// SFTP or by exec (T-134, T-135); `mv` copies, then removes each source
/// (T-138).
pub const CP_FLAGS: &[FlagRow] = &[
    // **The `-P` fork, and it is measured rather than remembered.**
    // MEASURED 2026-10-02, this machine, OpenSSH_10.3p1:
    //   `scp` usage prints `[-P port]`, `sftp -h` prints `[-P port]`, and
    //   `ssh` usage prints `[-P tag]`. Three programs, one letter, two meanings.
    row(Some('P'), "port", Some("PORT"), FlagKind::Supported,
        "port to connect to; this is scp's -P", None),
    row(Some('p'), "preserve", None, FlagKind::Supported,
        "keep the access and the modification times too (the mode is kept always; from Windows, which has none, a new file gets the server's default), with -r each directory's", None),
    row(None, "owner", None, FlagKind::Supported,
        "keep the owner and the group, by number, where the side that writes may give a file away (root); else a note", None),
    row(None, "inplace", None, FlagKind::Supported,
        "write into the destination itself: its inode and hard links stay, and no second copy needs room; a failure leaves it damaged, which is said first; a link is refused", None),
    row(None, "sparse", None, FlagKind::Supported,
        "a hole for each block of 64 KiB of zeros, whatever the source; without it only a copy up of a sparse file makes holes", None),
    // What becomes of a destination that is there (T-473): GNU cp's and
    // rsync's names, as OpenSSH's scp has none.
    row(Some('n'), "no-clobber", None, FlagKind::Supported,
        "leave a destination that is there as it is, also one that comes during the copy; said once, and a skip, not a failure", None),
    row(Some('u'), "update", None, FlagKind::Supported,
        "copy a file only when its destination is missing, older, or of the same second and another size, as rsync's -u", None),
    row(Some('b'), "backup", None, FlagKind::Supported,
        "keep the old destination at its name with a suffix (~), an older backup there replaced; with --delete, a name with the suffix stays", None),
    row(None, "suffix", Some("SUFFIX"), FlagKind::Supported,
        "with --backup, the suffix of the old file's name, in place of ~", None),
    // The inbox of a session (T-1172): one file, and its path on the host.
    row(None, "inbox", None, FlagKind::Supported,
        "put one file, SRC or the bytes of stdin, in a private directory of a session on the host, and print its path there, alone: cp --inbox SRC HOST:", None),
    row(None, "session", Some("NAME"), FlagKind::Supported,
        "with --inbox, the session whose inbox takes the file: 1 to 64 letters, digits, - _ and . (default: default)", None),
    row(None, "stdin-name", Some("NAME"), FlagKind::Supported,
        "with --inbox, read the bytes from stdin, not from a file, and name the file NAME: cp --inbox --stdin-name NAME HOST:", None),
    row(None, "inbox-max", Some("BYTES"), FlagKind::Supported,
        "with --inbox, the most that one file may hold, K, M or G allowed; a larger file is refused before it is sent (default: 64M)", None),
    row(None, "inbox-total", Some("BYTES"), FlagKind::Supported,
        "with --inbox, the most that the session's inbox may hold in all, K, M or G allowed (default: 1G)", None),
    row(Some('i'), "identity-file", Some("FILE"), FlagKind::Supported,
        "identity file, repeatable; also -oIdentityFile=", None),
    row(None, "parallel", Some("K"), FlagKind::Supported,
        "copy several files K at once, and a file of more than 8 MiB as chunks, K at once; each over a channel of its own in the one connection (1 to 16); with none, 4 files at once, or 4 chunks for one large file; more small files fit when each takes one write (256 KiB); 1 copies one at a time", None),
    row(None, "connections", Some("K"), FlagKind::Supported,
        "up to K connections for each file of more than 8 MiB, each with a login of its own: for a long way with a wide line, or one that loses packets (1 to 8, default: up to 4 for slow direct cp from 256 MiB without --parallel, else 1)", None),
    row(None, "retry-for", Some("DURATION"), FlagKind::Supported,
        "after a break, try for DURATION with no new byte before the copy ends with 75; the same command then goes on (default: 5m)", None),
    row(None, "delta", None, FlagKind::Supported,
        "over an older version of the file, send only the blocks of 1 MiB that changed; a full copy when the server cannot, or when the digests then differ, which a line says without -v", None),
    row(Some('r'), "recursive", None, FlagKind::Supported,
        "copy a directory and what it holds, depth first; each link as a link, and a device, FIFO or socket skipped with a note, which is no failure", None),
    row(None, "exclude", Some("PATTERN"), FlagKind::Supported,
        "with -r, leave out a path: * and ? within a name; with a /, from the root of the copy; repeatable", None),
    row(None, "exclude-from", Some("FILE"), FlagKind::Supported,
        "with -r, the --exclude patterns of FILE, one a line; # starts a comment", None),
    row(Some('l'), "limit", Some("KBITS"), FlagKind::Supported,
        "at most KBITS Kbit/s, as OpenSSH's scp -l: a token bucket before each request", None),
    row(None, "delete", None, FlagKind::Supported,
        "with -r, delete what the target has and the source lacks, once each copy succeeded; never an excluded name, the file that a link names, the root or the home directory", None),
    row(None, "dry-run", None, FlagKind::Supported,
        "say each action that would change something (mkdir, copy, link, backup, delete, skip) on stdout, and change nothing; for a single file, and a tree with -r", None),
    row(Some('F'), "config", Some("CONFIG"), FlagKind::Supported,
        "read this ssh_config file in place of ~/.ssh/config; none reads no file", None),
    row(None, "jsonl", None, FlagKind::Supported,
        "one JSON object per event on stdout", None),
    RESULT_FILE,
    row(None, "timeout", Some("DURATION"), FlagKind::Supported,
        "bound the transfer; required with no TTY (default: env PODSSH_TIMEOUT)", None),
    // The connection, as `ssh` makes it: the same ids, so `SshArgs` reads
    // them from `cp`'s matches too.
    row(Some('o'), "option", Some("NAME=VALUE"), FlagKind::Supported,
        "an OpenSSH option, as -o Name=Value; repeatable", None),
    row(Some('J'), "jump-host", Some("HOSTS"), FlagKind::Supported,
        "log in through these hosts first: [user@]host[:port][,...]", None),
    super::proxy_command::ALLOW,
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
        "connect without the relay: TCP, through HTTPS_PROXY when one is set", None),
    super::forwarder::FORWARDER,
    super::shadowsocks::SHADOWSOCKS,
    super::vless::VLESS,
    super::vless::TROJAN,
    super::vless::TUIC,
    super::vless::HYSTERIA,
    super::via::VIA, super::via::VIA_AUTH_FILE, super::via::WSTUNNEL, super::via::WSTUNNEL_SECRET_FILE,
    super::via::CHISEL, super::via::CHISEL_AUTH_FILE, super::via::TURN, super::via::TURN_AUTH_FILE,
    // A node of a pair (T-296), with the flags of `ssh node://`.
    row(None, "pair-file", Some("FILE"), FlagKind::Supported,
        "node://NAME: the pair in FILE, or its operator's part, not the one stored under NAME", None),
    row(None, "client-key", Some("FILE"), FlagKind::Supported,
        "node://NAME and a node's cf://HOST: this client's key in FILE, made when missing (default: client.key in the cache)", None),
    row(None, "node-key", Some("KEY"), FlagKind::Supported,
        "node://NAME and a node's cf://HOST: the node's key, or its fingerprint SHA256:..., in place of the pins of known-nodes", None),
    row(None, "no-e2e", None, FlagKind::Supported,
        "node://NAME: no end-to-end channel, to a node that runs none either; the relay then sees each byte", None),
    // The exit of the net (T-431), as for podssh ssh; a node on a carrier
    // (T-595).
    super::node::EXIT, super::operator::SSH_CARRIER,
    // A session to a node that ends with its link (T-612).
    super::node::NO_RESUME,
];
