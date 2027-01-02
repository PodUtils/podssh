//! What the parse of a command line produced: [`Parsed`]. The parser is in
//! [`crate::tree`], which re-exports this type; it is a module of its own so
//! that each file stays short.

/// **What the parse produced.** Every variant here is a decision that had
/// to be made deliberately, and each names the rule that made it.
// One value of it is made for each run, so its size costs nothing.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, PartialEq, Eq)]
pub enum Parsed {
    /// `podssh --help`, or `podssh <verb> --help`. The payload is the section
    /// name, empty for the top level.
    Help(&'static str),
    /// `podssh --version`.
    Version,
    Compat,
    /// A verb was selected. `refused` non-empty means the user asked for
    /// something this release does not do, and it is a refusal.
    Command {
        verb: &'static str,
        /// `(flag as written, what to use instead, why)`. Owned because
        /// `FlagRow::usage_form` builds a `String`: the spelling carries the
        /// metavariable, and the table is `&'static` data that must not be
        /// copied per parse. The third element is the row's own reason, so
        /// `-B` is refused with "podssh never binds", not with `-L`'s
        /// listener sentence.
        refused: Vec<(String, &'static str, &'static str)>,
        /// `-P TAG` on `ssh`: accepted, ignored, and it says so.
        tag: Option<String>,
        /// `--timeout DURATION`, verbatim. `None` when the flag was absent
        /// **and** when the verb has no `--timeout` row — the `--timeout` gate enforces
        /// only where the tree could have supplied the flag, so `ssh` (no row;
        /// adding one needs a spec row first) carries nothing and is
        /// unaffected by the gate.
        timeout: Option<String>,
        /// `--jsonl`. Verbs without the row never set it; `proxy` never
        /// carries it because `proxy --jsonl` is refused at parse (below).
        jsonl: bool,
        /// `ssh`'s whole command line; `None` for every other verb.
        ssh: Option<Box<crate::ssh::args::SshArgs>>,
        /// `keygen`'s; `None` for every other verb.
        keygen: Option<Box<crate::keygen::KeygenArgs>>,
        /// `cp`'s, `mv`'s and `scp`'s; `None` for every other verb.
        cp: Option<Box<crate::cp::CpArgs>>,
        /// `sftp`'s; `None` for every other verb.
        sftp: Option<Box<crate::sftp::SftpArgs>>,
        /// `chat`'s; `None` for every other verb.
        chat: Option<Box<crate::chat::ChatArgs>>,
    },
    /// A usage error. The message never contains a usage block.
    Usage(String),
    /// `podssh` with no subcommand at all.
    NoArguments(String),
    /// `podssh <token>` where `<token>` is not a verb.
    UnknownVerb(String),
    /// `podssh man`: which section, how to write it, and the refusals, so
    /// that a `Refused` row added to `MAN_FLAGS` later refuses instead of
    /// being dropped.
    Man {
        /// The section named on the command line, or `None` for the whole manual.
        section: Option<String>,
        /// `--no-pager`: write to stdout, never through a pager.
        no_pager: bool,
        /// `--roff`: the man(7) page instead of text.
        roff: bool,
        /// `--json`: the tables as JSON.
        json: bool,
        /// `--llms index|full`: `llms.txt` or `llms-full.txt` of the manual.
        llms: Option<String>,
        refused: Vec<(String, &'static str, &'static str)>,
    },
    /// `podssh proxy`: the positionals and options the byte pipe needs.
    Proxy {
        /// `HOST`, or `HOST:PORT` when no port follows.
        target: Option<String>,
        port: Option<String>,
        /// `--relay-host`.
        relay_host: Option<String>,
        /// `--relay-failover`.
        relay_failover: Option<String>,
        /// `--relay-addr`.
        relay_addr: Option<String>,
        /// `--ca-file`.
        ca_file: Option<String>,
        /// `--forwarder` (T-369).
        forwarder: Option<String>,
        /// `--shadowsocks` (T-373).
        shadowsocks: Option<String>,
        /// `--via` and `--via-auth-file` (T-439).
        via: crate::via::Flags,
        /// `--vless` (T-440).
        vless: Option<String>,
        /// `--early-data` (T-758).
        early_data: Option<String>,
        /// `--h2-shape` (T-763).
        h2_shape: Option<String>,
        /// `--cover-credential`: the delegated credential of a cover relay
        /// on the live connection (T-765).
        cover_credential: bool,
        /// `--trojan` (T-491).
        trojan: Option<String>,
        /// `--hysteria` (T-580).
        hysteria: Option<String>,
        /// `--tuic` (T-581).
        tuic: Option<String>,
        /// `--wstunnel` and `--wstunnel-secret-file` (T-441).
        wstunnel: crate::wstunnel::Flags,
        /// `--chisel` and `--chisel-auth-file` (T-490).
        chisel: crate::chisel::Flags,
        /// `--turn` and `--turn-auth-file` (T-621).
        turn: crate::turn::Flags,
        /// `--exit NAME` and `--client-key FILE`: the pipe starts at this
        /// exit of the net (T-431).
        exit: crate::exit::Flags,
        /// `--idle-warn SECONDS` (T-463), unparsed.
        idle_warn: Option<String>,
        /// `--hold-stdin`.
        hold_stdin: bool,
        /// The flags of a pair and of its channel, for `node://NAME` (T-587).
        node: crate::proxy_node::Flags,
        /// `--ConnectTimeout SECONDS` (T-589), unparsed.
        connect_timeout: Option<String>,
        /// `--timeout DURATION`, another name of it (T-613), unparsed.
        timeout: Option<String>,
        refused: Vec<(String, &'static str, &'static str)>,
    },
    /// `podssh status`: the relay settings in effect, and the destination
    /// whose host key it looks up.
    Status {
        relay_host: Option<String>,
        relay_addr: Option<String>,
        destination: Option<String>,
        net: bool,
        keys: bool,
        refused: Vec<(String, &'static str, &'static str)>,
    },
    /// `podssh node NAME TARGET` (T-083).
    Node(Box<crate::node::NodeArgs>),
    /// `podssh operator NAME` (T-084).
    Operator(Box<crate::operator::OperatorArgs>),
    /// `podssh pipe A B` (T-174).
    Pipe(Box<crate::pipe::PipeArgs>),
    /// `podssh relay SUBCOMMAND NAME` (T-083).
    Relay(Box<crate::relay_cmd::RelayArgs>),
    Agent(Box<crate::agent::AgentArgs>),
    /// `podssh ping` (T-053).
    Ping(Box<crate::ping::PingArgs>),
    /// `podssh health [user@]host` (T-189).
    Health(Box<crate::health::HealthArgs>),
    /// `podssh verify-access TARGET` (T-1077).
    VerifyAccess(Box<crate::verify_access::VerifyArgs>),
    /// `podssh play FILE` (T-033).
    Play(Box<crate::play::PlayArgs>),
    /// `podssh update` (T-375).
    Update(Box<crate::update::UpdateArgs>),
    /// `podssh edit [user@]host:PATH` (T-149).
    Edit(Box<crate::edit::EditArgs>),
    /// `podssh each HOSTS -- COMMAND` (T-183).
    Each(Box<crate::each::EachArgs>),
    /// `podssh containers HOST` (T-190).
    Containers(Box<crate::containers::ContainersArgs>),
    /// `podssh forward open HOST` (T-1168).
    Forward(Box<crate::forward_open::ForwardArgs>),
    /// `podssh job SUBCOMMAND HOST ...` (T-193).
    Job(Box<crate::job::JobArgs>),
    /// `podssh run [user@]host[:DIR] -- COMMAND` (T-192).
    Run(Box<crate::run_cmd::RunArgs>),
    /// `podssh config import FORMAT FILE` (T-047).
    Config(Box<crate::config_import::ConfigArgs>),
    /// `podssh tx send FILE` or `tx receive [DIR]` (T-831).
    Tx(Box<crate::tx::TxArgs>),
    /// `podssh open URL|FILE`, at the far end of a session (T-1169).
    Open(Box<crate::open_cmd::OpenArgs>),
    /// `podssh mcp` (T-055).
    Mcp(Box<crate::mcp::McpArgs>),
    /// `podssh serve --stdio` (T-107).
    Serve(Box<crate::serve::ServeArgs>),
    /// `podssh up [NAME]` (T-1162).
    Up(Box<crate::up::UpArgs>),
    /// `podssh mux SUBCOMMAND [add|rm] HOST ...` (T-1082).
    Mux(Box<crate::mux::MuxArgs>),
    /// `podssh session SUBCOMMAND NAME ...` (T-186).
    Session(Box<crate::session::SessionArgs>),
    /// `podssh detached SUBCOMMAND [NAME]` (T-392).
    Detached(Box<crate::detach::control::DetachedArgs>),
    /// `podssh net SUBCOMMAND ...` (T-429).
    Net(Box<crate::net::NetArgs>),
    /// `podssh exit NAME --listen ADDR:PORT` (T-431).
    Exit(Box<crate::exit::ExitArgs>),
    /// `podssh share SUBCOMMAND [NAME=TARGET | NAME]` (T-433).
    Share(Box<crate::share::ShareArgs>),
    /// `podssh funnel TARGET` (T-180).
    Funnel(Box<crate::funnel::FunnelArgs>),
    /// `podssh doctor`: the relay settings to check, as `proxy` takes them.
    Doctor {
        relay_host: Option<String>,
        relay_failover: Option<String>,
        relay_addr: Option<String>,
        ca_file: Option<String>,
        /// `--json`: one JSON object at the end, in place of the text.
        json: bool,
        /// `--full`: the login check too.
        full: bool,
        /// `--hop`: a first hop of `-J` alone (T-371).
        hop: Option<String>,
        /// `--policy FILE`, with `--hop`: the hop's KEXINIT judged (T-838).
        policy: Option<String>,
        /// `--forwarder`: the forwarders to check too (T-369).
        forwarder: Option<String>,
        /// `--shadowsocks`: the file whose first server is checked too (T-373).
        shadowsocks: Option<String>,
        /// `--via`: the second proxy to check too (T-439).
        via: crate::via::Flags,
        /// `--vless`: the VLESS servers to check too (T-440).
        vless: Option<String>,
        /// `--early-data`: the early data that the VLESS check offers
        /// (T-758).
        early_data: Option<String>,
        /// `--h2-shape`: the shape of the HTTP/2 road that podssh builds
        /// (T-763).
        h2_shape: Option<String>,
        /// `--trojan`: Trojan's controls by name, with no connection (T-761).
        trojan: bool,
        /// `--hysteria`: the Hysteria 2 servers to check too (T-580).
        hysteria: Option<String>,
        /// `--tuic`: the TUIC servers to check too (T-581).
        tuic: Option<String>,
        /// `--turn` and `--turn-auth-file`: the TURN server to check too (T-621).
        turn: crate::turn::Flags,
        /// `--devtunnel TUNNEL[:PORT]`: the Dev Tunnels tunnel to check too (T-755).
        devtunnel: Option<String>,
        /// `--cover NAME`: the delegated credential of a cover relay (T-766).
        cover: Option<String>,
        /// `--quick` and `--jobs N` (T-511).
        quick: bool,
        /// `--tier`: this host's verdict alone (T-706).
        tier: bool,
        jobs: Option<String>,
        /// `--stream URL` and `--stream-idle SECONDS` (T-325).
        stream: Option<String>,
        stream_idle: Option<String>,
        /// `--exit NAME`, `--exit-target` and `--client-key` (T-458).
        exit: crate::doctor::ExitFlags,
        /// `--dns-zone ZONE` and `--dns-server ADDR` (T-875).
        dns: crate::doctor::DnsFlags,
        /// `--probe HOST[:PORT]`: what a prober sees of a relay host (T-1175).
        probe: Option<String>,
        refused: Vec<(String, &'static str, &'static str)>,
    },
    /// **`podssh ts`, and it is its own variant because it carries behaviour
    /// inputs no other verb has** (Tailscale). Like `Man`, the refusal list rides
    /// along so a `Refused` row added to `TS_FLAGS` later refuses instead of
    /// being silently dropped. `mode` is the validated closed value (`auto`
    /// when the flag was absent — absence means auto, never a guess).
    Ts {
        /// `[user@]host` positional, or `None` for the bare status form.
        destination: Option<String>,
        /// Trailing command words for the host form.
        args: Vec<String>,
        /// `-W` / `--stdio-forward` `HOST:PORT` for the byte-pipe form.
        w_target: Option<String>,
        /// Validated `--ts-mode`: `auto` `tun` `socks` `tcp` `relay`.
        mode: String,
        /// `--ts-proxy` URL, verbatim.
        proxy: Option<String>,
        /// `--ts-auth-key-file` path, verbatim.
        auth_key_file: Option<String>,
        /// `--ts-state` path, verbatim.
        state: Option<String>,
        /// `--ts-ephemeral`.
        ephemeral: bool,
        /// `--ts-relay` host override, `HOST[:PORT]`, verbatim.
        relay: Option<String>,
        /// `--ts-control-url` URL, verbatim (T-334).
        control_url: Option<String>,
        /// `--ts-wait-allowlist` duration, verbatim.
        wait_allowlist: Option<String>,
        refused: Vec<(String, &'static str, &'static str)>,
        /// `--timeout DURATION`, verbatim.
        timeout: Option<String>,
        /// `--jsonl`.
        jsonl: bool,
    },
}

impl Parsed {
    /// Whether this outcome writes only to stderr. Plant 6 (`tests/binary_streams.rs`) is a
    /// `println!` in the dispatch, and the assertion is that no byte reaches
    /// stdout on any of these paths.
    pub fn is_error(&self) -> bool {
        matches!(self, Parsed::Usage(_) | Parsed::NoArguments(_) | Parsed::UnknownVerb(_))
    }

    /// Whether this outcome requires a refusal rather than dispatch. A
    /// `Command` carrying a `Refused` flag is a refusal too — an unimplemented
    /// flag is never a stub that exits 0 (`docs/cli.md`, "Exit codes").
    pub fn needs_refusal(&self) -> bool {
        match self {
            Parsed::Command { refused, .. } => !refused.is_empty(),
            Parsed::Man { refused, .. } => !refused.is_empty(),
            Parsed::Proxy { refused, .. } => !refused.is_empty(),
            Parsed::Doctor { refused, .. } => !refused.is_empty(),
            Parsed::Status { refused, .. } => !refused.is_empty(),
            Parsed::Ping(args) => !args.refused.is_empty(),
            Parsed::Health(args) => !args.refused.is_empty(),
            Parsed::VerifyAccess(args) => !args.refused.is_empty(),
            Parsed::Play(args) => !args.refused.is_empty(),
            Parsed::Update(args) => !args.refused.is_empty(),
            Parsed::Edit(args) => !args.refused.is_empty(),
            Parsed::Each(args) => !args.refused.is_empty(),
            Parsed::Containers(args) => !args.refused.is_empty(),
            Parsed::Forward(args) => !args.refused.is_empty(),
            Parsed::Job(args) => !args.refused.is_empty(),
            Parsed::Run(args) => !args.refused.is_empty(),
            Parsed::Config(args) => !args.refused.is_empty(),
            Parsed::Tx(args) => !args.refused.is_empty(),
            Parsed::Open(args) => !args.refused.is_empty(),
            Parsed::Mcp(args) => !args.refused.is_empty(),
            Parsed::Serve(args) => !args.refused.is_empty(),
            Parsed::Up(args) => !args.refused.is_empty(),
            Parsed::Mux(args) => !args.refused.is_empty(),
            Parsed::Session(args) => !args.refused.is_empty(),
            Parsed::Detached(args) => !args.refused.is_empty(),
            Parsed::Net(args) => !args.refused.is_empty(),
            Parsed::Exit(args) => !args.refused.is_empty(),
            Parsed::Share(args) => !args.refused.is_empty(),
            Parsed::Funnel(args) => !args.refused.is_empty(),
            Parsed::Node(args) => !args.refused.is_empty(),
            Parsed::Operator(args) => !args.refused.is_empty(),
            Parsed::Pipe(args) => !args.refused.is_empty(),
            Parsed::Relay(args) => !args.refused.is_empty(),
            Parsed::Agent(args) => !args.refused.is_empty(),
            Parsed::Ts { refused, .. } => !refused.is_empty(),
            other => other.is_error(),
        }
    }

    /// `--cover-credential`, when the verb that was parsed carries it:
    /// `ssh` or `proxy` (T-765).
    pub fn cover_credential(&self) -> bool {
        match self {
            Parsed::Command { ssh: Some(args), .. } => args.cover_credential,
            Parsed::Proxy { cover_credential, .. } => *cover_credential,
            _ => false,
        }
    }

    /// The words that head a line of the verb that was parsed: `podssh
    /// proxy:` and `podssh doctor:`, as each other line of theirs; `podssh:`
    /// for `ssh`, as OpenSSH's own lines (T-1010).
    pub fn head(&self) -> &'static str {
        match self {
            Parsed::Proxy { .. } => "podssh proxy",
            Parsed::Doctor { .. } => "podssh doctor",
            _ => "podssh",
        }
    }

    /// `--h2-shape`, when the verb that was parsed carries it: `ssh`,
    /// `proxy` or `doctor` (T-763). The shape is chosen once, before the
    /// run, because the road reads it where it is built.
    pub fn h2_shape(&self) -> Option<&str> {
        match self {
            Parsed::Command { ssh: Some(args), .. } => args.h2_shape.as_deref(),
            Parsed::Proxy { h2_shape, .. } => h2_shape.as_deref(),
            Parsed::Doctor { h2_shape, .. } => h2_shape.as_deref(),
            _ => None,
        }
    }
}
