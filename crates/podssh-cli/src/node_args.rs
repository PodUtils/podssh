//! What `podssh node` was asked to do, as the command line gives it: the
//! fields of `crate::node::NodeArgs`, and their reading from clap's matches.

use clap::ArgMatches;

/// What `podssh node` was asked to do.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NodeArgs {
    /// Show the reason when a relay-specific proxy cannot be used.
    pub verbose: bool,
    /// `--access-host`: the hosts of Cloudflare Access (T-718).
    pub access_hosts: Vec<String>,
    /// The label of a stored pair.
    pub name: Option<String>,
    /// Each TARGET: `HOST:PORT` or `[IPV6]:PORT`, and `ROUTE=TARGET` for a
    /// route (T-089), whose TARGET may be `unix-connect:PATH` (T-714).
    pub targets: Vec<String>,
    pub relay_addr: Option<String>,
    pub ca_file: Option<String>,
    /// A pair file to use in place of the store.
    pub pair_file: Option<String>,
    /// Each session's bytes as they are, with no resumable layer.
    pub plain: bool,
    /// Serve the iroh road, with no pair.
    pub iroh: bool,
    /// Serve the DERP road (T-379), beside the pair's road when there is one.
    pub derp: bool,
    /// The DERP servers, in place of the variable and the fleet, unparsed.
    pub derp_server: Option<String>,
    /// Serve the OpenTunnel road (T-531), beside the pair's road when there
    /// is one.
    pub opentunnel: bool,
    /// Serve the Pinggy road (T-548), a last fallback of Q78, beside the
    /// pair's road when there is one.
    pub pinggy: bool,
    /// Serve the Serveo road (T-549), a last fallback of Q78, beside the
    /// pair's road when there is one.
    pub serveo: bool,
    /// Serve the ssh-j road (T-570), a last fallback of Q78: a name derived
    /// from the node's key at ssh-j.com.
    pub ssh_j: bool,
    /// Serve the road of a tunnel of HTTP made by `ssh -R` at localhost.run
    /// (T-565), a last fallback of Q78.
    pub localhost_run: bool,
    /// The same road at Sandhole's public server (T-743), a last fallback
    /// of Q78 after localhost.run's.
    pub sandhole: bool,
    /// The same road at srv.us (T-566), whose name the node's key gives.
    pub srv_us: bool,
    /// The same road at tunnl.gg (T-567).
    pub tunnl_gg: bool,
    /// Serve the localtunnel road (T-568), a last fallback of Q78: a name
    /// derived from the node's key at localtunnel's public server.
    pub localtunnel: bool,
    /// Serve the hostc road (T-742), a last fallback of Q78: a tunnel of
    /// hostc's public server, its socket a WebSocket on 443.
    pub hostc: bool,
    /// Serve the bore road (T-569), a last fallback of Q78: a public port of
    /// the node's key at bore.pub.
    pub bore: bool,
    /// The file of the frp road (T-498): frps, its token and the STCP secret.
    pub frp: Option<String>,
    /// Serve the GSRN road (T-707): the relay of gsocket, where the ends
    /// meet by a shared secret; in a build with the feature `gsr`.
    pub gsr: bool,
    /// The private file of that secret; else `PODSSH_GSR_SECRET_FILE`.
    pub gsr_secret_file: Option<String>,
    /// Serve a quick tunnel of Cloudflare's, with no pair (T-300).
    pub quick_tunnel: bool,
    /// Reach the quick tunnel's edge inside WARP's tunnel first (T-374).
    pub warp: bool,
    /// The relay role behind the quick tunnel too (T-428).
    pub relay: bool,
    /// Whom the role mints for, unparsed: `relay serve`'s words.
    pub mint: Option<String>,
    /// The file that keeps the role's pairs across a restart.
    pub pairs: Option<String>,
    /// The role dials non-public targets too.
    pub allow_private: bool,
    /// The node's key file, by its earlier name (T-163).
    pub iroh_key: Option<String>,
    /// The allowlist, by its earlier name (T-163).
    pub iroh_allow: Option<String>,
    /// A key for this run only, by its earlier name (T-163).
    pub iroh_ephemeral: bool,
    /// The node's key file, on each road (T-087).
    pub key: Option<String>,
    /// The operator keys that may come in, on each road (T-087).
    pub allow: Option<String>,
    /// A key for this run only.
    pub ephemeral_key: bool,
    /// No end-to-end channel (T-088).
    pub no_e2e: bool,
    /// The iroh relays, in place of the variable and the table.
    pub iroh_relay: Option<String>,
    /// A roost (T-166): each TARGET is a standard sshd.
    pub sshd: bool,
    /// The temporary node of `podssh ssh --upgrade`, for this client key
    /// (T-167).
    pub temporary: Option<String>,
    /// `--detach`: into the background once online (T-380).
    pub detach: bool,
    /// `--restart`: the detached node started again whenever it ends (T-390).
    pub restart: bool,
    /// `--detach-name NAME`: the detached node's name (T-392).
    pub detach_name: Option<String>,
    /// `--install`: the node as a service of this user (T-121).
    pub install: bool,
    /// `--uninstall`: remove the service that `--install` made.
    pub uninstall: bool,
    /// `--print-unit`: the unit that `--install` would write, printed (T-709).
    pub print_unit: bool,
    /// `--system`: a system unit of systemd, which runs as `--run-as USER`.
    pub system: bool,
    /// `--run-as USER`: the user of the system unit.
    pub run_as: Option<String>,
    /// `--unit-name UNIT`: the service's name in its manager, in the place
    /// of the neutral one (T-1175).
    pub unit_name: Option<String>,
    /// `--env-file FILE`: the variables of the node, read before anything
    /// else; what `--install` writes for the service.
    pub env_file: Option<String>,
    /// How long a lost session is kept, unparsed (T-306).
    pub resume_deadline: Option<String>,
    /// `--spares N`: the sessions that the pair's relay role keeps readied
    /// ahead for the node's operators, unparsed (T-650).
    pub spares: Option<String>,
    /// `--exit`: lend this host's egress to the net's members (T-431).
    pub exit: bool,
    /// `--routes RANGES`: the private ranges that the exit, or the relay role
    /// of `--relay` (T-635), dials too, unparsed; `auto` and `cloud` among
    /// them are the networks that the node finds (T-1095).
    pub routes: Option<String>,
    /// `--routes-exclude RANGES`: what `--routes auto` leaves out (T-1095).
    pub routes_exclude: Option<String>,
    /// `--carrier ADDR`: the node's one road, a stream that exists already
    /// (T-595), unparsed.
    pub carrier: Option<String>,
    /// `--grant-to KEY`: print a grant used once for KEY, signed by the
    /// node's key, and serve nothing (T-226); its route and its life.
    pub grant_to: Option<String>,
    pub grant_route: Option<String>,
    pub grant_for: Option<String>,
    /// `--revoked FILE`: the serials of grants that the node refuses.
    pub revoked: Option<String>,
    /// `--ask`: a person at the node's terminal lets each key in, after the
    /// door (T-638).
    pub ask: bool,
    /// `--shares FILE`: the node's share file, read again for each session
    /// (T-433), in place of node-NAME.shares in the cache.
    pub shares: Option<String>,
    /// `--publish-tls TARGET`: the pair's sessions are a site that podssh's
    /// relay role routes here by its name (T-649), unparsed; with `--acme
    /// NAME` the node ends their TLS itself, with a certificate of a CA's
    /// (`--acme-directory URL`, else Let's Encrypt's).
    pub publish_tls: Option<String>,
    pub acme: Option<String>,
    pub acme_directory: Option<String>,
    /// `--caller-line ROUTES`: the routes to a Unix socket whose sessions
    /// start with the caller's line (T-714), unparsed.
    pub caller_line: Option<String>,
    /// `--net-url URL`, `--net-owner KEY`, `--net-ttl SECS` and `--net-stale
    /// SECS`: the net's document at a URL, fetched again each TTL (T-715).
    pub net_url: Option<String>,
    pub net_owner: Option<String>,
    pub net_ttl: Option<String>,
    pub net_stale: Option<String>,
    pub refused: Vec<(String, &'static str, &'static str)>,
}

impl NodeArgs {
    /// Whether a road of a tunnel with no account was asked: OpenTunnel's
    /// (T-531) and the last fallbacks of Q78, Pinggy's, Serveo's, ssh-j's,
    /// localhost.run's and its module's other words, hostc's, localtunnel's and
    /// bore's (T-548, T-549, T-570, T-742, T-565, T-743, T-566, T-567, T-568,
    /// T-569). One list, so that each check names each road.
    pub fn tunnel_asked(&self) -> bool {
        let first = self.opentunnel || self.pinggy || self.serveo || self.ssh_j;
        let ssh_r = self.localhost_run || self.sandhole || self.srv_us || self.tunnl_gg;
        first || ssh_r || self.hostc || self.localtunnel || self.bore
    }

    /// The arguments of `node` in `matches`.
    pub fn from_matches(matches: &ArgMatches, refused: Vec<(String, &'static str, &'static str)>) -> NodeArgs {
        let get = |id: &str| matches.get_one::<String>(id).cloned();
        NodeArgs {
            verbose: matches.get_count("verbose") > 0,
            access_hosts: matches
                .try_get_many::<String>("access-host")
                .ok()
                .flatten()
                .map(|v| v.cloned().collect())
                .unwrap_or_default(),
            name: get("name"),
            targets: matches.get_many::<String>("target").map(|v| v.cloned().collect()).unwrap_or_default(),
            relay_addr: get("relay-addr"),
            ca_file: get("ca-file"),
            pair_file: get("pair-file"),
            plain: matches.get_flag("plain"),
            iroh: matches.get_flag("iroh"),
            derp: matches.get_flag("derp"),
            derp_server: get("derp-server"),
            opentunnel: matches.get_flag("opentunnel"),
            pinggy: matches.get_flag("pinggy"),
            serveo: matches.get_flag("serveo"),
            ssh_j: matches.get_flag("ssh-j"),
            localhost_run: matches.get_flag("localhost-run"),
            sandhole: matches.get_flag("sandhole"),
            srv_us: matches.get_flag("srv-us"),
            tunnl_gg: matches.get_flag("tunnl-gg"),
            localtunnel: matches.get_flag("localtunnel"),
            hostc: matches.get_flag("hostc"),
            bore: matches.get_flag("bore"),
            frp: get("frp"),
            gsr: matches.get_flag("gsr"),
            gsr_secret_file: get("gsr-secret-file"),
            quick_tunnel: matches.get_flag("quick-tunnel"),
            warp: matches.get_flag("warp"),
            relay: matches.get_flag("relay"),
            mint: get("mint"),
            pairs: get("pairs"),
            allow_private: matches.get_flag("allow-private"),
            iroh_key: get("iroh-key"),
            iroh_allow: get("iroh-allow"),
            iroh_ephemeral: matches.get_flag("iroh-ephemeral"),
            key: get("key"),
            allow: get("allow"),
            ephemeral_key: matches.get_flag("ephemeral-key"),
            no_e2e: matches.get_flag("no-e2e"),
            iroh_relay: get("iroh-relay"),
            sshd: matches.get_flag("sshd"),
            temporary: get("temporary"),
            detach: matches.get_flag("detach"),
            restart: matches.get_flag("restart"),
            detach_name: get("detach-name"),
            install: matches.get_flag("install"),
            uninstall: matches.get_flag("uninstall"),
            print_unit: matches.get_flag("print-unit"),
            system: matches.get_flag("system"),
            run_as: get("run-as"),
            unit_name: get("unit-name"),
            env_file: get("env-file"),
            resume_deadline: get("resume-deadline"),
            spares: get("spares"),
            exit: matches.get_flag("exit"),
            routes: get("routes"),
            routes_exclude: get("routes-exclude"),
            carrier: get("carrier"),
            grant_to: get("grant-to"),
            grant_route: get("grant-route"),
            grant_for: get("grant-for"),
            revoked: get("revoked"),
            ask: matches.get_flag("ask"),
            shares: get("shares"),
            publish_tls: get("publish-tls"),
            acme: get("acme"),
            acme_directory: get("acme-directory"),
            caller_line: get("caller-line"),
            net_url: get("net-url"),
            net_owner: get("net-owner"),
            net_ttl: get("net-ttl"),
            net_stale: get("net-stale"),
            refused,
        }
    }
}
