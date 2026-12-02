//! The notes of `podssh serve NAME`'s node (T-1075): the flags of `podssh
//! node` that it takes, its two roads at once, a tunnel of Cloudflare's by a
//! token, and the health of each road in `podssh status`.

pub const NODE: &str = "podssh serve NAME takes the flags of podssh node that its node uses, as the rows of \
     node's own table: --relay-addr, --ca-file, --pair-file, --plain, --resume-deadline, --spares, --key, \
     --ephemeral-key, --allow, --no-e2e, --derp, --derp-server, --quick-tunnel, --warp, --revoked, --ask and \
     --access-host; and --tunnel-token-file, as podssh funnel has it. Each is NAME's: with --stdio or --listen it is \
     a usage error (64). With NAME, --net-url and its kin name the net that the node's doors read too. With --derp, \
     the node holds the DERP road and, when a pair is stored under NAME, the pair's road at once. Each road connects \
     again by itself: the DERP road calls its home again or moves to the next server, and the pair's road takes a \
     socket of the relay again. A session made on one road resumes on the other, and the node stays reachable on one \
     road while the other connects again. The DERP road needs a door, --allow FILE or a net that names the node's \
     key, as with podssh node --derp; an operator reaches it by derp:TICKET, or by node://NAME with the ticket. With \
     --quick-tunnel, the node serves at a quick tunnel in place of the pair's road; with --tunnel-token-file FILE, \
     at the named tunnel of the token. Neither needs cloudflared, and each needs a door too. FILE must be a regular \
     file of yours that others cannot read, and no link. Else the start is refused (78) before the host key is \
     made; the token goes in no line. A tunnel of Cloudflare's and --derp are not held at once yet (64). The iroh road, \
     OpenTunnel's and the last fallbacks dial a TARGET, which serve has not, so serve takes none of their flags. podssh \
     status shows the state of each road (roads).";

pub const STATUS_ROADS: &str = "roads lists each node of this host by its label, as the node last wrote it: at_ms, \
     pid, stale (true when the node wrote nothing for 90 s, so it stopped without a word), and roads: each road, \
     pair or derp, with its state (online; connecting, as its loop connects again; or ended), since_ms, and why, the \
     line of the road that put it in that state, or null. A node writes it at each change and each 30 s, and removes \
     it when it stops. The list is empty when no node runs here.";
