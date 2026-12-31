//! The positional arguments of each verb: what follows its options. The
//! value names and the help are what `podssh man` shows under "Arguments";
//! podssh never prints clap's own help or usage.

use clap::{Arg, Command};

/// Add the positional arguments of the verb `name` to its parser.
pub fn add(cmd: Command, name: &str) -> Command {
    // `ssh` is `[user@]host [command...]`; `cp`/`mv` are `SRC... DST`.
    match name {
        // As OpenSSH: options may follow the destination, and the first word
        // after it starts the command, which takes everything after it
        // (`podssh ssh host ls -la` runs `ls -la`). A repeated switch is
        // allowed; for a repeated value, `ssh::args` follows OpenSSH.
        "ssh" => cmd
            .args_override_self(true)
            .arg(
                Arg::new("destination")
                    .value_name("[user@]host")
                    .help("the host to log in to: [user@]host, host:PORT, [user@][IPV6]:PORT or ssh://[user@]host[:PORT]"),
            )
            .arg(
                Arg::new("remote-command")
                    .value_name("COMMAND")
                    .num_args(1..)
                    .trailing_var_arg(true)
                    .allow_hyphen_values(true)
                    .help("the command to run on the host, its words joined with spaces as OpenSSH joins them; without one, the host starts a shell"),
            ),
        // The hosts, then the command, which takes everything after its
        // first word, as `ssh`'s does; `--` before it is the usual form.
        "each" => cmd
            .arg(
                Arg::new("hosts")
                    .value_name("HOSTS")
                    .help("the hosts, a comma list of [user@]host[:port], each named as it is written here; braces as in bash, web{01..12} and {a,b}, and @GROUP of the settings file"),
            )
            .arg(
                Arg::new("remote-command")
                    .value_name("COMMAND")
                    .num_args(1..)
                    .trailing_var_arg(true)
                    .allow_hyphen_values(true)
                    .help("the command to run on each host, its words joined with spaces as OpenSSH joins them; none with --interactive"),
            ),
        // One host; a second word is clap's refusal (T-190).
        "containers" => cmd.arg(
            Arg::new("destination")
                .value_name("[user@]host")
                .help("the host whose containers are listed: [user@]host, host:PORT, [user@][IPV6]:PORT or ssh://[user@]host[:PORT]"),
        ),
        // The subcommand, then the host; `-b BLOCK` names a Host block in its place (T-1168).
        "forward" => cmd
            .arg(Arg::new("subcommand").value_name("SUBCOMMAND").help("open: list the ports that the host listens on, and forward one"))
            .arg(
                Arg::new("destination")
                    .value_name("[user@]host")
                    .help("the host: [user@]host, host:PORT, [user@][IPV6]:PORT or ssh://[user@]host[:PORT]"),
            ),
        // What to do and the host, then an ID or the command. The command
        // comes after `--`, which `job` checks: a word of it that looks like
        // a flag is then never one of podssh's.
        "job" => cmd
            .arg(
                Arg::new("subcommand")
                    .value_name("SUBCOMMAND")
                    .help("start, submit, list, status, activity, log, wait, events, fetch or stop"),
            )
            .arg(
                Arg::new("host")
                    .value_name("HOST")
                    .help("the host, [user@]host[:port], as podssh ssh takes it, with its Host blocks of ssh_config; for submit, a list of hosts as podssh each takes it, of which the one with the fewest jobs queued or running gets the job"),
            )
            .arg(
                Arg::new("words")
                    .value_name("ID|COMMAND")
                    .num_args(0..)
                    .help("log, wait and stop: the job's ID; fetch: the ID, then the directory here (default ./podssh-job-ID); start and submit: the command after --, its words joined with spaces as OpenSSH joins them, for sh on the host"),
            ),
        // The far side, then the command, which takes everything after its
        // first word, as `each`'s does (T-192).
        "run" => cmd
            .arg(
                Arg::new("target")
                    .value_name("[user@]host[:DIR]")
                    .help("the host, and the far directory of the project: under the home directory when it is relative, ~/.podssh/run/NAME when none is named; scp://[user@]host[:port][/DIR] too"),
            )
            .arg(
                Arg::new("remote-command")
                    .value_name("COMMAND")
                    .num_args(1..)
                    .trailing_var_arg(true)
                    .allow_hyphen_values(true)
                    .help("the command to run in the far directory, its words joined with spaces as OpenSSH joins them"),
            ),
        // Any count parses for `cp`, `mv` and `scp`: each says itself what a
        // short list lacks, in words clap's count error does not have.
        "cp" | "mv" | "scp" => cmd.arg(Arg::new("paths").value_name("PATH").num_args(1..).help("SRC... DST")),
        // One file, optional, so that `edit` with none says itself what it
        // needs; a second word is clap's refusal.
        "edit" => cmd.arg(
            Arg::new("file")
                .value_name("[user@]host:PATH")
                .help("the file to edit, on a server: [user@]host:path, [user@][IPV6]:path or scp://[user@]host[:port]/path"),
        ),
        // Optional, so that `sftp` with none says itself what it needs.
        "sftp" => cmd.arg(
            Arg::new("destination")
                .value_name("DESTINATION")
                .help("[user@]host[:path], sftp://[user@]host[:port][/path], or node://[user@]NAME[/ROUTE][:path], the node of a pair"),
        ),
        "chat" => cmd.arg(
            Arg::new("peer")
                .value_name("PEER")
                .help("the peer: NAME, node:NAME or node://NAME, the node of a pair; iroh:TICKET; with --listen, the label of the pair that this side serves"),
        ),
        "man" => cmd.arg(
            Arg::new("section")
                .value_name("SECTION")
                .help("one section only: a command, or relay-facts, retired-variables, environment, files, exit-status, examples or see-also; keywords selects ssh"),
        ),
        "agent" => cmd
            .arg(
                Arg::new("subcommand")
                    .value_name("SUBCOMMAND")
                    .help("add, add-password, add-passphrase, list, remove, lock or unlock; with none, the agent serves"),
            )
            .arg(
                Arg::new("args")
                    .value_name("FILE")
                    .num_args(0..)
                    .help("the key files of add, add-passphrase and remove; [USER@]HOST[:PORT] for add-password"),
            ),
        // `session SUBCOMMAND NAME`, then the host and its command (start,
        // serve) or the text (send); the ids of the last two are ssh's, so
        // that `SshArgs` reads them for start.
        "session" => cmd
            .arg(
                Arg::new("subcommand")
                    .value_name("SUBCOMMAND")
                    .help("start, send, wait, capture, stop or list; serve is what start runs in the background"),
            )
            .arg(
                Arg::new("name")
                    .value_name("NAME")
                    .help("the session's name: letters, digits, _ and -, not first a -, 32 at most"),
            )
            .arg(
                Arg::new("destination")
                    .value_name("HOST")
                    .help("start and serve: the host, as podssh ssh takes it; send: the text to type, with \\r, \\n, \\t, \\e, \\xNN and \\\\; with none, send reads it from stdin"),
            )
            .arg(
                Arg::new("remote-command")
                    .value_name("COMMAND")
                    .num_args(1..)
                    .trailing_var_arg(true)
                    .allow_hyphen_values(true)
                    .help("start and serve: the command to run on the host with a pty, in place of the login shell; send: more words of the text, joined with spaces"),
            ),
        // `mux SUBCOMMAND HOST [COMMAND...]`, or `mux forward add|rm|list HOST`:
        // the second word holds no hyphen, so a flag after the host or after
        // add is a flag; the command takes each word after its first.
        "mux" => cmd
            .arg(
                Arg::new("subcommand")
                    .value_name("SUBCOMMAND")
                    .help("start, exec, forward, connect, ssh-config, check, stop or list; with --home also add, change, remove, status, tunnel, restart or autostart"),
            )
            .arg(
                Arg::new("word")
                    .value_name("HOST")
                    .help("the host, as podssh ssh takes it; forward: add, rm or list, then the host; with --home: the name of a machine; tunnel: add, remove or list, then the name; autostart: on, off or status"),
            )
            .arg(
                Arg::new("second")
                    .value_name("COMMAND")
                    .help("exec: the command to run on the host; forward: the host; ssh-config: the name that ssh gets; tunnel: the name; add and change: the words of podssh ssh, after --"),
            )
            .arg(
                Arg::new("remote-command")
                    .value_name("ARG")
                    .num_args(1..)
                    .trailing_var_arg(true)
                    .allow_hyphen_values(true)
                    .help("exec: more words of the command, joined with spaces"),
            ),
        "detached" => cmd
            .arg(Arg::new("subcommand").value_name("SUBCOMMAND").help("list, status or stop"))
            .arg(
                Arg::new("args")
                    .value_name("NAME")
                    .num_args(0..)
                    .help("the run's name: its --detach-name, else its verb and its pid, as podssh detached list shows it"),
            ),
        "net" => cmd
            .arg(
                Arg::new("subcommand")
                    .value_name("SUBCOMMAND")
                    .help("init, add, rm, renew, invite, mint-token, policy set or clear and gateway set or rm, the owner's, each signing a new document; join, ls, show, take, policy check, test, diff or show and gateway show, each end's"),
            )
            .arg(
                Arg::new("args")
                    .value_name("NAME|KEY|FILE")
                    .num_args(0..)
                    .help("init NAME, the net's; add NAME KEY, a member and its key or fingerprint; rm NAME, or rm KEY, whose key no credential lets in then; invite NAME, a code for a new device, which join takes; mint-token [NAME], a token for a new device, which join --token-file takes; take FILE, a document that its owner signed; policy check FROM TO, policy test FILE (its cases under the policy), policy diff POLICY (what POLICY changes), policy show, policy set FILE, policy clear; gateway set NAME FILE, a gateway's routes; gateway show NAME; gateway rm NAME"),
            ),
        "funnel" => cmd.arg(
            Arg::new("target")
                .value_name("TARGET")
                .help("the HTTP service: HOST:PORT, tcp:HOST:PORT, unix-connect:PATH or exec:CMD"),
        ),
        "share" => cmd
            .arg(Arg::new("subcommand").value_name("SUBCOMMAND").help("add, rm or ls, of a running node's shares"))
            .arg(
                Arg::new("args")
                    .value_name("NAME=TARGET|NAME")
                    .num_args(0..)
                    .help("add NAME=HOST:PORT, a TCP service of the node, which an operator reaches as node://NODE/NAME; rm NAME"),
            ),
        "relay" => cmd
            .arg(
                Arg::new("subcommand")
                    .value_name("SUBCOMMAND")
                    .help("pair, join, revoke, halt, resume, status, info, trace, rank, conform, spec or serve"),
            )
            .arg(
                Arg::new("args")
                    .value_name("NAME")
                    .num_args(0..)
                    .help("the label of a pair, which you choose; for info and trace, HOST PORT"),
            ),
        "node" => cmd
            .arg(
                Arg::new("name")
                    .value_name("NAME")
                    .help("the label of a stored pair (podssh relay pair NAME); with --iroh, the node's name, which labels its key; with --temporary, the label of its lines (default upgrade)"),
            )
            .arg(
                Arg::new("target")
                    .value_name("TARGET")
                    .num_args(0..)
                    .help("the TCP service that each session reaches: HOST:PORT, or [IPV6]:PORT; ROUTE=HOST:PORT offers one more under ROUTE, which an operator names as NAME/ROUTE; ROUTE=unix-connect:PATH, a Unix socket (@NAME, abstract, on Linux); udp:HOST:PORT, alone, a UDP service; with --sshd and none, 127.0.0.1:22; with --quick-tunnel --relay and none, the relay alone; with --exit, none is needed"),
            ),
        // The kinds from the one table that the refusal of an unknown kind
        // lists too, so that the help names each of them.
        "pipe" => cmd
            .arg(Arg::new("a").value_name("A").help(format!(
                "the first address, KIND:REST, one of: {}; exec:CMD takes the program's words in one argument",
                crate::pipe::address::KINDS.join(", ")
            )))
            .arg(Arg::new("b").value_name("B").help("the second address, of the same kinds; one side at most listens")),
        "exit" => cmd.arg(
            Arg::new("name")
                .value_name("NAME")
                .help("the exit: a node of your net that runs with --exit, and the label of its pair here"),
        ),
        "operator" => cmd.arg(
            Arg::new("name")
                .value_name("NAME")
                .help("the label of a pair: stored here, or named for the --pair-file; NAME/ROUTE names a route of its node"),
        ),
        "proxy" => cmd
            .arg(
                Arg::new("target")
                    .value_name("HOST")
                    .help("the host that the relay connects to, or an IPv6 address; HOST:PORT or [IPV6]:PORT in one word also works; node://NAME[/ROUTE], with no PORT, is the node of a pair, as podssh operator NAME reaches it"),
            )
            .arg(Arg::new("port").value_name("PORT").help("the TCP port on that host; none after node://NAME")),
        "ping" => cmd.arg(
            Arg::new("destination")
                .value_name("[user@]host")
                .help("a host for the login, echo and throughput, or node://NAME for its roads; none: the relay leg"),
        ),
        "health" => cmd.arg(
            Arg::new("destination")
                .value_name("[user@]host")
                .help("the host to read: [user@]host, host:PORT, [user@][IPV6]:PORT or ssh://[user@]host[:PORT]"),
        ),
        "verify-access" => cmd.arg(
            Arg::new("destination")
                .value_name("TARGET")
                .help("[user@]host, host:PORT or ssh://[user@]host[:PORT] for its roads to the host; node://[user@]NAME, or a member of the net, for each of the node's roads"),
        ),
        "open" => cmd.arg(Arg::new("what").value_name("URL | FILE").help("an http or https URL, or a file of this host: it opens on the client")),
        "play" => cmd.arg(Arg::new("file").value_name("FILE").help("the recording: an asciicast v2 file")),
        // `tx send FILE` and `tx receive [DIR]`, at the far end of a session (T-831).
        "tx" => cmd.arg(Arg::new("subcommand").value_name("SUBCOMMAND").help("send or receive")).arg(
            Arg::new("args")
                .value_name("FILE | DIR")
                .num_args(0..=1)
                .help("send: the file that the near end receives; receive: the directory that the file comes into, the current one with none"),
        ),
        "config" => cmd.arg(Arg::new("subcommand").value_name("SUBCOMMAND").help("import")).arg(
            Arg::new("args")
                .value_name("FORMAT FILE")
                .num_args(0..)
                .help(crate::config_import::formats_help()),
        ),
        "status" => cmd.arg(
            Arg::new("destination")
                .value_name("[user@]host")
                .help("a host whose host key is looked up: [user@]host, host:PORT or [IPV6]:PORT"),
        ),
        // `-Y sign` signs each file (T-020); with none, standard input.
        "keygen" => cmd.arg(
            Arg::new("files")
                .value_name("FILE")
                .num_args(1..)
                .help("with -Y sign: the files to sign, each to FILE.sig; with none, standard input to standard output"),
        ),
        "doctor" => cmd,
        // `update` takes flags alone: a stray word is a usage error, never
        // passed over (T-968).
        "update" => cmd,
        // `mcp` reads its messages on stdin, and takes no word.
        "mcp" => cmd,
        // `serve --stdio` speaks SSH on stdin; `serve NAME` serves a pair's node;
        // `serve reload NAME` sends SIGHUP to the serve NAME that runs (T-1076).
        "serve" => cmd
            .arg(
                Arg::new("name")
                    .value_name("NAME")
                    .help("the label of a stored pair (podssh relay pair NAME), whose node this serves through the relay, with no TARGET and no listener; not with --stdio; reload, then NAME: send SIGHUP to the serve NAME that runs here"),
            )
            .arg(
                Arg::new("of")
                    .value_name("NAME")
                    .help("after reload: the label of the serve NAME that runs as this user, found by the lock that it holds in the cache"),
            ),
        // `up NAME` is `serve NAME` with the net's defaults (T-1162); the id is
        // `label` because `--name` is a flag of its own.
        "up" => cmd.arg(
            Arg::new("label")
                .value_name("NAME")
                .help("this node's name in the net, as podssh net add NAME KEY wrote it; the same as --name NAME"),
        ),
        // `ts` takes its three forms: bare (status), `[user@]host` (a session)
        // and `-W` (a byte pipe).
        "ts" => cmd
            .arg(Arg::new("destination").value_name("[user@]host").help("the tailnet host to log in to"))
            .arg(
                Arg::new("args")
                    .value_name("COMMAND")
                    .num_args(0..)
                    .last(true)
                    .help("command to run on the remote host"),
            ),
        _ => cmd.arg(Arg::new("args").num_args(0..)),
    }
}
