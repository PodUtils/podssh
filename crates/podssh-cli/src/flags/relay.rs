//! The flag rows of the verbs of the relay itself: `relay`, `proxy`,
//! `doctor` and `status`, each with the relay's settings that it reads.

use super::{row, FlagKind, FlagRow};

/// `relay`: the pairs of the reverse road (T-083). Each request has its
/// own bound, so there is no `--timeout` (T-058).
#[rustfmt::skip]
pub const RELAY_FLAGS: &[FlagRow] = &[
    row(None, "relay-host", Some("HOSTS"), FlagKind::Supported,
        "relay hosts, HOST[:PORT][,...]: status asks each, and pair, info and trace use the first; conform needs one HOST[:PORT] here (default: env PODSSH_RELAY, else the built-in relay and its pool)", None),
    row(None, "relay-addr", Some("HOST=IP"), FlagKind::Supported,
        "use IP for HOST instead of DNS, HOST=IP[,...]; also env PODSSH_RELAY_ADDR (for hosts with no DNS)", None),
    row(None, "ca-file", Some("FILE"), FlagKind::Supported,
        "trust only the CA certificates in FILE (default: env SSL_CERT_FILE, else system and built-in roots); with serve --acme, for the ACME directory, and with serve --mint keys:https://URL, for the list's server", None),
    row(None, "operator-file", Some("FILE"), FlagKind::Supported,
        "pair: write the operator's part of the pair to FILE, a new file that only its owner can read", None),
    // A connect token of one upgrade, on podssh's relay role (T-226).
    super::grant::RELAY_ONCE,
    // Pairing by a short code, in place of the operator's file (T-086).
    row(None, "code", None, FlagKind::Supported,
        "pair: give the operator's part by a short code, in place of --operator-file: the pair stored under NAME while it has 10 minutes left, else a new one, and the node's key; the code shows on this terminal alone, lives 10 minutes and is used once; the operator types it at podssh relay join NAME", None),
    row(None, "pair-mailbox", Some("URLS"), FlagKind::Supported,
        "pair --code and join: where the two ends meet, wss://HOST[:PORT]/PATH or ws://, by commas, in order, such as podssh relay serve's wss://HOST/v1/mailbox (default: env PODSSH_PAIR_MAILBOX, else magic-wormhole's public mailbox, then Least Authority's); no turns pairing by code off", None),
    row(None, "allow", Some("FILE"), FlagKind::Supported,
        "pair --code: add the operator's key to FILE, the allowlist that podssh node NAME takes with its own --allow, which the node reads again for each session", None),
    row(None, "client-key", Some("FILE"), FlagKind::Supported,
        "join: this operator's key file, whose key goes to the node's host (default: client.key in the cache)", None),
    // The stored pair renewed, on podssh's relay role (T-592).
    row(None, "renew", None, FlagKind::Supported,
        "pair: renew the pair stored under NAME at its relay, 72 h from now, its tokens the same, so that each operator's file holds; podssh relay serve renews; a relay that renews none is said so (69), with the next pair in the last 24 h as the way", None),
    // The owner's halt of a pair, on podssh's relay role (T-647).
    row(None, "reason", Some("TEXT"), FlagKind::Supported,
        "halt: the words that each operator of the halted pair hears in the relay's refusal, and that relay status shows: one line of 200 bytes at most", None),
    row(None, "pair-file", Some("FILE"), FlagKind::Supported,
        "status: the pair in FILE, or its operator's part, as pair --operator-file writes it, not the one stored under NAME; NAME, when given, is the label shown", None),
    row(None, "document", Some("FILE"), FlagKind::Supported,
        "spec: check FILE, a copy of the relay's document, and read nothing from the network", None),
    row(None, "json", None, FlagKind::Supported,
        "status, info, trace, rank and conform: the answer as one JSON object on stdout, when the run ends; for a pair, its label, online, sessions, expires, seconds_left and halted, with halt_reason where its owner gave one", None),
    // The rank of the relay hosts, measured from this host (T-606).
    row(None, "rounds", Some("N"), FlagKind::Supported,
        "rank: probe each host N times, 1 to 20 (default 3), in a new random order each round", None),
    row(None, "count", Some("N"), FlagKind::Supported,
        "rank: the WebSocket pings of each probe, 1 to 20 (default 5)", None),
    row(None, "target", Some("HOST:PORT"), FlagKind::Supported,
        "rank: the target of each probe's session, which the relay dials (default github.com:22, never a destination of yours that would count the probes); conform: a target for the checks of a session that the relay dials, best an echo server of yours", None),
    // The reverse road's checks of conform, on a pair that it ends (T-713).
    row(None, "reverse", None, FlagKind::Supported,
        "conform: check the reverse road too, on a pair that the check makes, uses and stops at its end, also after a failure", None),
    row(None, "cached", None, FlagKind::Supported,
        "rank: print the rank kept in the cache of --target (else github.com:22, else the newest), its age and whether it holds for this egress; connects nowhere", None),
    row(None, "forget", None, FlagKind::Supported,
        "rank: remove the rank kept in the cache, of each target; connects nowhere", None),
    row(None, "listen", Some("ADDR:PORT"), FlagKind::Supported,
        "serve: serve the relay's forward and reverse roads on ADDR:PORT, a listener that you ask for (127.0.0.1:0 takes a free port); ADDR is an address of this host, localhost is 127.0.0.1, and another name is refused (64); PODSSH_LISTEN=no refuses it", None),
    row(None, "cert", Some("FILE"), FlagKind::Supported,
        "serve: the certificate chain that the relay presents, in PEM, read again on SIGHUP or when it changes", None),
    row(None, "key", Some("FILE"), FlagKind::Supported,
        "serve: the certificate's P-256 key, in PEM (EC PRIVATE KEY or PRIVATE KEY), in a file that only its owner should read; a key that others may read is named, with its mode, as the role starts; read again with --cert", None),
    row(None, "acme", Some("NAME"), FlagKind::Supported,
        "serve: a certificate for NAME from an ACME CA (Let's Encrypt by default), in place of --cert and --key: proven by TLS-ALPN-01 on the listener, which the CA reaches at NAME on port 443, kept in the cache and renewed in the role; repeatable: one certificate for each NAME, and a handshake gets the certificate of the name that it asks for (the first NAME for another name)", None),
    row(None, "acme-directory", Some("URL"), FlagKind::Supported,
        "serve --acme: the https:// URL of the CA's ACME directory (default: Let's Encrypt's, https://acme-v02.api.letsencrypt.org/directory)", None),
    row(None, "port-file", Some("FILE"), FlagKind::Supported,
        "serve: write the port that it listens on to FILE, for --listen ADDR:0", None),
    row(None, "mint", Some("WHO"), FlagKind::Supported,
        "serve: who may mint a token at /v1/mint and make a pair at /v1/pair: anyone; keys:FILE, the keys of FILE (the format of podssh node --allow), each by its signature of the relay's challenge; FILE is a file read again for each request, or an https:// URL whose list is fetched again each --list-ttl; net, the members of the net that this host holds, by the same signature, as its policy lets them reach relay:*; net,keys:FILE, both; or nobody (the default: 503, and tokens are given another way)", None),
    row(None, "allow-private", None, FlagKind::Supported,
        "serve: dial private, loopback and other non-public addresses too (by default only public targets, as the default relay)", None),
    // The private targets of a list, between the two (T-635).
    row(None, "routes", Some("RANGES"), FlagKind::Supported,
        "serve: dial the private ranges RANGES too, ADDR/BITS or one address, separated by commas, as podssh node --exit --routes reads them: a target whose each address is public or inside one; another is refused in the words of a target that is not public; not with --allow-private", None),
    row(None, "keepalive", Some("SECONDS"), FlagKind::Supported,
        "serve: send each client an empty frame every SECONDS, 1 to 3600 (default 25)", None),
    // The contract's limits, which the operator may move (T-704).
    row(None, "idle", Some("SECONDS"), FlagKind::Supported,
        "serve: end a connection (one link) after SECONDS with no payload either way, 1 to 86400 (default 86400, the default relay's); a session of the resumable layer resumes on a new link, so it lives on; published in /relays.json as idle_timeout_ms. A value above the default moves this role's cut only: a client keeps its own lower budget", None),
    row(None, "session-hours", Some("HOURS"), FlagKind::Supported,
        "serve: end a session after HOURS, 1 to 168 (default 168); published as max_session_ms. Above the default, a client still stops at its own budget", None),
    row(None, "max-session-mib", Some("MIB"), FlagKind::Supported,
        "serve: end a session after MIB of payload, both ways together, 1 to 4096, or unlimited for no cap (the default; 64 with --quota); published as max_session_bytes (unlimited as 18446744073709551615). A client that names this role (--relay-host, PODSSH_RELAY) takes a cap above the default, less 4 MiB, and none for unlimited; one of the default relay's keeps its own 64 MiB", None),
    row(None, "connect", Some("SECONDS"), FlagKind::Supported,
        "serve: wait SECONDS for the dial of a target before the upgrade, 1 to 120 (default 30); published as connect_timeout_ms", None),
    // The listener's open connections (T-748).
    row(None, "max-connections-per-address", Some("N"), FlagKind::Supported,
        "serve: keep at most N connections open from one address (an IPv4 address, or the /64 of an IPv6 one), 0 for no cap (default 256); one more is closed before TLS and said once a minute; a peer on the loopback, a proxy in front, counts in all alone; published as max_connections_per_address", None),
    row(None, "max-connections", Some("N"), FlagKind::Supported,
        "serve: keep at most N connections open in all, 0 for no cap (the default); published as max_connections", None),
    row(None, "pairs", Some("FILE"), FlagKind::Supported,
        "serve: keep the pairs of the reverse road in FILE, of mode 0600; this way, they outlive a restart (the digests of their tokens, never a token)", None),
    // What each key carried, and its budget for a day (T-636).
    row(None, "quota", Some("MIB"), FlagKind::Supported,
        "serve --mint keys:FILE or net: each key's budget for a day (UTC), in MiB, both ways together, from 1 to 16777216: each session of the forward road is charged to its token's key at its end; once the key spent it, a session gets 403 before its target is dialed, until the next day", None),
    row(None, "usage", Some("FILE"), FlagKind::Supported,
        "serve --mint keys:FILE or net: keep each key's totals of the day and the day before in FILE, of mode 0600; it is written each 2 s while a count moved, so that they outlive a restart; SIGHUP says them on stderr", None),
    // A list of keys at a URL, and its copy's life (T-646).
    row(None, "list-ttl", Some("SECONDS"), FlagKind::Supported,
        "serve --mint keys:https://URL: fetch the list again each SECONDS, 1 to 86400 (default 300), through the host's proxy with the trust of --ca-file; a fetch that fails leaves the copy to age", None),
    row(None, "list-stale", Some("SECONDS"), FlagKind::Supported,
        "serve --mint keys:https://URL: read the copy for SECONDS more past its --list-ttl while its server fails, 0 to 604800 (default 3600); past that, no key mints until a fetch works", None),
    // The cleartext road beside TLS on the listener (T-326).
    row(None, "cleartext", Some("WORD"), FlagKind::Supported,
        "serve: yes (the default) or no: on the listener, a request whose first byte begins no TLS handshake gets the cleartext road, for a client whose proxy cuts TLS: /health, a token of one session (POST /v1/mint?once=1, as --mint says) and /connect/ with it, which its upgrade spends; each other request there is refused (403)", None),
    // An SSH client of the listener, to the owner's sshd (T-644).
    row(None, "sshd", Some("ADDR:PORT"), FlagKind::Supported,
        "serve: send each connection of the listener whose first four bytes are SSH- (an SSH client's version line) to the sshd at ADDR:PORT; ADDR is an address, not a name; its bytes go untouched, so that one port serves the relay and a shell: a shell for each client that reaches the port, behind that sshd's own authentication; each other start goes to TLS or the cleartext road, as before; refused with --cover (64), which an SSH client of the port would name", None),
    // The PROXY header of the owner's TCP balancer (T-807).
    row(None, "proxy-protocol", Some("RANGES"), FlagKind::Supported,
        "serve: the TCP balancers of the owner (haproxy's send-proxy, nginx's proxy_protocol), as ADDR/BITS or addresses, separated by commas. A connection from one of them must begin with a PROXY header of version 1 or 2. Its source is then the client for the brake, the slots and the log. A connection from a balancer without the header is closed. So is one from any other address that begins with a header, since anyone can write one", None),
    // A name published to a pair's node, by its ClientHello (T-649).
    row(None, "publish", Some("NAME=PAIR"), FlagKind::Supported,
        "serve: send each TLS connection whose ClientHello names NAME, a DNS name, to the node of PAIR; PAIR is a pair of this relay (its name p-..., which the pair's file holds); the connection goes before any handshake, with its bytes untouched; this way, the node's own TLS answers it with its own certificate (podssh node --publish-tls); repeatable; the relay reads the name, never the bytes; a CA's validation of NAME (acme-tls/1) goes to the node too; NAME is never the name of --acme", None),
    // A static site for the role's own name (T-764, #225).
    row(None, "cover", Some("DIR"), FlagKind::Supported,
        "serve: answer the role's own TLS name as a static site from DIR: index.html, the assets, robots.txt, the site's own 404 and a Server header (--cover-server), for each request that is not the contract's; an unknown name, and /health, /trace, /llms-full.txt, /relays.json and /v1/probe/* with it, get the site's 404, which the socket of --control-socket keeps instead; an authenticated client (a token at POST /v1/delegate) gets a temporary credential of the same chain and name; a wildcard leaf is refused at the start, in both modes, and each name of a multi-name leaf is named by --cover-name; no RFC 9345 delegation and no TLS-level delegation", None),
    row(None, "cover-server", Some("VALUE"), FlagKind::Supported,
        "serve --cover: the Server header of the site, 64 visible bytes that name no project (default: nginx)", None),
    row(None, "cover-name", Some("NAME"), FlagKind::Supported,
        "serve --cover: a name of the certificate that the role terminates itself and answers with the cover site, while --publish names forward to their pair's node; repeatable; the first is the role's name; each must be a name of the certificate and none may be a --publish name; a name not named here gets the site's 404", None),
    row(None, "cover-script", Some("FILE"), FlagKind::Supported,
        "serve --cover: the cover script of the role, a TOML measurement with its date, cover_version, record_size, timing and split policy; a missing script, or one with no date or no cover version, is a refusal at the start (78); loaded and checked at the start, and its replay is what the tests read; the tunnel's records are not shaped by it yet, which the record layer's own work covers", None),
    row(None, "cover-issuer-key", Some("FILE"), FlagKind::Supported,
        "serve --cover: the operator's Ed25519 secret that signs each cover credential, 64 hexadecimal digits of its 32-byte seed in FILE; the public half is pinned for the role and each upgrade is checked against it; an application-layer credential, not an RFC 9345 or TLS-level delegation; with neither this nor --cover-issuer-public, a key is made for this process, so a restart refuses the credentials of the one before; a FILE that is no regular file, such as a FIFO, or past 64 KiB stops the start (78)", None),
    row(None, "cover-issuer-public", Some("HEX"), FlagKind::Supported,
        "serve --cover: the hexadecimal Ed25519 public key that the role pins, for an operator who holds the secret elsewhere: each cover credential is checked against it, and none is issued here (POST /v1/delegate answers 503); with --cover-issuer-key it must be that key's public half, else the start is refused", None),
    row(None, "control-socket", Some("PATH"), FlagKind::Supported,
        "serve --cover: the Unix socket, of mode 0600, that serves /health, /trace, /llms-full.txt, /relays.json and /v1/probe/* while the public listener answers the site; required with --cover; a path that exists already is refused. A socket's address holds 103 bytes on macOS and the BSDs, 107 on Linux. A longer path is bound through a short way to it (/proc/self/fd, else a link under /tmp or /var/tmp), which the first line says. A path that no short way serves is refused (78)", None),
    // DERP over a WebSocket for the node keys of a file (T-106).
    row(None, "derp-keys", Some("FILE"), FlagKind::Supported,
        "serve: serve DERP at /derp, over a WebSocket of the subprotocol derp, as Tailscale's derper does; for the node keys in FILE, one a line (nodekey:HEX, as the status of tailscale and of podssh's ts_echo example write them; # starts a comment), read again at each login; a node key that is not in it is closed with 1008 not authorized, as the operator's relay closes it; this way, podssh ts --ts-mode relay --ts-relay HOST:PORT pins this relay. The packets are WireGuard's, sealed end to end: the relay sees keys, sizes and times", None),
    // iroh's relay protocol and DERP as a net's meeting point (T-720).
    row(None, "relay-roads", Some("WORDS"), FlagKind::Supported,
        "serve: also be the meeting point of a net on this listener. WORDS is iroh, derp, or iroh,derp. iroh serves iroh's relay protocol at /relay, with /ping. derp serves DERP at /derp for the node keys of --derp-keys; with no such file and --mint anyone, for each key. Each serves /generate_204. /relays.json names each as meet", None),
    // The signed list of deployments of /relays.json (T-346).
    row(None, "deployment", Some("NAME=HOSTS"), FlagKind::Supported,
        "serve: a deployment that /relays.json names in its signed list, NAME=HOST[:PORT][,HOST[:PORT]...], repeatable, in order; a client that trusts the list's key (PODSSH_RELAY_KEYS, RelayKeys, a member of its net with the role relay) tries those hosts after its default list; each with a token of its own", None),
    row(None, "list-key", Some("FILE"), FlagKind::Supported,
        "serve --deployment: the Ed25519 key that signs the list, in a private file, made when it is missing (default: relay-list.key in the cache); the first line names its fingerprint", None),
    // The resumable sessions of the forward road (T-173).
    row(None, "resume-deadline", Some("TIME"), FlagKind::Supported,
        "serve: keep a session of /v1/layer/ whose link is lost for TIME, and tell its client so: 90s, 30m, 8h or 3d, from 1 minute to 72 h (default 10m)", None),
    row(None, "resume-budget", Some("MIB"), FlagKind::Supported,
        "serve: the replay buffers of the sessions of /v1/layer/ in all, in MiB, 4 for each session: from 4 to 16384 (default 256, 64 sessions), or 0 for none, which offers no such road; a new session past it is refused in its handshake, and podssh's client takes /connect/ instead", None),
    row(None, "resume-host", Some("HOST[:PORT]"), FlagKind::Supported,
        "serve: the name of this process alone, which its certificate holds, where several processes serve one name: /relays.json names it as forward.host; podssh's client sends each link of a session of /v1/layer/ to it; this way, each resume reaches the process that holds the session (a host of the name's deployment)", None),
    // HTTP/2 with extended CONNECT on the listener (T-321).
    row(None, "http2", Some("WORD"), FlagKind::Supported,
        "serve: yes (the default) or no: offer h2 by ALPN before http/1.1, with extended CONNECT (RFC 8441); this way, the sessions of a client's process are streams of one connection, each upgrade a CONNECT answered 200; each other request answers there too, whole, but the HTTP road's and the probes', which are asked for again over HTTP/1.1; no offers http/1.1 alone, as before", None),
    // QUIC on the listener's port of UDP (T-667).
    row(None, "quic", Some("WORD"), FlagKind::Supported,
        "serve: yes or no (the default): serve QUIC too, on UDP at the address and port of --listen, a second socket that you ask for; with TLS 1.3, the listener's certificate and the ALPN podssh-relay/1; each stream one connection of HTTP/1.1 to the same routes; /relays.json offers it as forward.quic, and podssh's client races it before TCP (PODSSH_QUIC)", None),
    // The roads of a deployment's middleware (T-1133).
    row(None, "token-secret", Some("SCOPE=FILE"), FlagKind::Supported,
        "serve: make and take the tokens of SCOPE (forward or iroh) under the secret in FILE, a deployment's MINT_SECRET, as its Worker does. A token is ephm1.EXPIRY.SCOPE.MAC, MAC the hexadecimal HMAC-SHA256 of ephm-token-v1, EXPIRY and SCOPE, one a line. This way, a token of that Worker works here, and one of here works there. Repeatable, once for each scope. FILE is read once, at most 4096 bytes, and one line end after the secret is cut. A FILE that is no regular file, such as a FIFO, stops the start (78). With no flag for a scope, the file of PODSSH_TOKEN_SECRET_FORWARD or PODSSH_TOKEN_SECRET_IROH serves. With iroh, iroh's relay at /relay asks each client for a live token of iroh. A client sends it as Authorization: Bearer TOKEN or ?token=TOKEN. POST /v1/mint at a name with the label iroh mints one. With no such flag, the secret is one of this run, and iroh's relay asks for no token", None),
    row(None, "derp-keys-url", Some("URL"), FlagKind::Supported,
        "serve: fetch the node keys that DERP admits from the https:// URL, in the format of --derp-keys. It asks each 60 s, through the proxy of this host, with the bearer token of --derp-keys-token. Each answer is written whole to the file of --derp-keys, which a restart reads. DERP admits nobody until the first answer is written, and a copy older than 30 days admits nobody. The lines name the URL's host alone", None),
    row(None, "derp-keys-token", Some("FILE"), FlagKind::Supported,
        "serve --derp-keys-url: the bearer token of the URL, the first line of FILE, read again for each fetch and never shown (default: the file of PODSSH_DERP_KEYS_TOKEN); a FILE that is no regular file, such as a FIFO, or past 64 KiB stops the start (78)", None),
    row(None, "fallback", Some("ROAD=URL"), FlagKind::Supported,
        "serve: the deployment's own host of ROAD (forward, derp or iroh), an https:// URL whose origin alone is kept. The documents of a name of that road name it as the full guide and the fallback. A name of DERP has the label ts, one of iroh's relay the label iroh. For DERP it is also the place of admission and of the DERP map. Repeatable, once for each road. DERP's default is the origin of --derp-keys-url", None),
    row(None, "stun", Some("ADDR:PORT"), FlagKind::Supported,
        "serve: answer STUN Binding requests on UDP at ADDR:PORT (3478 for the STUNPort of a DERP server), a socket that you ask for: each request gets its source address in XOR-MAPPED-ADDRESS, and any other datagram gets no answer; /health names it as roads.stun", None),
    row(None, "iroh-qad", Some("ADDR:PORT"), FlagKind::Supported,
        "serve: serve iroh's QUIC address discovery on UDP at ADDR:PORT (7842, iroh's port), a socket that you ask for: iroh-relay's own QUIC server, with the listener's certificate; /health names it as roads.qad; needs a build with the iroh road", None),
    row(None, "http-listen", Some("ADDR:PORT"), FlagKind::Supported,
        "serve: also listen for cleartext HTTP on ADDR:PORT (80 most often), a listener that you ask for. /generate_204 answers the probe of a captive portal of Tailscale and iroh, with its challenge. Each other request goes to the same name and path over HTTPS (308). No route of the relay answers there", None),
    row(None, "print-unit", None, FlagKind::Supported,
        "serve: print the system unit of systemd that runs this command line, on stdout, and serve nothing. It runs as an account of the service alone (DynamicUser), with its state in /var/lib/podssh-relay as podssh's cache. It keeps the bind of a port under 1024 alone, and bounds its memory for a host of 1 GB. Each file of --token-secret and --derp-keys-token is a credential of systemd (LoadCredential), whose path the role reads in its variable. Give each such FILE by its absolute path", None),
];

/// `--cover-credential`: the delegated credential of a cover relay on the
/// live connection (T-765).
pub const COVER_CREDENTIAL: FlagRow = row(
    None,
    "cover-credential",
    None,
    FlagKind::Supported,
    "ask the relay for a cover name's application-layer credential after the TLS handshake, check it, and \
     upgrade on that connection. It checks the issuer, chain, window, subject key and exporter. Off by default, \
     and refused with --h2-shape because that road has no credential step",
    None,
);

/// **`proxy`.** It is **not an SSH client** (`podssh man proxy`), so not an alias of `ssh`,
/// and behaves differently, so it gets its own flag list rather than sharing
/// `ssh`'s. Sharing them is exactly how the nested-SSH mistake (an SSH client
/// as OpenSSH's ProxyCommand) gets invited.
#[rustfmt::skip]
pub const PROXY_FLAGS: &[FlagRow] = &[
    row(None, "stdin-stdout", None, FlagKind::Supported,
        "a byte pipe on stdin/stdout; not an SSH client", None),
    row(None, "relay-host", Some("HOSTS"), FlagKind::Supported,
        "relay hosts to try in order, HOST[:PORT][,...] (default: env PODSSH_RELAY, else the built-in relay and its pool)", None),
    row(None, "relay-failover", Some("MODE"), FlagKind::Supported,
        "how the relay hosts are tried: staggered (the next starts after 2 s or a failure; the default), parallel or serial; also env PODSSH_RELAY_FAILOVER", None),
    row(None, "relay-addr", Some("HOST=IP"), FlagKind::Supported,
        "use IP for HOST instead of DNS, HOST=IP[,...]; also env PODSSH_RELAY_ADDR (for hosts with no DNS)", None),
    row(None, "ca-file", Some("FILE"), FlagKind::Supported,
        "trust only the CA certificates in FILE (default: env SSL_CERT_FILE, else system and built-in roots)", None),
    super::forwarder::PROXY_FORWARDER,
    super::shadowsocks::PROXY_SHADOWSOCKS,
    super::vless::PROXY_VLESS,
    super::vless::EARLY_DATA,
    super::vless::H2_SHAPE,
    COVER_CREDENTIAL,
    super::vless::PROXY_TROJAN,
    super::vless::PROXY_HYSTERIA,
    super::vless::PROXY_TUIC,
    super::via::VIA, super::via::VIA_AUTH_FILE, super::via::WSTUNNEL, super::via::WSTUNNEL_SECRET_FILE,
    super::via::CHISEL, super::via::CHISEL_AUTH_FILE, super::via::TURN, super::via::TURN_AUTH_FILE,
    // The exit of the net (T-431).
    super::node::PROXY_EXIT, super::node::PROXY_CLIENT_KEY,
    // The warning before the relay's idle cut (T-463).
    super::idle::PROXY_IDLE_WARN,
    // A node by its name, as operator reaches it (T-587).
    super::node::PROXY_PAIR_FILE, super::node::PROXY_NODE_KEY, super::node::PROXY_NO_E2E,
    super::node::PROXY_DEADLINE, super::node::PROXY_NO_RESUME,
    super::node::HOLD_STDIN,
    // A grant used once, as operator takes it (T-226), or a bearer (T-834).
    super::grant::PROXY_GRANT, super::grant::PROXY_BEARER,
    // A node at the other end of a stream, as operator reaches it (T-595).
    super::operator::PROXY_CARRIER,
    // The bound on the open of each road (T-589), by either name (T-613).
    super::operator::PROXY_CONNECT_TIMEOUT, super::operator::TIMEOUT,
];

/// `doctor` checks the relay path `ssh` and `proxy` would take, so it takes
/// their relay settings.
#[rustfmt::skip]
pub const DOCTOR_FLAGS: &[FlagRow] = &[
    row(None, "relay-host", Some("HOSTS"), FlagKind::Supported,
        "relay hosts to check, HOST[:PORT][,...] (default: env PODSSH_RELAY, else the built-in relay and its pool)", None),
    row(None, "relay-failover", Some("MODE"), FlagKind::Supported,
        "how the relay hosts are tried: staggered (the next starts after 2 s or a failure; the default), parallel or serial; also env PODSSH_RELAY_FAILOVER", None),
    row(None, "relay-addr", Some("HOST=IP"), FlagKind::Supported,
        "use IP for HOST instead of DNS, HOST=IP[,...]; also env PODSSH_RELAY_ADDR (for hosts with no DNS)", None),
    row(None, "ca-file", Some("FILE"), FlagKind::Supported,
        "trust only the CA certificates in FILE (default: env SSL_CERT_FILE, else system and built-in roots)", None),
    // The delegated credential of a cover relay (T-766).
    row(None, "cover", Some("NAME"), FlagKind::Supported,
        "check the delegated credential of a cover relay's NAME in place of the relay's own checks. A token at POST \
         /v1/delegate is answered with the chain, issuer, window, subject key and TLS exporter. Another issuer, a \
         lapsed window and another exporter are each refused by name; /health and the documents are off the public \
         listener under a cover", None),
    row(None, "json", None, FlagKind::Supported,
        "write the report as one JSON object on stdout, when every check has run", None),
    row(None, "full", None, FlagKind::Supported,
        "also log in to github.com through the relay with a key made for the check, which GitHub refuses; and, with no \
         proxy set, make a QUIC handshake with the quick tunnel's edge; with --quick, which wins, the handshake and the stream \
         probes do not run", None),
    // What a prober sees of a relay host (T-1175).
    row(None, "probe", Some("HOST[:PORT]"), FlagKind::Supported,
        "check only this host and what a prober sees of HOST (port 443 by default): one request for / with no token, \
         through HTTPS_PROXY, and the status, the headers, the first line of the body, the ALPN and what ECH did; a \
         box that ends TLS in front of the host sees what the edge sees, and this is no claim of invisibility", None),
    row(None, "hop", Some("[USER@]HOST[:PORT]"), FlagKind::Supported,
        "check only this host and a first hop of -J as --direct reaches it: the connection through HTTPS_PROXY with the \
         server's banner, its host key, and the methods that it offers to a key made for the check; a host that a dial \
         cannot take is refused before any probe", None),
    // The hop's algorithms judged by a policy (T-838).
    super::policy::DOCTOR_POLICY,
    // The time of a run (T-511): fewer sections, or fewer at once.
    row(None, "quick", None, FlagKind::Supported,
        "check this host, the egress and the relay alone, with the roads that the run names (--forwarder, \
         --shadowsocks, --via, --vless); a line names the sections that it left out; it leaves out what --full adds besides the login to \
         github.com: the QUIC handshake and the stream probes", None),
    // What this host allows, as one verdict (T-706).
    row(None, "tier", None, FlagKind::Supported,
        "check this host alone and give one verdict of its capabilities: identity (a user name, the capability to bind a low port); exec (a directory that runs a program); terminal (a pty); state (a directory that keeps files); and resolver (how names resolve); each ok, closed or ????; and for each closed one the features that it closes; reads the capability sets and drops nothing; connects nowhere but for one lookup of the relay's name; refused with --hop, --policy, --dns-zone or --dns-server", None),
    row(None, "jobs", Some("N"), FlagKind::Supported,
        "run at most N sections at once, 1 to 64, in the order of the report (default: each at once; also DoctorJobs \
         of the settings file); --jobs 1 runs one after another", None),
    // What the path does to a stream (T-325).
    row(None, "stream", Some("URL"), FlagKind::Supported,
        "check this host and what the path to URL does to a stream, alone: whether a response and a request's body \
         pass as they come, the largest body that passes, and how long a quiet stream lives; URL is \
         https://HOST[:PORT][/PATH] or http://..., a server of podssh relay serve, the quick tunnel of podssh node \
         --relay, or go-httpbin; its probes under PATH (default /v1/probe)", None),
    row(None, "stream-idle", Some("SECONDS"), FlagKind::Supported,
        "how long the probe of a quiet stream holds it, 1 to 600 (default 130), with --stream; or with --full, which \
         probes a stream at the relay that you named, or a quiet socket at the default relay", None),
    super::forwarder::DOCTOR_FORWARDER,
    super::shadowsocks::DOCTOR_SHADOWSOCKS,
    super::vless::DOCTOR_VLESS,
    super::vless::EARLY_DATA,
    super::vless::H2_SHAPE,
    super::vless::DOCTOR_TROJAN,
    super::vless::DOCTOR_HYSTERIA,
    super::vless::DOCTOR_TUIC,
    // A resolver's TXT query for a zone of the user's own (T-875).
    super::dns::DOCTOR_DNS_ZONE, super::dns::DOCTOR_DNS_SERVER,
    super::via::DOCTOR_VIA, super::via::VIA_AUTH_FILE, super::via::DOCTOR_TURN, super::via::TURN_AUTH_FILE,
    // The Dev Tunnels road (T-755).
    row(None, "devtunnel", Some("TUNNEL"), FlagKind::Supported,
        "also check TUNNEL[:PORT] of Microsoft Dev Tunnels (a name, or ID.CLUSTER; port 22 by default) with the \
         token of PODSSH_DEVTUNNEL_TOKEN_FILE, the access token of PODSSH_DEVTUNNEL_ACCESS_FILE, or none: the management API, the relay's WebSocket, its SSH and a channel to \
         the port, whose first bytes it reads; a failure names its stage; in a build with the feature devtunnel", None),
    // The exit of the net, and one session from it (T-458).
    row(None, "exit", Some("NAME"), FlagKind::Supported,
        "also check the exit NAME of your net: what the net held says of it and of this client, the pair kept under \
         NAME; and one session from it to --exit-target, with the node's verdict and whose a refusal is; NAME auto: \
         the exit whose route of the net holds --exit-target's address", None),
    row(None, "exit-target", Some("HOST:PORT"), FlagKind::Supported,
        "the target of the session from --exit NAME (default github.com:22, identified by its published host key)", None),
    row(None, "client-key", Some("FILE"), FlagKind::Supported,
        "the key of this client for --exit NAME (default: client.key in the cache, as podssh proxy --exit takes it)", None),
];

/// `status`: the relay settings that it reports, as `doctor` takes them.
#[rustfmt::skip]
pub const STATUS_FLAGS: &[FlagRow] = &[
    row(None, "relay-host", Some("HOSTS"), FlagKind::Supported,
        "relay hosts to report, HOST[:PORT][,...] (default: env PODSSH_RELAY, else the built-in relay and its pool)", None),
    row(None, "relay-addr", Some("HOST=IP"), FlagKind::Supported,
        "use IP for HOST instead of DNS, HOST=IP[,...]; also env PODSSH_RELAY_ADDR (for hosts with no DNS)", None),
    // The members of the net, as `tailscale status` lists a tailnet (T-435).
    row(None, "net", None, FlagKind::Supported,
        "also each member of the net held: its roles, key, tickets and routes, and the road that last reached it \
         from this host, or the race that last found none", None),
    // For a fleet tool that fills an allowlist: public halves only, none made.
    row(None, "keys", None, FlagKind::Supported,
        "also the public part of each key that podssh keeps on this host: the client's, each node's, each ACME \
         account, the WARP device, and the net's owner; never a private byte", None),
];
