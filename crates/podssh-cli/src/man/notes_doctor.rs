//! The notes of `podssh doctor` for the time of a run (T-511): its sections
//! at once, `--jobs` and `--quick`; its diagnosis of the TLS handshakes
//! (T-487); its burst of handshakes (T-747); its line of the NAT's mapping (T-641); its line of IPv6 targets (T-253); its line of a request with no
//! TLS (T-326); its line of HTTP/2 (T-321); its section of an exit (T-458);
//! and its probes of what a path does to a stream (T-325), with the relay
//! role's side of them. Apart from the others so that each file stays short.

pub(super) const DOCTOR_AT_ONCE: &str = "The sections that connect run at once by default, each into its own part of \
     the report, and the report keeps its order: a section's lines go out once each section before it has ended. The \
     first one that still runs goes out line by line. So a run takes about as long as its longest section, not their \
     sum. Each section reaches its servers one at a time, as before. So a run holds at most one connection for each \
     section that runs. Those are the egress, the relay, OpenTunnel, DERP, the public carriers, the net's member \
     relays, and each road that it names. The exceptions are the one UDP socket of the line nat and the 6 handshakes \
     at once of the section burst. The relay's forward also races its hosts as podssh ssh does. --jobs N, or \
     DoctorJobs N in the settings file, starts at most N sections together, in the order of the report; --jobs 1 runs \
     one after another.";

pub(super) const DOCTOR_QUICK: &str = "--quick checks this host, the egress and the relay alone, what each run of \
     podssh ssh and podssh proxy needs. It adds the section of each road that the run names (--forwarder, \
     --shadowsocks, --via, --vless). It leaves out the quick tunnel's edge: the lines quick tunnel roots, UDP out, \
     edge road and edge relay leg. So --quick --full makes no QUIC handshake. It also leaves out the line nat, \
     and iroh and tor in a build with them. It leaves out OpenTunnel, DERP, the public carriers, the pairs and the net \
     held; its last line, sections in the section left out, names them, as ????: checks that did not run.";

pub(super) const DOCTOR_BURST: &str =
    "The section burst runs after the relay's checks, and in --quick too. It opens 6 \
     TLS handshakes with the first relay host at once and 6 one after another, within 10 s. They go in two rounds \
     whose order is swapped (burst, one at a time, one at a time, burst). Its line concurrency says no concurrency \
     limit seen up to 6; or a concurrency limit, k/6 together and 6/6 one at a time, where fewer sessions at once may \
     hold; or not shown to be a concurrency limit, where a handshake fails alone too. The line of a limit names the \
     kind of each failure (reset, timeout, refused, refused by the proxy). Through a proxy, it measures the proxy's \
     limit. In --json, its numbers are k, burst_ok, control_ok and each round's.";

pub(super) const DOCTOR_TIER: &str = "--tier checks this host alone, with the lines of its section, and ends with one \
     verdict of its capabilities in the section tier. identity is a user name, from the database or a variable, and \
     the capability to bind a port below 1024. That capability is read from the sets of /proc/self/status, which \
     podssh reads and never changes. exec is the probe of the line exec: a copy of podssh ran from a directory, or \
     none did. terminal is the line pty. state is the line token cache: a directory of the cache that can be written. \
     resolver is one class of the order of the dialer: a proxy that is given the names, a pin, the system resolver, a \
     fresh cached address, DNS over HTTPS, or none. It costs one lookup of the first relay host's name, with no proxy \
     set, and one request at each DNS over HTTPS resolver at most. Each is ok, closed or ????: a capability that could \
     not be read is ????, never ok. A closed capability is a fact and never fails the run (the exit stays 1 only for \
     FAIL); it counts as nothing. Its line ends with unavailable because of this and the commands and flags that it \
     closes, from one table in the code: identity (podssh ssh with no user@host, a listener of podssh relay serve or \
     of podssh exit on a port below 1024); exec (the detached runs of session, node and pipe, update); terminal \
     (session, podssh node --sshd); state (session, detached); and resolver (ssh, proxy and pipe, which need the \
     relay's name). The line verdict counts them. The memfd and execveat route is not probed: the rung of exec is the \
     path probe alone. --tier ends the run before the egress, with --hop and --stream. The MCP tool doctor takes it as \
     tier. --tier with --hop, --probe, --policy, --dns-zone or --dns-server is a usage error (64), as it would pass them over.";

pub(super) const DOCTOR_DIAGNOSIS: &str = "The line TLS reference makes TLS with github.com on port 443 by its name, \
     its certificate checked. It goes straight out with no proxy, else over the CONNECT that the proxy took for it. It \
     says what it met: a handshake, a reset or a timeout. After the counts, a line diagnosis names a case that the \
     handshakes of the roads show beside it, and counts as nothing. Those roads are each relay host, each DERP server, \
     and each resolver of DNS over HTTPS with no proxy. In a build with iroh, they are each relay of n0's too: each \
     relay host reset while github.com's completed is an egress that resets TLS for each name that it does not list. \
     There a road through a listed name serves (--forwarder, --via, a relay of your own); each handshake reset, \
     github.com's too, is an egress that resets each one on port 443; each timed out, github.com's too, is a path that \
     drops them, not one that lists names; a resolver, asked by its address with no name, that timed out says nothing \
     of names. A reset and a timeout are read from the kind of the error, never from its words, which differ between \
     systems. With --json, diagnosis lists each, with kind (tls-names, tls-reset or tls-dropped), detail and evidence, \
     the names that show it. It holds these cases alone, so it is often empty. A check that failed is in checks, with \
     the status FAIL.";

pub(super) const DOCTOR_NAT: &str = "The line nat is in the section egress. It says whether the NAT in front of this \
     host keeps one mapping for a local port whatever the destination: one UDP socket of port 0 asks two STUN servers \
     in turn for the address that each saw. Each ask is a Binding Request of RFC 8489 with 3 tries of 1 s. An answer \
     is taken only from the address asked and with the request's id. The servers by default: Cloudflare's \
     stun.cloudflare.com:3478, which its Realtime TURN documentation names, then Google's stun.l.google.com:19302, \
     which WebRTC's samples name; PODSSH_STUN names others, or no turns the line off. Both saw this host's own \
     address: no NAT. Both saw one address: one mapping for all destinations, so a peer that learns it may reach this \
     host directly (hole punching can work). Two addresses: a mapping for each destination, where hole punching will \
     not work and the relays carry each session. Each is ok, a fact; ???? where no UDP socket binds, and with fewer \
     than two mapped addresses. A server that is silent, or one that answered with none or with an error, is named. \
     UDP goes straight out, as no proxy carries it, whether a proxy is set or not; PODSSH_OFFLINE sends nothing.";

pub(super) const DOCTOR_IPV6: &str = "The line ipv6, in the section relay, says whether an IPv6 target can be \
     reached. Through the first relay host that answered, by what its /relays.json says of its host's way \
     out: podssh relay serve says yes, none (and refuses an IPv6 target before the upgrade) or that it cannot tell, \
     and how it knows; the default relay says nothing of it, and the line gives its egress when last measured, on \
     2026-11-03: none, as each IPv6 target upgraded and then closed with 1011. Direct, by this host's own probes, \
     which send nothing: through a proxy, the proxy's way out decides; else an IPv6 socket made and closed, then \
     this host's table of IPv6 routes where Linux gives one. The line is ok, a fact; ???? when no relay host \
     answered or its /relays.json cannot be read.";

pub(super) const DOCTOR_REVERSE: &str = "The line reverse road, in the section relay, names the hosts of the run's \
     list whose /health says reverse.enabled: they make pairs and take nodes. Each host's line relay ends with pairs: \
     yes or pairs: no. The line is ok, a fact, also when no host serves the road; ???? when no host answered or none \
     said.";

pub(super) const DOCTOR_EXIT: &str = "--exit NAME checks the exit NAME of your net, among the roads that the run \
     names, with --quick too. It checks it as podssh proxy --exit NAME reaches it: exit net, what the net held says: \
     NAME a member with the role exit, and the rule of its policy that lets this client reach exit:NAME. This client's \
     key is --client-key FILE, else client.key in the cache; the line is ???? where this host holds no net; exit pair, \
     the pair kept under NAME; exit, one session from the exit to --exit-target HOST:PORT (github.com:22 by default, \
     identified by its published host key; another target by its first bytes), with the node's verdict. A refusal says \
     whose it is: the road (the relay, or the pair), the channel, the net's policy, the exit's check of an address, or \
     its dial.";

pub(super) const DOCTOR_CLEARTEXT: &str = "The line cleartext is in the section relay. It says what a request with no \
     TLS meets on the way to the first relay host that answered (else the first host). It asks at the host's port, and \
     at port 80 beside 443, as the cleartext road would meet it: the CONNECT that the proxy takes, then GET /health \
     with no token and no target, and what came back, named: a reset or a close with no answer (a hop that expects TLS \
     cuts cleartext); a record of TLS (the far end speaks TLS alone there); the edge's refusal (a 400 that says that a \
     request of plain HTTP was sent to its HTTPS port); a refusal by policy (403), a redirect, or an answer, the \
     relay's own /health named; then whether the road reaches the relay. One probe after another. The line is ok, a \
     fact, as a reset is no fault where TLS answers; ???? when the proxy setting cannot be read. With --forwarder, the \
     section of the forwarders has the same line for each one's host, at 443 and 80. It says whether a ws:// form of \
     it can pass. Under PODSSH_ECH=strict the line says that podssh takes no cleartext road, and no ws:// form; the \
     probes still run.";

pub(super) const DOCTOR_HTTP2: &str = "The line http2, in the section relay, after cleartext, says what the same host \
     offers the WebSocket over HTTP/2 (RFC 8441). It sends nothing but HTTP/2's preface, its SETTINGS and a PING: the \
     protocol that its TLS chose when podssh offered h2 then http/1.1. On h2, it says whether its SETTINGS offer \
     extended CONNECT, with its streams at once; then whether the sessions of a run share one connection to it, by \
     PODSSH_H2 (podssh relay serve offers it; the default relay's edge chooses h2 and offers no extended CONNECT). The \
     line is ok, a fact; ???? when the host was not reached; FAIL for a word of PODSSH_H2 that is not auto, yes or no. \
     The line http2 shape names the shape that a run sends. With --h2-shape WORD (default: PODSSH_H2_SHAPE), it \
     names the shape's SETTINGS and window, which podssh-ws's h2 road sends. It says that its PRIORITY frames and \
     padded DATA are recorded and not sent through h2 0.4. With no word, it says existing, with the same SETTINGS: \
     the forward road sends pod-ws's own. \
     A word of --h2-shape that is no shape is a usage error (64); one of PODSSH_H2_SHAPE is a configuration error \
     (78). \
     With --early-data 0rtt|1rtt|off (default: PODSSH_VLESS_EARLY_DATA), the \
     session of each VLESS server offers that early data, and its line names the first write. With \
     --trojan, the section trojan states Trojan's controls by name from trojan::capability(): a TCP stream is \
     carried, and UDP associate (command 0x03) is refused with why; it makes no connection. \
     With --forwarder, the section of the forwarders has the line for each wss:// one, whose road keeps the upgrade of \
     HTTP/1.1.";

pub(super) const DOCTOR_ECH: &str =
    "The line ech, in the section relay, after http2, says what Encrypted Client Hello \
     did for the same host. It reads the connection of its /health, with no connection of its own. It names the \
     choice of the run (PODSSH_ECH: auto by default, yes, no or strict) and whether the host publishes a list in its \
     HTTPS record. Then: the name went sealed, and whether with the retry configs that the server sent; or why its \
     hello named it: no list, or a read of the record that failed or that auto did not make (a reserved or a pinned \
     name). Or the server refused the sealed hello, or this run's own earlier hello failed and a plain one named \
     the host. The line \
     is ok, a fact, as a plain hello reaches the host as before; ???? when no connection to the host was made; FAIL \
     when PODSSH_ECH=strict sent no plain hello.";

pub(super) const DOCTOR_PROBE: &str = "--probe HOST[:PORT] checks this host, then what a prober sees of HOST, and \
     nothing else. It sends one request for / with no token, through HTTPS_PROXY. It prints the status, the headers \
     and the first line of the body. It prints the ALPN of the handshake and what ECH did. A box that ends TLS in \
     front of the host sees what the edge sees. It is no claim of invisibility. --probe with --hop, --stream or \
     --tier is a usage error (64).";

pub(super) const DOCTOR_STREAM: &str =
    "--stream URL checks this host, then what the path to URL does to a stream, and \
     nothing else, one connection at a time: URL is https://HOST[:PORT][/PATH] (TLS checked with doctor's trust) or \
     http://..., through HTTPS_PROXY as each road dials. The probes are under PATH, /v1/probe by default, where podssh \
     relay serve serves them, and a quick tunnel of podssh node --relay; go-httpbin serves the same paths under its \
     prefix /v1/probe. The section stream gives: stream server, the server's own limits, from limits.probe of its \
     /relays.json. What is met below them is then the path's (behind a quick tunnel's node, the node's: a body taken \
     whole, 32 KiB at most, and an answer quiet for 60 s ended); response, 5 bytes sent over 2 s, which come as they \
     are sent or at once after the last, held until the end; request body, 4 pieces of 1 KiB half a second apart, \
     which the server says came over 1.5 s or at once; body cap, bodies from 64 KiB, twice as big each time up to 8 \
     MiB or the server's own cap, until one does not pass. It gives the sizes between which the cap lies and the \
     status that refused it; quiet stream, a response whose second byte comes --stream-idle SECONDS after its first \
     (130 by default, 1 to 600), and when and how it ended. Each probe is bounded, and a line shows as its probe ends. A run that the path lets through takes about 3 minutes by default: the quiet stream alone holds 130 s, and --stream-idle shortens it. Where a size or a time is the documented default of a \
     product, the line says that it looks like it, never that it is. The defaults are nginx's client_max_body_size of \
     1 MiB and proxy_read_timeout of 60 s, and an AWS Application Load Balancer's 60 s. They are also Cloudflare's 125 \
     s, a Google Cloud load balancer's 30 s, and Heroku's 30 s. A path that holds a stream is ok: podssh works with \
     it; a server that cannot be reached is FAIL, and a probe that it does not serve ????. With --full, the same \
     section runs among the others at the relay that you named (--relay-host, PODSSH_RELAY or RelayHost). It does not \
     run with --quick, which wins: --quick --full runs the login to github.com and no stream probe. At the default \
     relay, which serves no probe, it holds a socket of its reverse road alone. The socket is for a pair made for the \
     check and stopped after it, and is held quiet after the relay's hello; an end before the hold is the path's, or \
     the relay's own drop of a node's socket. With --json, each probe's line has its numbers in samples: the times in \
     ms, the sizes in bytes, the status. For a server over TLS, the body cap and the quiet stream are kept in the \
     cache for the HTTP road to that host (HOST:PORT): its batches up are then half the first body that did not pass. \
     Its wait down is two thirds of the quiet end that the path made, never more than the road's own; a quiet end at \
     the server's own limit is not the path's, and is not kept.";

pub(super) const RELAY_PROBES: &str = "The relay also serves the probes of podssh doctor --stream, with no \
     token, as go-httpbin's /drip and /anything under /v1/probe: GET /v1/probe/drip?duration=S&numbytes=N \
     (&delay=S, &code=C) sends its N bytes, the first at once and the last after S seconds, 600 s and 64 KiB at \
     most; POST /v1/probe/anything reads a body of its Content-Length, 8 MiB at most (413 past it, 411 with none), \
     and drops it. It answers its length and the time, from the head, that each part of it came. At most 16 run \
     together (503 past them). /relays.json names their limits in limits.probe, and behind a node's quick tunnel \
     the node's own; and the HTTP road's own in limits.http.";

/// The row of FILES for what doctor --stream kept for the HTTP road (T-319).
pub(super) fn http_road_file() -> (Vec<String>, String) {
    use crate::http_road_path::{FILE, MAX_AGE, MOST};
    let text = format!(
        "What podssh doctor --stream measured of the path to each server over TLS, in the cache: by \
         HOST:PORT, the first body that did not pass, when a quiet answer ended, and when it was measured. It is \
         JSON with mode 0600, at most {MOST} servers, the oldest going first. The HTTP road to that host sizes \
         its batches and its waits by it for {days} days after the measurement; podssh ssh -v says so; with \
         none, the road's own sizes. It holds no secret; a record that does not read is none.",
        days = MAX_AGE.as_secs() / 86_400,
    );
    (vec![FILE.to_string()], text)
}

/// The notes of `podssh doctor`, with the parts above in their place: here
/// so that `notes.rs` stays short.
pub(super) const DOCTOR: &[&str] = &[
    "Each line is ok, FAIL or ????, the check, and what podssh found. ok: podssh can work with it; a \
     missing pty, listener, DNS or user database entry is ok, because podssh is made for them. FAIL: \
     something that podssh needs is broken. ????: the check could not run, and it does not fail the run.",
    "The checks cover this host, the egress and the relay. This host: the user database entry, and where host keys and \
     tokens can be written. They say whether PODSSH_CACHE_DIR chose the place or is none. They name each usual place \
     of the cache passed over as another user's (see FILES). Then /proc, a pty, and a socket bind that is closed at \
     once. Then the directories that can run programs, the terminal, and the sshd of a roost. The egress: the proxy \
     setting, TLS and the trust store, what the proxy allows, and the system resolver. Then the addresses of the \
     cache, and DNS over HTTPS with the form that answered; on github.com port 22 only the server's banner shows that \
     plain ssh can leave, as a proxy can take the CONNECT and carry nothing. The relay: each relay host, with where \
     its address came from: a pin, the system resolver, the cache or DNS over HTTPS; a token, a session to github.com \
     port 22 that must show the published host key of GitHub, and the clock.",
    super::notes_pair::DOCTOR_SSHD,
    super::notes_doctor::DOCTOR_AT_ONCE,
    super::notes_doctor::DOCTOR_QUICK,
    super::notes_doctor::DOCTOR_BURST,
    super::notes_doctor::DOCTOR_TIER,
    super::notes_doctor::DOCTOR_DIAGNOSIS,
    super::notes_doctor::DOCTOR_NAT,
    super::notes_doctor::DOCTOR_IPV6,
    super::notes_doctor::DOCTOR_REVERSE,
    super::notes_doctor::DOCTOR_EXIT,
    super::notes_doctor::DOCTOR_CLEARTEXT,
    super::notes_doctor::DOCTOR_HTTP2,
    super::notes_doctor::DOCTOR_ECH,
    super::notes_doctor::DOCTOR_PROBE,
    super::notes_doctor::DOCTOR_STREAM,
    super::notes_net::DOCTOR_NET,
    super::notes_policy::DOCTOR_LINE,
    "Each CONNECT, and the direct TCP check, is tried nine times over a second or more: its line gives the best time \
     (the path's floor), the median and the 95th percentile. It gives the jitter (the median change from one try to \
     the next), and the loss: the tries that timed out and those that broke counted apart. A refusal is an answer, not \
     a loss. A first try that timed out is not repeated, and no try starts that could end more than 10 s after the \
     first began.",
    "Through a proxy, the line IP CONNECT asks for an address, the first resolver of DNS over HTTPS. Then it asks for \
     TLS with that address, as each other road asks for a name; the line egress takes names the case: names and \
     addresses, names only (a road to an address, as --direct to one, cannot leave), addresses only, or neither. With \
     no proxy, the same line comes of the direct TCP check and of DNS over HTTPS, which reaches its resolvers by their \
     addresses.",
    "A forward session whose upgrade fails says which of three ways. One is an answer other than 101, with its status \
     and its text: the relay or a hop refused. One is a 101 whose Sec-WebSocket-Accept is not the one of the request's \
     key: something between answered in the relay's place. One is a valid 101 after which the connection ends with no \
     Close: something between drops the stream after the upgrade.",
    "podssh doctor connects to the relay hosts and, through the relay, to github.com. The report goes to \
     stdout; the exit codes are in EXIT STATUS. Its line UDP out says whether a node's quick tunnel takes \
     QUIC: with a proxy set it takes HTTP/2, as no proxy carries UDP, and nothing is sent. Its line edge \
     road says, with --full, which road over TCP reaches the edge, as the node tries them: port 7844 \
     directly or through the proxy, else, in a build with the feature warp and with a device of WARP kept, \
     inside WARP's tunnel; doctor registers no device, and keeps a new key of WARP's endpoint, read from \
     WARP's API, as a run of warp:// keeps it. With --full, the section relay has the line edge relay leg. It says \
     whether the relay opens port 7844 of the edge and the edge answers TLS inside it, and in what time. That \
     is the node's last road, for a host whose egress is TCP 80 and 443 alone; nothing is registered.",
    "With --full, the relay section adds login: podssh logs in to github.com through the relay as git, with an Ed25519 \
     key made for the check and never written, and GitHub refuses it. That shows that the handshake, the host key (the \
     one that forward identified) and the authentication path work. No pty is asked for: GitHub refuses the key before \
     a channel opens. With no proxy set, --full (not with --quick, which wins) also sends the node's probe of UDP to \
     the quick tunnel's edge, Cloudflare's. The probe is one QUIC packet that the edge answers with a Version \
     Negotiation, waited for 300 ms; when it is answered, a QUIC handshake with the edge, as the node's QUIC makes \
     one, closed at once with nothing registered: UDP out then says what answered, and in what time, or that the node \
     skips QUIC and takes HTTP/2. In a build with the feature tor, --full bootstraps Tor as a tor:// destination does, \
     and opens no stream. It goes through the proxy, its first hops on the ports of PODSSH_TOR_PORTS or the bridges of \
     PODSSH_TOR_BRIDGES, the network of PODSSH_TOR_NETWORK. The line tor says how long it took, through which bridges' \
     transports, or why it failed.",
    "With --forwarder, PODSSH_FORWARDER or Forwarder of the settings file, the section forwarders gives a line for \
     each forwarder, in order: the upgrade, then a session through it to github.com port 22. Its host key must be one \
     that GitHub publishes, as the relay's forward line asks; a forwarder that closes before GitHub's bytes says its \
     code and its reason. With none named, its line fallback says whether a run whose relay hosts all failed tries the \
     forwarders that podssh names (see podssh ssh); it asks none of them, so it is ???? (unknown in --json), never ok.",
    "With --shadowsocks FILE, the section shadowsocks gives a line for the first server of FILE. When the file starts \
     with a subscription, that is the subscription's first (its list fetched or kept, as a run takes it): the TCP \
     through HTTPS_PROXY when one is set, and the server's salt and first chunk with their time. Then the section \
     opens a session through it to github.com port 22, whose host key must be one that GitHub publishes. A server that \
     stays silent names the proxy as the likely cause when one carried the TCP, else the password or the method.",
    "With --via URL or PODSSH_VIA, the section via gives a line for that forward proxy over TLS: the proxy of \
     HTTPS_PROXY that carried the TCP to it, if one did. It gives the version of HTTP that it chose (HTTP/2 or \
     HTTP/1.1) and the time of its CONNECT. Then the section opens a session through it to github.com port 22, whose \
     host key must be one that GitHub publishes. A 407 says what the proxy asks for.",
    super::notes_vless::DOCTOR_VLESS,
    super::notes_hysteria::DOCTOR,
    super::notes_tuic::DOCTOR_TUIC,
    super::notes_turn::DOCTOR,
    super::notes_devtunnel::DOCTOR,
    super::notes_gsr::DOCTOR,
    super::notes_dns::DOCTOR,
    "With --json, the report is one JSON object on stdout when every check has run: schema (1), podssh, \
     os, arch, checks (each with section, check, status and detail; status is ok, FAIL or unknown), \
     counts (ok, fail, unknown) and diagnosis (each case after the counts; empty when none). A check tried \
     several times adds samples: tries, connected, best_ms, \
     median_ms, p95_ms and jitter_ms (null when no try connected), timed_out, broke, refused, and ms, the \
     time of each try that connected. The details are the text's, the exit code is the same, and nothing \
     is printed before the object.",
];

#[cfg(test)]
mod tests {
    /// T-705: both notes say that --quick wins over --full for the handshake and the stream probes.
    #[test]
    fn quick_and_stream_notes_name_the_other_flag() {
        assert!(super::DOCTOR_QUICK.contains("--quick --full makes no QUIC handshake"));
        assert!(super::DOCTOR_STREAM.contains("--quick, which wins"));
    }

    /// The row of FILES names the file that the road reads, and its bounds.
    #[test]
    fn the_file_of_the_road_s_measurements_is_named_with_its_bounds() {
        let (names, text) = super::http_road_file();
        assert_eq!(names, [crate::http_road_path::FILE]);
        assert!(text.contains("at most 32 servers") && text.contains("for 7 days"), "{text}");
        assert!(super::RELAY_PROBES.contains("limits.http"));
    }
}
