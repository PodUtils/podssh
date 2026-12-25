//! podssh's command line: one tree, two renderers, and refusals that name a
//! real flag.
//!
//! **The seam is argv in, a typed command out**, and it is one seam:
//! [`tree::parse`] is the only way a command is selected, and [`dispatch`]
//! turns the result into an exit code. Everything else in this crate is a
//! renderer or a table, so there is exactly one place where a wrong command
//! line can be mistaken for a right one.
//!
//! **`podssh` with no subcommand never connects.** `docs/cli.md` makes it
//! an error that explains itself ("A word with no subcommand"): the two-stage handler in
//! [`refuse`] is why `podssh example.org` says `Try: podssh ssh example.org` and never says
//! `doctor`.
//!
//! `podssh man` ([`man`]) renders the same tables as `--help`, with the
//! facts, notes and examples beside them, as text or as roff. The flags of
//! `chat`, `cp`, `mv` and `relay` are defined so they parse and are refused
//! correctly; those commands are not implemented yet.

// The layout of the futures of a command whose roads each feature adds (`containers::run` with
// `tor`) is deeper than rustc's default of 128 queries.
#![recursion_limit = "256"]
// A dependency that no code uses fails the build (the tests have their own).
#![cfg_attr(not(test), deny(unused_crate_dependencies))]

// ZeroTier's road is Unix's alone: off Unix its crate is empty, yet the feature names it.
#[cfg(all(feature = "zerotier", not(unix)))]
use podssh_zerotier as _;

// The credentials of Cloudflare Access from files, and the hosts that the user named for them (T-718).
pub mod access;
// The ACME client of `podssh relay serve --acme NAME` (T-447).
pub mod acme;
pub mod agent;
// A bearer of --bearer (T-834): a client's signer and mint, a node's check.
pub mod bearer;
// `--carrier ADDR`: the node's road over a stream that exists already, and
// the relay role's side of it in its client (T-595).
pub mod carrier;
// `--carrier s3:FILE`: a bucket of the S3 API as that stream (T-725).
pub mod carrier_bucket;
// `--carrier dns:FILE`: names and TXT answers of DNS as that stream (T-877).
pub mod carrier_dns;
// Its `resolver` of DNS over HTTPS, through HTTPS_PROXY (T-900).
pub(crate) mod carrier_dns_https;
pub mod channel;
// The lines of an allowlist that are not keys, said once for each set (T-1025).
pub mod allow_said;
pub mod chat;
// `--chisel URL`: a chisel server in place of the relay (T-490).
pub mod chisel;
pub mod clap_error;
pub mod config_import;
// `--ConnectTimeout` of operator, proxy and pipe: one bound on the open (T-589).
pub mod connect_bound;
// `podssh containers`: the containers of a host, and --exec (T-190).
pub mod containers;
pub mod cp;
pub mod detach;
pub mod dispatch;
// `podssh forward open`: the ports that a host listens on, and the one forwarded (T-1168).
pub mod forward_open;
// The resolver, the probe of UDP and the bound of the DNS road (T-875, T-877).
pub mod dns_road;
pub mod doctor;
// `podssh each`: one command on many hosts at once (T-183).
pub mod each;
// `podssh edit`: one far file, changed in an editor here (T-149).
pub mod edit;
// The report of a failure, to the program of `PODSSH_ERROR_PROGRAM` (T-195).
pub mod error_program;
pub mod exit_codes;
// **The fault table of the exit codes, as code.** `exit_codes.rs` holds the two candidate usage constants and
// names the fork; `exitmap.rs` holds the whole table, the collision guard, and the tests that decide `2`
// versus `64`. Two modules because they answer different questions: `exit_codes.rs` is "what does this crate
// emit today", `exitmap.rs` is "what the contract says".
pub mod exitmap;
// `podssh exit NAME --listen ADDR:PORT`, and the client's side of an exit of
// the net: `--exit NAME` of proxy and pipe (T-431).
pub mod exit;
// The first thread, which runs on itself what the command's thread asks: the
// capabilities that `relay serve` drops after its bind (T-629).
pub mod first_thread;
// What a panic ends, in a build that unwinds.
pub mod fault;
// What this process holds, for the tests of a resting mux.
#[cfg(debug_assertions)]
pub mod live_bytes;
// Tables, one flag to a row: rustfmt would spread each row over many lines.
#[rustfmt::skip]
pub mod flags;
// `--h2-shape`: the HTTP/2 road's shape, chosen before the run (T-763).
mod cover_choice;
mod h2_choice;
// The HTTP/2 road that podssh dials itself, to send the shape (T-763).
pub mod h2_road;
// stdout whose each write is out when it returns.
pub mod flushing;
// The channel's preamble met by an operator of --no-e2e (T-1023).
pub mod e2e_seen;
// The channel's key or failure of the road that verify-access checks (T-1077).
pub(crate) mod e2e_peer;
// `--forwarder`: other products' WebSocket forwarders, in place of the relay (T-369).
pub mod forwarder;
// Grants used once (T-226): a client's --grant, a node's door and its mint.
pub mod grants;
// The drop of the capabilities of a start, shared by `relay serve` (T-629)
// and `serve` (T-698).
pub(crate) mod harden;
#[cfg(target_os = "linux")]
mod harden_sys;
// The signals that end a client of a node's layer with a `CLOSE` (T-586).
pub mod hangup;
pub mod help;
// `podssh health`: the facts of the far host, over one exec (T-189).
pub mod health;
// The hosts of a word: braces and groups (T-184).
pub mod hosts;
// The HTTP road of proxy and ssh, where the way refused the upgrade (T-319).
pub mod cleartext_end;
pub mod http_road;
// What doctor --stream measured of a path, kept for the HTTP road's tuning (T-319).
pub mod http_road_path;
// The command that installs a missing program, named and never run (T-590).
pub mod install_hint;
// `podssh job`: jobs on a far host, each in its tmux (T-193).
pub mod job;
// A service's error lines at their priority in the journal (T-640).
pub mod journal;
pub mod keygen;
pub mod keygen_cert;
pub mod keygen_change;
pub mod keygen_convert;
pub mod keygen_hosts;
pub mod keygen_sign;
mod keygen_signer;
pub mod keygen_sk;
// A key sealed to a TPM (T-839).
pub mod keygen_tpm;
pub(crate) mod layer_told;
pub mod layered;
pub(crate) mod leg_end;
// Whether this host has an sshd, for a roost and for doctor (T-590).
pub mod local_sshd;
// The manual (`man/`) and the pager that shows it on a terminal.
pub mod man;
// `podssh mcp`: the commands as tools for an agent (T-055).
pub mod mcp;
// `podssh net`: a user's own nodes as one net, signed by its owner (T-429).
pub mod net;
pub mod node;
pub mod node_args;
// `podssh node --ask`: a person at the node's terminal, after its door (T-638).
pub mod node_ask;
// `podssh node --carrier ADDR`: the node's socket on a stream (T-595).
pub mod node_carrier;
pub mod node_relay;
// A pair's expiry said before it comes, and the next pair taken at it (T-395).
pub mod node_expiry;
// A node's stop token, rotated where its relay rotates one (T-615).
pub mod node_rotate;
// Where a node's requests by the stop token go: its relay, or a test's role (T-710).
pub mod node_by_stop;
// Whether a pair's relay renews it, as its node learned, for `status` (T-710).
mod node_renews;
// `podssh node --install`: the node as a service of this user (T-121).
pub mod node_install;
// The flags of `podssh node` that each road reads: the keys, the resume
// deadline (T-306).
pub mod node_flags;
// `podssh node --exit`: the node lends its egress to its net (T-431).
pub mod node_exit;
// Each caller's counts of the exit, for `podssh status` (T-721).
pub(crate) mod node_exit_count;
pub(crate) mod node_exit_own;
// The ranges of an exit's --routes, judged before anything is read (T-1107).
pub(crate) mod node_routes;
// `podssh node --routes auto`: the networks that the node reaches, found at
// its start, and a cloud's with `auto,cloud` (T-1095).
pub(crate) mod routes_auto;
pub(crate) mod routes_auto_cloud;
// `podssh node NAME udp:HOST:PORT`: a UDP target, one flow for each session.
pub mod node_udp;
// `podssh node NAME ROUTE=unix-connect:PATH`: a route to a Unix socket, with
// the caller's line of `--caller-line` (T-714).
pub mod node_unix;
pub mod node_unix_open;
// `podssh node --derp`: the DERP road, and its fallback of a node with no
// pair (T-379).
pub mod node_derp;
// `podssh node --opentunnel`: the OpenTunnel road, and its fallback of a node
// with no other road (T-531, Q76).
pub mod node_opentunnel;
// `podssh node --pinggy`: the Pinggy road, a last fallback of Q78 (T-548): its
// node, its serving, its SSH leg to Pinggy's server, and its TLS key, which
// clients pin.
pub mod node_pinggy;
mod node_pinggy_serve;
pub(crate) mod pinggy_cert;
pub(crate) mod pinggy_leg;
// `podssh node --serveo`: the Serveo road, the last fallback of Q78 (T-549):
// its node, its serving, and the SSH legs of its node and its client.
pub mod node_serveo;
mod node_serveo_serve;
pub(crate) mod serveo_leg;
// `podssh node --ssh-j`: the ssh-j road, a last fallback of Q78 (T-570): a
// name derived from the node's key at ssh-j.com, a public SSH jump server.
pub mod node_bore;
mod node_bore_serve;
pub mod node_sshj;
mod node_sshj_serve;
pub(crate) mod sshj;
// `podssh node --localhost-run`: a tunnel of HTTP made by `ssh -R`, the last
// fallback of Q78 (T-565): the node, its serving and its SSH leg.
pub mod node_ssh_http;
mod node_ssh_http_serve;
pub(crate) mod ssh_http_leg;
// `podssh node --localtunnel`: the localtunnel road, the last fallback of Q78
// (T-568): the node's links and the relay role behind localtunnel's server.
pub mod node_localtunnel;
mod node_localtunnel_serve;
// `podssh node --hostc`: the hostc road, a last fallback of Q78 (T-742): the
// node's links and the relay role behind one WebSocket to hostc's server.
pub mod node_hostc;
mod node_hostc_serve;
// The node of the frp road and the file that it shares with its clients (T-498).
pub mod frp_file;
pub mod node_frp;
// The transit relay of Q65 beside a pair's road, for a node and its
// operators (T-436).
pub mod node_transit;
// croc's relay beside a pair's road, a last fallback of Q78 (T-694).
pub mod node_croc;
// ZeroTier's road beside a pair's road, the last fallback of Q78 (T-733).
pub mod node_zerotier;
pub mod zerotier;
// Tox's TCP relays beside a pair's road, a last fallback of Q78 (T-734).
pub mod node_tox;
// Yggdrasil's network beside a pair's road, a last fallback of Q78 (T-735).
pub mod node_ygg;
// HyperDHT beside a pair's road where UDP passes (T-736).
pub mod hyperdht;
pub mod node_hyperdht;
pub mod strelay;
// Syncthing's relays beside a pair's road, a last fallback of Q78 (T-571).
pub mod node_strelay;
// An onion service of the Tor network beside a pair's road, a last fallback of Q78 (T-578).
pub mod node_onion;
pub mod onion;
// smee.io's channels beside a pair's road, a last fallback of Q78 (T-741).
pub mod node_smee;
pub mod smee_road;
// Public file hosts beside a pair's road, the last of the last fallbacks of Q78 (T-738).
pub mod filehost_road;
pub mod node_filehost;
// `podssh node --gsr`: the GSRN road by a shared secret, the relay of
// gsocket (T-707): its secret file in each build, its serving with the
// feature `gsr` alone.
pub mod gsr;
pub mod node_gsr;
#[cfg(feature = "gsr")]
mod node_gsr_serve;
pub mod tox;
pub mod yggdrasil;
// The stand-in relay and root of the road's test (`tests/derp_road.rs`).
#[cfg(feature = "zerotier-test")]
pub use podssh_zerotier::stand_in as zerotier_stand_in;
// A node's pairs at the net's relay members, beside its own (T-434).
pub mod node_members;
// `podssh node --iroh`: the iroh road, with the feature `iroh` only.
#[cfg(feature = "iroh")]
pub mod node_iroh;
// What podssh gives the iroh road of pod-iroh: its TLS, resolver, proxy and
// way out, and the values of its variables.
#[cfg(feature = "iroh")]
pub mod iroh_way;
// A node's record of pkarr with each of its roads (T-445); in a build with
// no iroh road, no record.
pub mod node_record;
// The Piping Server road of a node of a pair (T-437): asked by PODSSH_PIPING,
// or unasked where the WebSocket upgrade is refused on the way (Q65).
pub mod node_piping;
// `podssh node --quick-tunnel`: a quick tunnel of Cloudflare's, which podssh
// makes itself (T-300).
pub mod node_quick;
// `podssh node --quick-tunnel --relay`: the relay role behind the node's
// quick tunnel, with no listener (T-428).
pub mod node_quick_relay;
// The quick tunnel's relay leg: the edge's port 7844 through the relay's
// forward road, for a host that reaches TCP 80 and 443 alone (T-1158).
pub mod quick_leg;
// The quick tunnel's edge inside WARP's tunnel (T-374), with the feature
// `warp`; without it, the road says what such a build does.
pub mod node_warp;
// `podssh node --publish-tls TARGET`: a site that podssh's relay role
// publishes by its name, and the node's own TLS with `--acme` (T-649).
pub mod node_publish;
pub(crate) mod node_publish_end;
// `podssh node --temporary`: the far end of `podssh ssh --upgrade` (T-167).
pub mod node_target;
pub mod node_temp;
// A node that keeps its sessions across its own upgrade (T-668).
pub mod node_upgrade;
// The soft limit of open files, raised at start within the hard one (T-564).
pub mod nofile;
// `--no-resume` of a client of a node (T-612).
pub mod no_resume;
pub mod non_interactive;
pub mod operator;
// A command's stdout, each write checked: 74 when it fails (T-965).
pub mod output;
pub mod pager;
mod pairs;
pub mod parsed;
pub mod ping;
pub mod pins;
pub mod pipe;
// PODSSH_PIPING, and the Piping Server road's dialer of `podssh ssh node://`
// (T-437).
pub mod piping_road;
pub mod play;
// `--policy FILE`: an algorithm policy, read before anything connects (T-838).
pub mod policy;
pub mod positionals;
// `podssh tx`: the far end of the 7-bit envelope (T-831).
pub mod open_client;
pub mod open_cmd;
pub mod proxy;
pub mod tx;
// `podssh proxy node://NAME`: the pipe of `podssh operator NAME` (T-587).
pub mod proxy_node;
// What `proxy` takes beside `--exit` and `--client-key`.
mod proxy_alone;
pub mod refuse;
// `podssh relay pair --code` and `podssh relay join`: pairing by a short code (T-086).
pub mod relay_cmd;
mod relay_code;
// The signed list of deployments: the keys trusted, and its words (T-346).
mod relay_deployments;
pub mod relay_diag;
mod relay_diag_text;
// How a session that a relay host carried ended, for the record of the
// hosts (T-563).
pub mod relay_ends;
// `podssh proxy` in the resumable layer at podssh's relay role, where it is
// asked for and offered (T-173).
pub mod relay_layer;
// A lease of one use for one relay host, from a file (T-1202).
pub mod lease_file;
// The one reader of a file that holds a secret: no link, closed to others (T-1081).
pub mod secret_file;
// The notes of an opener that wants a Send sink, said by a caller whose sink
// is not (pod-relay's opener and roads).
pub mod send_notes;
pub mod stop_signal;
// `podssh relay pair --renew NAME`: a pair renewed at podssh's relay role (T-592).
mod relay_renew;
// `podssh relay halt NAME` and `resume NAME`: the owner's halt of a pair (T-647).
mod relay_halt;
// `podssh relay conform`: whether one relay host keeps the contract, by
// using it (T-713): its forward checks, its quiet session and its reverse road.
mod relay_conform;
mod relay_conform_forward;
mod relay_conform_quiet;
mod relay_conform_reverse;
// `podssh relay rank`: each relay host measured from this host, the rank kept (T-606).
mod relay_rank;
mod relay_rank_legs;
// The rank of a session's background, with RelayRank auto alone (T-608).
mod relay_rank_auto;
pub mod relay_serve;
pub mod relay_settings;
pub mod relay_spec;
// `podssh relay status NAME` and `--pair-file`: a pair's state and expiry (T-591).
mod relay_status;
// The PODSSH_ names that a release stopped reading, refused by name (T-634).
pub mod retired;
// `podssh serve --stdio`: podssh's own SSH server (T-107).
pub mod serve;
// The shell that `podssh serve` runs, checked at its start (T-222).
mod serve_shell;
// The kept shells of `podssh serve NAME`: their lease and record (T-159).
mod serve_keep;
// The keys of `podssh serve`, read again on SIGHUP, and its signals (T-117).
mod serve_keys;
mod serve_keys_watch;
// The trusted CAs and the revoked keys of `podssh serve` (T-1078).
mod serve_cert_files;
// The host key's lines and its certificate at serve's start (T-107, T-1078).
mod serve_host;
// `podssh serve --allow-vsock`, checked at its start (T-1085).
mod serve_guest;
// `podssh serve --listen`: its listeners and the caps of each (T-124).
mod serve_listen;
// The client's end under `podssh serve --stdio`, which a SIGHUP comes with (T-869).
mod serve_end;
// The audit log of `podssh serve`, opened at its start and checked by --audit-verify (T-116).
mod serve_audit;
// The one-time code of `podssh serve --totp`, and --totp-new (T-115).
mod serve_totp;
// The privilege separation of `podssh serve`: its mode and its helper (T-1074).
mod serve_privsep;
// Where `podssh serve` finds the peer of its stdin and its default keys.
mod serve_where;
// `podssh serve NAME` as a service: --install, --detach --restart, --reap and reload (T-1076).
pub mod serve_service;
// The reaper of `podssh serve` as PID 1, or with --reap (T-1076).
mod serve_reap;
// `podssh serve reload NAME` and the lock of the serve NAME that runs (T-1076).
mod serve_reload;
// `podssh serve --gateway FILE`: the route table read at the start (T-836).
mod serve_gateway;
// An approval service in place of a route table (T-1087).
mod serve_gateway_approve;
// `podssh serve --gateway net:NAME`: the routes of the net's signed document (T-902).
mod serve_gateway_net;
// `podssh serve NAME`: a pair's node whose sessions serve answers (T-107).
mod node_serve;
// The flags of `podssh node` that `serve NAME` takes, read for its node (T-1075).
mod serve_node;
// The DERP road and the pair's road of one node at once, apart from
// `node_derp` for its length; their sessions reach serve too (T-1075).
mod node_derp_roads;
// Each road's health of a node, for `podssh status` (T-1075).
pub(crate) mod node_health;
// The relay's `409` at a node: a service waits for its pair, and the age of the slot (T-1154).
pub(crate) mod node_conflict;
// The end of a node in a terminal at its `409` window, not a backoff after it (T-1193).
pub(crate) mod node_window;
// A relay host with no reverse road, said in one line (T-1160).
pub(crate) mod relay_reverse_host;
// serve NAME's tunnel of Cloudflare's beside its pair's road and the DERP
// road under one keeper (T-1075): the tunnel's road, and the node's run.
mod node_serve_roads;
mod node_tunnel_road;
// A reload of serve NAME that cycles the roads whose settings changed (T-1076).
mod serve_cycle;
mod serve_cycle_runs;
// `podssh serve NAME --iroh`: serve's sessions on the iroh road (T-1075).
#[cfg(feature = "iroh")]
mod node_serve_iroh;
// The health of the iroh road's runner's roads, for `podssh status` (T-1075).
#[cfg(feature = "iroh")]
mod node_iroh_health;
// A client's `-R` under `podssh serve`, published as a pair's node (T-123).
mod serve_forward;
mod serve_listen_forward;
// `podssh mux`: one warm connection for each host, held in the background (T-1082).
pub mod mux;
// `podssh session`: a session that outlives each call of an agent (T-186).
pub mod session;
// `podssh run`: copy a project, then run a command in it (T-192).
pub mod run_cmd;
pub mod session_log;
pub mod settings;
pub mod sftp;
// `--shadowsocks FILE`: Shadowsocks servers in place of the relay (T-373).
pub mod shadowsocks;
// `podssh share`: a running node's local services by name, for its net (T-433).
pub mod share;
// `podssh funnel`: a local HTTP service at a public name (T-180).
pub mod funnel;
// `podssh funnel --opentunnel`: the funnel whose TLS ends here (T-532).
pub mod funnel_opentunnel;
// Commands of the settings file, shown and asked before they run (T-187).
pub mod snippets;
// The slim build of a bootstrap host: its files of a release, and the words
// of a refusal of a road that the full binary has (T-1086).
pub mod slim;
pub mod ssh;
pub mod status;
pub mod suggest;
pub mod tree;
// `podssh update` (T-375).
pub mod up;
mod up_name;
pub mod update;
// `podssh ts` links the vendored tailscale-rs fork, which needs a C toolchain,
// so it is compiled only with the `ts` feature (see Cargo.toml).
#[cfg(feature = "ts")]
pub mod ts;
// The line of a temporary node to `podssh ssh --upgrade` (T-167).
mod upgrade_line;
// The commit that a release build names in `--version` (T-210).
pub mod version;
// `podssh verify-access`: each road of a target, checked to `true` (T-1077).
pub mod verify_access;
// `--via URL`: a forward proxy over TLS in place of the relay (T-439).
pub mod via;
// `--trojan FILE`: Trojan servers in place of the relay (T-491).
pub mod trojan;
// `--tuic FILE`: TUIC servers in place of the relay, where UDP passes (T-581).
pub mod tuic;
// `--hysteria FILE`: Hysteria 2 servers in place of the relay, where UDP
// passes (T-580).
pub mod hysteria;
// `--vless FILE`: VLESS servers in place of the relay (T-440).
pub mod vless;
// `--wstunnel URL`: a wstunnel server in place of the relay (T-441).
pub mod wstunnel;
// `--turn URI`: a TURN server's TCP allocations in place of the relay (T-621).
pub mod turn;

pub use flags::{FlagKind, FlagRow, Verb, VERBS};
pub use tree::{parse, Parsed};
