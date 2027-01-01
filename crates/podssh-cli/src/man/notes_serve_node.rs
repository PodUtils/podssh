//! The notes of `podssh serve NAME`'s node (T-1075): the flags of `podssh
//! node` that it takes, its roads at once, a tunnel of Cloudflare's by a
//! token, the health of each road in `podssh status`, and the variable of a
//! test's stand-in of the edge.

/// How the roads of a node start (T-1377), for the notes of `podssh node`.
pub(super) const START: &str = "When podssh node or podssh serve NAME has several roads, they start together, and \
     the first one that registers makes the node ready. The line starting comes first, with the roads that it tries. \
     The line serving comes with the first road that stands, as a client can reach the node from there on. The ready: \
     line lists the pair, DERP, iroh or serve's tunnel as online, connecting or ended, with a reason for each that is \
     down. Online means registered. The door is the same on each road, and is read at each login. The roads share one \
     keeper, so a session can resume on a road that joined later. A road that is down is tried again by itself. The \
     wait is 2 s, then twice as long each time, to 5 minutes, each one drawn from its half up. While no road stands, a wait \
     is 45 s at most. A failed DERP login waits at least 150 s. The pair keeps its own pace, 45 s at most. Only a \
     relay that refuses it for load (429, or 503 for a minute) is left alone for 60 to 120 s. The last fallbacks, \
     transit and croc, start once the pair and DERP had their first attempt. They have 30 s for a session, which \
     makes the node ready. A final refusal of the edge ends the tunnel. With that road alone serve exits 0, and a new \
     start reads its credentials again. A Retry-After of the API is kept whole, and the edge's to 5 minutes. A loss \
     and a return each give one line. A stopped, expired or refused pair ends its own road. A held pair (409) is \
     tried again. If every first attempt failed, the node says no road came online and why (69). A temporary refusal \
     of a tunnel alone gives 75. A bad flag gives 64. A CA file or a proxy that the iroh road cannot use gives 78. \
     After an upgrade in place the node stays, and tries its roads again.";

pub const NODE: &str = "podssh serve NAME takes the flags of podssh node that its node uses, as the rows of \
     node's own table: --relay-addr, --ca-file, --pair-file, --plain, --resume-deadline, --spares, --key, \
     --ephemeral-key, --allow, --no-e2e, --derp, --derp-server, --iroh, --iroh-relay, --quick-tunnel, --warp, \
     --revoked, --ask and --access-host; and --tunnel-token-file, as podssh funnel has it. Each is NAME's: with \
     --stdio or --listen it is a usage error (64). With NAME, --net-url and its kin name the net that the node's doors \
     read too. A pair stored under NAME, or the one of --pair-file, gives the pair's road. --derp, --iroh and a tunnel \
     of Cloudflare's each add a road beside it, and serve holds each road at once. Each road connects again by \
     itself: the DERP road calls its home again or moves to the next server, and a tunnel connects to the edge again. \
     The pair's road takes a socket of the relay again. A session made on one road resumes on another, so the node \
     stays reachable while one road connects again. The DERP road, the iroh road and a tunnel each need a door: \
     --allow FILE, or a net that names the node's key. An operator reaches the DERP road by derp:TICKET, and the \
     iroh road by iroh:TICKET. With --quick-tunnel, the node serves at a quick tunnel whose name is the line on \
     stdout, once the edge registered it. With --tunnel-token-file FILE, it serves at the named tunnel of the token. Neither needs cloudflared. \
     FILE must be a regular file of yours that others cannot read, and no link. Else the start is refused (78) \
     before the host key is made; the token goes in no line. A tunnel of Cloudflare's goes beside the pair's road \
     and --derp, not beside --iroh (64). OpenTunnel's road and the last fallbacks dial a TARGET, which serve has not, \
     so serve takes none of their flags. podssh status shows the state of each road (roads). A member of the net may \
     log in with no SSH key, by a rule ssh of the net's policy (see podssh net). Its key is the one that the \
     end-to-end channel proved, so --no-e2e turns that login off. With a net held, serve NAME \
     starts with no authorized key: the rules ssh are then its only way in.";

pub const STATUS_ROADS: &str = "roads lists each node of this host by its label, as the node last wrote it: at_ms, \
     pid, stale (true when the node wrote nothing for 90 s, so it stopped without a word), and roads: each road, \
     pair, derp, tunnel or iroh, with its state (online; connecting, as its loop connects again; or ended), since_ms, \
     why, the road's last word on why it is not online, or null, and via, the road's path, or null. \
     last_failure is the last reason why the road was not online. It stays once the road is online, and is null \
     before the first. A road's reconnect, or null, holds 409_since_ms, when the relay first answered 409 to the pair's road, until \
     it is online. The iroh road \
     is online while its endpoint holds a connection to a home relay. Its via names that relay, and whether direct \
     paths may take UDP. A node writes it at each change and each 30 s, \
     and removes it when it stops. The list is empty when no node runs here.";

/// The variables of a test's stand-in of the edge (T-1075), in ENVIRONMENT.
pub(super) const VARIABLES: &[(&[&str], &str)] = &[(
    &["PODSSH_TEST_TUNNEL_EDGE", "PODSSH_TEST_TUNNEL_EDGE_CA"],
    "For tests only: HOST:PORT of a stand-in of the edge of Cloudflare's tunnels. A tunnel of a node, of serve \
      NAME or of funnel dials it in place of the edge's SRV record and its two names. Its TLS is checked as the \
      edge's: the name h2.cftunnel.com under the edge's roots. PODSSH_TEST_TUNNEL_EDGE_CA names a PEM file of \
      the stand-in's CA, which those roots take only while PODSSH_TEST_TUNNEL_EDGE is set. A node says when it \
      is set. A value that is not HOST:PORT leaves the edge as it is, with one line.",
)];
