//! The notes of `podssh serve NAME`'s node (T-1075): the flags of `podssh
//! node` that it takes, its roads at once, a tunnel of Cloudflare's by a
//! token, and the health of each road in `podssh status`.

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
     stdout. With --tunnel-token-file FILE, it serves at the named tunnel of the token. Neither needs cloudflared. \
     FILE must be a regular file of yours that others cannot read, and no link. Else the start is refused (78) \
     before the host key is made; the token goes in no line. A tunnel of Cloudflare's goes beside the pair's road \
     and --derp, not beside --iroh (64). OpenTunnel's road and the last fallbacks dial a TARGET, which serve has not, \
     so serve takes none of their flags. podssh status shows the state of each road (roads).";

pub const STATUS_ROADS: &str = "roads lists each node of this host by its label, as the node last wrote it: at_ms, \
     pid, stale (true when the node wrote nothing for 90 s, so it stopped without a word), and roads: each road, \
     pair, derp or tunnel, with its state (online; connecting, as its loop connects again; or ended), since_ms, and \
     why, the line of the road that put it in that state, or null. A node writes it at each change and each 30 s, \
     and removes it when it stops. The list is empty when no node runs here.";
