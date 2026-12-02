# Carriers without the operator's relay

Since Q65 (2026-11-02, [decisions.md](decisions.md)), podssh may try the
services of Q65 when its user did not ask: Least Authority's
magic-wormhole transit relay, the public magic-wormhole mailboxes, Piping
Server (`ppng.io`) and the Wisp demo server, and each other public service
that fits, once its terms and limits are read and written on this page.

On 2026-10-31 two studies read the documents, the terms and the source code
of services that could carry podssh's bytes where the operator's relay
cannot: one for the forward road (a client to a public SSH server,
[relay.md](relay.md)), and one for the reverse road (a client to a podssh
node, [reverse.md](reverse.md)). They read and did not measure: no carrier
on this page was run against podssh. Each fact is read in a source of the
last section, unless it says Inferred. The forward study puts each carrier
in one of three classes: **A**, the provider's own network goes to the
target; **B**, the provider tunnels to a host that the user controls, and
that host goes to the target; **C**, the user deploys a relay.

## The forward road

No well-known provider offers a documented service, with no account, that
carries any TCP target over a WebSocket. The audit of the same day found
that each road of the release binaries but `--direct` depends on Cloudflare
and on one domain (T-346). The relay is a Cloudflare Worker, whose egress
prefers a binding of Workers VPC through Cloudflare Gateway
(`crates/podssh-probe/tests/spec/relay-spec-2026-10-03-r2.txt`). Since Q63
(2026-11-02) the relay is also a role of podssh itself, which a user runs
on a host of their own (T-169; [mesh.md](mesh.md)).

The candidates, ranked:

1. **Cloudflare Tunnel to the user's own jump host** (`cf://`, T-264;
   class B).
   - Who, and the account: Cloudflare and the user. A named tunnel needs a
     Cloudflare account with a domain on Cloudflare [F20]; a quick tunnel
     needs none (T-300).
   - Through a proxy: the WebSocket that `cloudflared access tcp` opens
     passes a CONNECT proxy. A proxy that re-terminates TLS passes it when
     podssh trusts the proxy's CA and the proxy passes the upgrade
     (Inferred). A proxy that refuses the upgrade stops it.
   - Use and limits: SSH through a tunnel is a documented use [F20]. A
     quick tunnel is for testing, with no uptime guarantee
     ([design.md](design.md), section 2).
   - Rust and C: built, pure Rust.
   - Effort: S. `-J cf://HOST` is refused today; T-347 makes a `cf://` host
     the first hop of a jump chain, so that the next hop runs in its
     `direct-tcpip` channel. With no account:
     `podssh node NAME --sshd --quick-tunnel` on a host whose egress is open.
   - Risks: the user needs such a host, and a quick tunnel's name changes
     at each run.
2. **GCP IAP TCP forwarding** (class B).
   - Who, and the account: Google; an account, a project, and a VM as the
     jump host.
   - Through a proxy: `wss://tunnel.cloudproxy.app/v4/connect` with a
     Bearer token and the subprotocol `relay.tunnel.cloudproxy.app`; data
     in frames of 16 KiB at most, with acknowledgements [F21] [F22]. It
     passes a CONNECT proxy, and a proxy that re-terminates TLS where that
     proxy passes a WebSocket (Inferred). A refused upgrade stops it.
   - Limits: "not intended for bulk transfer", and a cut after an hour with
     no traffic [F21].
   - Rust and C: the framing is small; its RS256 token is signed with
     aws-lc-rs in the binary, as podssh signs RSA.
   - Effort: M. Risks: a cloud credential that lives long, in a file, and
     the cost of the VM. T-351, after Q51.
3. **AWS EC2 Instance Connect Endpoint, and Session Manager** (class B).
   - Who, and the account: Amazon; an account, a VPC and an instance.
   - Through a proxy: EICE is a presigned SigV4 `wss://` URL, valid for
     60 s, then raw binary frames, and AWS's client honours `HTTPS_PROXY`
     [F24]. Session Manager has a message format of its own [F25b], and
     forwards to a remote host with no SSH hop [F25].
   - Limits: EICE gives an hour to each connection, and 20 at once [F23];
     Session Manager cuts after 20 minutes idle by default [F25]. A session
     must open a new connection before the hour, as `podssh cp` does before
     the relay's caps.
   - Effort: M (Session Manager: L). Risk: EICE's URL carries a credential,
     which design rule 6 forbids ([architecture.md](architecture.md)).
     T-351, after Q51.
4. **WARP, MASQUE over HTTP/2** (class A).
   - Who, and the account: Cloudflare. The registration needs no e-mail,
     but the open client usque sends the headers of "WARP for Android" and
     a random Android serial [F4]. A variant is the user's own Cloudflare
     One organization, free under 50 users, with a headless enrolment by a
     service token [F28] [F29].
   - Through a proxy: connect-ip over HTTP/2 to 162.159.198.2:443 [F1]
     [F2]; Cloudflare says that TCP 443 is "required for HTTP/2 fallback"
     [F5]. The names of MASQUE had no A record on 2026-10-31, so a CONNECT
     must name the IP literal, which a proxy that allows listed names only
     refuses (Inferred). `podssh doctor` measures it (T-366): its line
     `egress takes` names the case. Measured on 2026-10-31 on a cloud
     session's host behind its agent proxy: names only (the proxy took the
     CONNECT to 1.1.1.1:443 and reset its TLS), so WARP cannot leave there. The client pins the endpoint's key and presents a
     client certificate [F4], so a proxy that re-terminates TLS breaks it.
   - Limits: none published; the registration is rate-limited [F1].
   - Rust and C: no usable library. usque is Go; usque-rs takes quiche,
     whose BoringSSL is C, and a TUN device [F1b]. The mode with no IP stack
     works over QUIC only [F3]. Over HTTP/2, podssh would need HTTP/2's
     extended CONNECT (which T-321 needs too), capsules, and smoltcp, which
     is pure Rust [F31] and which Cloudflare says "does not support modern
     TCP features" [F7].
   - Over HTTP/3 (T-582, Q82): where a probe of UDP to the endpoint's port
     443 answers, the same tunnel goes over QUIC, as usque's default mode:
     the extended CONNECT with the protocol `cf-connect-ip`, each IP packet
     in an HTTP Datagram (a Quarter Stream ID, then Context ID 0), and the
     draft's SETTINGS_H3_DATAGRAM (0x276) beside RFC 9297's. The same code
     reaches a server of connect-ip (RFC 9484) that the user runs
     (`PODSSH_WARP_SERVER`), which assigns the address inside.
   - Effort: L. Risks: a closed API that can change at any time. T-352,
     after Q52.
   - Built (T-352, drafted 2026-10-31): `warp://HOST[:PORT]`, in a feature
     crate (`crates/podssh-warp/src/lib.rs`), pure Rust. Read in the fork of
     connect-ip-go that usque takes (`client_h2.go`): over HTTP/2 the request
     is a classic CONNECT, `:authority cloudflareaccess.com:443`, with the
     protocol in the header `cf-connect-proto` and no `:protocol`, so it
     needs no extended CONNECT; usque sends `pq-enabled: false` and no
     `User-Agent`. A device is registered once, with the user's acceptance of
     the Terms, and kept in the cache. The live run waits for GitHub Actions
     (Q52).
   - Under volume (T-398, drafted 2026-11-01): the edge sends a DATA frame of
     HTTP/2 for each packet, and h2 ends a connection whose small frames wait
     unread past its budget, which ended cfrs's WARP road (cfrs #32). podssh
     sets the budget to a stream's window of the smallest frames, and its
     stack reads the tunnel while a packet waits to go out
     ([design.md](design.md), section 2, "WARP's road").
   - A front door's new key (T-399, drafted 2026-11-01): cfrs met a new
     device whose front door showed another key than its record's until the
     record was read again (cfrs #32). On a certificate of another key,
     podssh reads the record again from the API and tries a new key that it
     gives; a key that the API never gave is never taken, so a proxy that
     re-terminates TLS still breaks the road.
   - A tunnel that carries nothing (T-560, drafted 2026-11-02; GitHub #107):
     a front door that completes the CONNECT, TLS and the CONNECT of HTTP/2
     and then relays nothing gave a road that was open, each stream in it
     quiet. Once the tunnel opens, podssh connects inside it to `1.1.1.1:443`
     (IPv6's resolver for a device of IPv6 alone), 3 s at most, twice 700 ms
     apart; a SYN-ACK or a reset that comes back is the answer, inside the one
     connection of the road. Its failure is a line of the road (69), which the
     run does not remember as it remembers a proxy; `PODSSH_WARP_PROBE=no`
     skips it.
   - The endpoints in turn (T-561, drafted 2026-11-02; GitHub #108): the road
     dialled one constant address whatever the API had said. The record now
     keeps the API's peers (each `endpoint.v4`, then `.v6`, on port 443) and
     the endpoint that last opened; the road tries that one, then
     162.159.198.2:443, then the peers, one at a time, the dial of each but
     the last within 3 s. usque keeps the API's peers as its endpoints of
     QUIC and dials 162.159.198.2 for HTTP/2 apart from them (usque's
     `cmd/register.go` and `config/endpoints.go`, read on 2026-11-02 through
     <https://web.pkgforge.dev/llms.txt>'s forge service), so whether a peer
     serves HTTP/2 on TCP 443 is Inferred until `warp-live.yml`'s step with a
     proxy that refuses 162.159.198.2:443 measures it.
   - The routes to the API (T-562, drafted 2026-11-02; GitHub #109): the
     registration dialled one name. Each request now goes by
     `PODSSH_WARP_API` first when it is set, the route that answered for the
     device before, then `api.cloudflareclient.com` and
     `api.devices.cloudflare.com`; a route that is not reached gives way to
     the next, and an answer, a refusal too, is the API's. The second name
     resolved on 2026-11-02 to 162.159.137.105, 162.159.138.105,
     2606:4700:7::a29f:8969 and 2606:4700:7::a29f:8a69, other addresses than
     the first's (read through <https://web.pkgforge.dev/llms.txt>'s domain
     service); that it is the same API, with the same version, is Inferred
     until `warp-live.yml` registers a throwaway device through it (Q52, Q59).
5. **Tor through Arti** (class A).
   - Who, and the account: volunteers [F17]; no account.
   - Through a proxy: Arti 2.2.0 and later dials through an HTTP CONNECT
     proxy given as an IP literal [F15]. Only Tor relays on the ports that
     the cage allows (443, 80 and 8443,
     [target-environment.md](target-environment.md)) can be first hops;
     whether Arti can be held to them was not read. Tor's own TLS fails
     through a proxy that re-terminates TLS (Inferred). meek_lite fronts
     through CDN77 with POST requests [F16] [F30], so it should pass a proxy
     that refuses the upgrade (Inferred). WebTunnel is a "WebSocket-like
     HTTPS connection" [F17], but no built-in bridge uses it [F16].
     Snowflake needs WebRTC over UDP (Inferred).
   - Terms: Tor's default exit policy accepts port 22 [F19]; a target may
     refuse Tor's exits (Inferred). Counted on 2026-11-02, in the consensus
     of 00:00 UTC (Verified [N7]): 1,121 of the 2,766 exits accept port 22,
     and 1,774 of the 3,754 guards have an ORPort on 443.
   - Rust and C: arti-client is 0.47, not 1.x; its default compression
     needs C, it keeps its state in SQLite (C), and its pluggable transports
     are other programs [F14]. ptrs-gesher-webtunnel takes rustls with ring,
     which holds C [F18].
   - Effort: L. Risks: slow, C, and an API that moves. T-353, after Q52.
   - Built (T-353, 2026-11-01, partial): `tor://HOST[:PORT]`, in a feature
     crate (`crates/podssh-tor/src/lib.rs`), arti-client 0.47 with the
     features `tokio`, `rustls` and `static-sqlite`: its only C is SQLite.
     Arti's TCP provider is podssh's dial, so each first hop goes through the
     proxy by its address, and its first hops are held to the ports of
     `PODSSH_TOR_PORTS` (443 alone through a proxy). The live run waits for
     the operator (Q60).
   - Bridges (T-385, 2026-11-01; measured in a private network): `PODSSH_TOR_BRIDGES`,
     a file of bridge lines, makes the bridges Arti's only first hops.
     meek_lite and WebTunnel run in podssh's process, in podssh-ws, with no
     other program: Arti dials each as a transport that it does not manage,
     a SOCKS5 proxy at a sentinel address that podssh's TCP provider
     answers with a pipe in memory (`crates/podssh-tor/src/transport.rs`).
     Both pass where HTTPS passes, a proxy that re-terminates TLS included
     when podssh trusts its CA; WebTunnel needs the upgrade, meek's POSTs do
     not. Each line must carry the bridge's fingerprint, which Arti asks
     for, so Tor Browser's meek_lite line through CDN77, which has none,
     cannot serve; the user brings bridges. The study:
     [tor-transports.md](tor-transports.md).
6. **A Worker in the user's own Cloudflare account** (class C). It works as
   the relay does, and could serve the split road of T-319 too. The free
   plan gives 100,000 requests a day and 10 ms of CPU for each request
   [F9]; whether a long session meets error 1102 is not documented
   (Inferred). Effort: S. Since Q63 (2026-11-02) podssh's own relay role
   serves the same contract on a host of the user's (T-169).
7. **Other products' WebSocket forwarders** (class A in shape: the
   forwarder dials the target). Read in GitHub #59 and #60, a tester's
   measurement of 2026-10-31 from a host with direct egress, not measured
   here: the Worker of Mudlet's web client (`web-proxy.mudlet.org`, the
   target in its query), an older copy of it (`mudix.delwing.workers.dev`),
   and ssheasy's proxy (`ssheasy.com/p`, the target in a first frame of
   JSON) each gave GitHub's banner. Their sources: `Mudlet/mudlet-web:worker/index.js`
   (Cloudflare's runtime refuses port 25, private addresses and
   Cloudflare's own) and `hullarb/ssheasy:proxy/main.go` (1 GiB at full
   speed, then 100 KiB/s; one connection a second from each address; and,
   read on 2026-11-02, an audit log of each source address, target host,
   target port and byte count [N6]). No account, no token; they serve their
   own products' users and publish no limit. podssh's road to a forwarder
   that the user names is `--forwarder` (T-369), with no relay token; by
   the operator's ruling Q56 the binary names the three by a word, and
   tries them when each relay host failed with no word about the target (T-370; Q69, T-509).

   **Wisp, and Mercury Workshop's demo server** (read on 2026-11-02;
   T-438). Wisp is a published protocol "for proxying multiple TCP/UDP
   sockets over a single websocket connection" [N1]: a packet is a type, a
   stream id and a payload; `CONNECT` names a stream's type, port and host;
   `CONTINUE` gives the packets that the server can buffer for a stream, a
   flow control for each; `CLOSE` gives a reason (unreachable, refused,
   blocked by the server, throttled, among others). The public server
   `wss://wisp.mercurywork.shop/` "is available primarily for demo and
   testing purposes", runs wisp-server-python with a "500kB/s bandwidth
   limit per IP", and resolves names through 1.1.1.3, a resolver that
   blocks malware and adult names [N2]. Through podssh, against
   wisp-python 0.11.0 with that bound (`--bandwidth 500 --window 1`) behind a
   netem link of 60 ms each way and 50 Mbit/s (2026-11-15, `wisp-rate.yml`
   run 43691399331, T-625): open and login 1.0 to 1.3 s; 4 MiB down at 0.495
   to 0.530 MiB/s and up at 0.496 to 0.508 MiB/s, three runs: the bound,
   each way. wisp-python bounds a mean over a fixed window, 60 s unless
   asked, so a session after a quiet start can burst above it once. wisp-server-python refuses
   loopback and private addresses and filters no port by default [N3], so
   port 22 passes unless the deployment adds a rule (Inferred); whether it
   does was not read. The host is behind Cloudflare, with no category
   (Verified [N8] [N13]); no account; a WebSocket by name on 443, so it needs
   the upgrade. The Rust crate `wisp-mux` is LGPL-3.0-only [N4]; podssh-ws
   can speak the small protocol itself (Inferred). Its operator's words
   rule out a default: by Q65 podssh may try it when the user did not ask,
   after the three forwarders of Q56, never first.

   **The other public Wisp servers** (the sweep of 2026-11-02 [W1]). The
   sweep took 76 more Wisp servers from the server lists of web proxies on
   GitHub, and 53 of them answered a bare upgrade with `101`. podssh names
   none of them, tries none unasked, and does not use one as a test target:
   - The lists come from projects that serve a network's users against that
     network's own filter: one of them holds a table of the browser
     extensions of school filters (Securly, GoGuardian, LANSchool, Linewize,
     Blocksi), to detect them [W2]. 7 of the 16 purpose-built hosts that
     were looked up are "Anonymizer" in a filter list (Verified [N8]).
   - No host names an operator, terms or limits. The sweep flagged 54 of
     the 76 as domains of other parties (schools, churches, clubs,
     publishers, hotels, small businesses), or names made to pass for such,
     and 32 of them took the upgrade; one is a look-alike of an education
     site's name. Inferred [W1]: hosts used without their owners' knowledge,
     or names that impersonate. podssh keeps no list of them either: a
     list goes stale, and a server that a user names stays the user's.
   - Mercury Workshop's second host, `anura.pro`, is the Wisp server of the
     demo of its own web proxy, Scramjet [W3], and is "Anonymizer"
     (Verified [N8]); its operator offers `wisp.mercurywork.shop` alone, for
     demo and testing [N2].
   - `relay.widgetry.org`, which the sweep took for a Wisp server, is the
     wsproxy of v86's own example: it relays Ethernet frames for the guests
     of that emulator, which needs an IP stack, and v86's document says that
     public proxies give limited bandwidth [W4].

   A Wisp server that the user runs stays `--forwarder wisp+wss://HOST/`.
   The operator ruled Q75 (2026-11-02): podssh tries the public Wisp
   servers that their operators run for that use, after the other
   forwarders, and never a domain that looks taken over (Q79). T-535's
   research picks them, each with its source, before any joins the
   fallback.

   Built by T-438 from the document alone (`pod_egress::wisp` of PodUtils/podcrates):
   the word `wisp`, the last of the fallback, and `--forwarder
   wisp+wss://HOST/PATH/` for a server that the user runs. Read on
   2026-11-02 in the servers' sources, for the tests: wisp-server-python
   0.9.0 (AGPL-3.0, run in the tests, never copied) speaks version 1 only,
   ignores the offered protocol, gives each stream 128 packets of credit
   and a `CONTINUE` after each 32 that it wrote, and closes each stream
   that it cannot open with `0x42`, whatever the cause [N3]; its reader of
   the WebSocket waits while one stream's buffer is full, so a client that
   ignored the credit would hold up each stream of its connection. Mercury
   Workshop's JavaScript server (`wisp-js` 0.5.2, LGPL-3.0) speaks version
   2, but sends a stream's `CONTINUE` for UDP streams alone, so a TCP
   stream through it that keeps the credit stops after its first 128
   packets (Inferred from MercuryWorkshop/wisp-js:src/server/connection.mjs;
   not measured). The tests: a stand-in of version 1 and 2 written from
   the document, wisp-server-python on the loopback, and the demo server
   from GitHub Actions (`.github/workflows/forwarder-live.yml`).
8. **Shadowsocks servers that the user names** (class A in shape: the
   server dials the target that its address header names). Read in GitHub
   #62 (a tester's report of 2026-10-31, not measured here): such servers
   run on port 443, with keys that their operators give out, some on public
   pages; a key that VPNBook published took the salt and the header and gave
   no byte back. The AEAD form is small, and podssh-ws has its ciphers: the
   road is `--shadowsocks FILE` (T-373), of `ss://` lines and subscriptions,
   with no plugin, and with Shadowsocks 2022 since T-492. A proxy that waits for TLS on
   port 443 carries no Shadowsocks (Inferred, as for SSH, T-317), and a
   public key has no operator who answers for it, so podssh names none.

9. **upterm's community server, `uptermd.upterm.dev`** (class B: the
   server tunnels to a machine of the user's that runs `upterm host`; read
   on 2026-11-02 for T-442). Fits: T-495.
   - Who, and the account: upterm's author runs it on Fly.io, "for your
     convenience (please put it into good use!)" [S6]; no account, no terms
     and no limits found. Its README now names the use: "Leave a door open on
     a machine ... and reach it ... through the relay, without opening a
     port. Only your own keys get in" [S5]. By default any SSH client may
     register a session as a host [S5].
   - The protocol: the host runs an SSH server in its own process, dials
     uptermd over SSH, asks it for a session (the global request
     `upterm-create-session@upterm.dev`, a message of protobuf) and for a
     `streamlocal-forward` named by the session's ID [S5]. A guest's SSH
     ends at uptermd, which checks the
     guest's key against the host's list, mints a short-lived user
     certificate, and makes its own SSH connection to the host's server
     through the tunnel [S5]. So uptermd sees the guest's SSH in clear;
     podssh's own SSH to the far machine's sshd, in a `direct-tcpip` channel
     to its loopback (`--allow-forwarding=loopback`), keeps the session end
     to end (Inferred). uptermd's host key is a certificate, under an
     `@cert-authority` line that the README gives [S5].
   - Through a proxy: `wss://uptermd.upterm.dev` on 443, a WebSocket by name
     that carries SSH in binary messages, with `Authorization: Basic` of the
     session's ID and its node, and an `Upterm-Client-Version` header; and
     with no WebSocket, SSH on port 22, which the measured cage refuses
     ([target-environment.md](target-environment.md)); upterm itself
     takes `HTTPS_PROXY` for `wss://` [S5]. TLS 1.2, ALPN `h2`, a Let's
     Encrypt certificate valid to 2027-01-24; no category in the index, and
     the family resolvers clear it (Verified [S4] [N8]). Both ends can be in
     a cage of an HTTPS-only proxy.
   - Rust and C: podssh-ws's WebSocket and podssh's SSH client, which reads
     host certificates. Effort: M for a guest; a podssh node as an upterm
     host needs an SSH server in the node for uptermd's hop, L, and is not
     filed: podssh's own nodes have roads on 443 (the reverse road below).
   - The tests: uptermd and `upterm host` of the release v0.41.0
     (2026-11-02, Apache-2.0, with `checksums.txt`) in containers [S5].

Since the operator's rulings Q77 and Q78 (2026-11-02, [decisions.md](decisions.md)), an item
below that needs no account of the user's and carries bytes is no longer out: it is a last
fallback, tried after podssh's own roads and after the services that allow the use, whatever its
terms, with a word to the user that the target goes to a third party that nobody vouches for; each
gets an entry, research first where its protocol was not read. An item that needs an account,
carries no stream, or answers only on a port that the host cannot reach stays out for that reason.
A domain that looks taken over is never used (Q79).

The entries of the items below, filed on 2026-11-02: the public proxy nodes of aggregator lists
(T-574), with VMess's protocol, which no road of podssh speaks (T-573); Bare servers, as a hop to
a WebSocket road (T-577); and file hosts and paste sites, as a carrier that stores and forwards
(T-572). MASQUE over HTTP/3, where UDP passes, is T-582 (Q82). The others stay out: Deno Deploy,
Fly.io, Cloudflare's TURN, GitHub Codespaces, Microsoft dev tunnels and the MASQUE servers of
others need an account of the user's; the tailscale road is built; Federation 2's forwarder lets
in its own web client alone, by its Origin, so podssh would pass for that client to use it, and it
stays out, a call for the operator to confirm (Q86), as Q74 asks a test that a service lets podssh
in; and the two Workers want a credential that their owners give.

Ruled out:

- **MASQUE servers that others run** (read on 2026-11-02 for T-442):
  WARP is the one with no account, and podssh speaks it (T-352). CONNECT-UDP
  carries UDP, which no road of the forward road needs; masque-go speaks it
  over HTTP/3 alone, which needs UDP [S14]. CONNECT-IP needs an IP stack, as
  WARP's road has one.
- **Deno Deploy**: its policy forbids a "Forward proxy" and a "VPN" [F11].
- **Fly.io**: its policy bans spam proxying only [F12], but it is a VM:
  class B as a jump host, or class C with podssh's own relay role on it
  (T-169, Q63).
- **Cloudflare's TURN**: no TCP relaying, no RFC 6062 [F13].
- **GitHub Codespaces**: its terms forbid use "unrelated to the development
  or testing" of its repository [F26].
- **Microsoft dev tunnels**: the class of `cf://`, with no domain needed,
  but an account; 5 GB for each user a month, at up to 20 MB/s [F27]. Not
  studied further.
- **Already there**: the tailscale road (the feature `ts`, which has C)
  reaches DERP over a WebSocket through the proxy
  ([tailscale.md](tailscale.md)), so a node of a tailnet is a jump host of
  class B today.
- **Public proxy nodes of aggregator lists** (VLESS, VMess and Trojan over a
  WebSocket on 443; the sweep of 2026-11-02 left them out [W1]): their
  operators are anonymous and answer for nothing, and a list changes within
  hours, as with the public Shadowsocks keys of item 8. podssh names none
  and fetches no such list; `--vless` (T-440) is for a server that the user
  runs, or that its operator gives the user.
- **Bare servers** (read on 2026-11-02 for the sweep [W5]): TompHTTP's Bare
  protocol, which openbare's nodes speak, fetches an `http:` or `https:`
  URL, or opens a WebSocket to a `ws:` URL, for web proxies that run in a
  browser; it carries no TCP stream. openbare calls itself "A
  decentralized, censorship-resistant web proxy network".
- **Other products' forwarders of the sweep** [W1]: Federation 2's, a free
  MUD's, takes `host` and `port` in its query as Mudlet's Worker does, and
  checks the Origin of its own web client; podssh never sends another
  client's Origin. Two Workers that want a bearer token and a ticket for
  each session need a credential that their owners give.
- **File hosts and paste sites** (29 in the sweep [W1]): each keeps whole
  uploads, for hours or days, where anyone with the link reads them; a
  session over them is a stream of uploads, which their rules forbid
  (0x0.st: "NOT a platform for: ... other automated mass uploads" [W6]).
  The sweep links them to GitHub #55, which is the split road between two
  podssh ends through podssh's own relay role (T-319), not a file host.

What follows: T-347 is open; T-351 waits for Q51, and T-352 and T-353 for
Q52 (settled; [docs/decisions.md](decisions.md)).

The pool of the default relay, read again by the sweep of 2026-11-02
[W1]: `/relays.json` held 37 hosts, and 36 answered `/health`. Each is a
host of the same Worker under `ssh.relay.ajam.dev`; a name's `aws:`,
`gcp:` or `azure:` is the Worker's placement near that cloud's region, not
another provider (`crates/podssh-probe/tests/spec/relay-spec-2026-10-03-r2.txt:30-66`;
Inferred from that document's word "placement"). So the pool spreads the
egress, and the dependence on Cloudflare and on one domain stands. podssh
tries the default host and three hosts of the pool when the user names no
list ([relay.md](relay.md), "How podssh selects relay hosts").

### The verdicts of T-572, T-573 and T-577 (read on 2026-11-10)

Each source below was read on 2026-11-10 through the services of web.pkgforge.dev, and none of
them by a live connection of podssh. The sources are in "Sources", under "T-572, T-573 and T-577".
Q78 (`docs/decisions.md`) makes each a last fallback whatever its terms; Q79 keeps the repository
to the hosts that podssh uses, so a host that a verdict names as a candidate is named here only
because its entry has to measure it.

**T-572: file hosts and paste sites. Passes, as the last of the last fallbacks; T-738 is filed.**

| Host | Upload (no account, 443) | Size and life | The uploader names the path | Delete | Rules, as read |
| --- | --- | --- | --- | --- | --- |
| 0x0.st | `POST` multipart `file`, with `expires` (hours) and `secret` [R572-1] | up to 512 MiB; 30 days to 1 year by size (a small file keeps the longest), and `expires` shortens it [R572-1] | no: only a file name appended after the id [R572-1] | `POST` with the `X-Token` of the upload, `delete` [R572-1] | "NOT a platform for: ... backups, CI build artifacts, other automated mass uploads"; the operator moderates and blocks the IP of a violation, and asks for a unique User-Agent, the user's consent, and a word to the user that the host is public and run by one person in Germany [R572-1] |
| tmpfiles.org | `POST /api/v1/upload`, `file`, `expire` 60 to 172,800 s [R572-2] | 100 MiB; 1 to 48 hours; 200 uploads an hour for each user [R572-3] | no: the answer gives `https://tmpfiles.org/{id}/{name}` [R572-2] | none in its API page [R572-2] | Terms of 2025-12-01: legal sharing, no account; the operator is not named [R572-3] |
| litterbox.catbox.moe | `POST` multipart `reqtype=fileupload`, `time` 1h, 12h, 24h or 72h, `fileToUpload` [R572-4] | 1 GB; 1 to 72 hours [R572-4][R572-5] | no | none in its tools page [R572-4] | Catbox's terms bar damage "or an unreasonable burden", a commercial use needs written permission, and the FAQ blacklists the IP of a violation [R572-5][R572-6] |
| temp.sh | `curl -F file=@x https://temp.sh/upload` [R572-7] | the page says 3 days and 4 GB [R572-7] | no | none read | no terms page found (`/faq` is 404); the operator is not named [R572-7] |

- **Left out, each with its reason.** Pastebin: its API wants a developer key of an account
  [R572-8]. `bashupload.com`: its name had no address record on 2026-11-10 (Cloudflare error 1016
  through the fetch service), so it is gone, and a name that stops resolving is how a domain gets
  taken over (Q79). `paste.rs`: `POST`, `GET` and `DELETE` need no account, but the page says
  "heavily rate limited", gives no size or life, and names no operator [R572-9]. `uguu.se`: kept
  for 3 hours by a company in Sweden whose rules allow only what is legal in Germany, Sweden and
  France [R572-10]; its upload API and size were not on the FAQ page, so it waits for a second
  reading. Where a host's operator could not be read, T-738's first step reads it, as Q79 asks.
- **The design.** No host lets the uploader name the path: each one's answer holds the URL. So the
  other end learns each URL from a meeting point, not by derivation: a topic of T-496 (ntfy.sh takes
  4,096 bytes a message) or of T-545 (Nostr), or a paste that lists them. One piece of the resumable
  layer's link is one upload, sealed and numbered by the end-to-end channel, so that the host holds
  ciphertext; a URL names no key. 0x0.st's `secret` makes the URL long and hard to guess, and its
  `expires` and token let the reader delete after a read; for the others the life is the cheapest
  short one (60 s on tmpfiles.org, 1 hour on litterbox) and the piece waits there.
- **The latency and the cost.** A piece takes an upload, a post at the meeting point, a poll and
  a download: some seconds at best, each way, and a keystroke waits for the next piece. The one
  published rate, tmpfiles.org's 200 uploads an hour for each user, is one piece for each 18 s
  over both ways. So the carrier moves a command's output or a file in large pieces, and an
  interactive session over it is unusable. The cost to the host is real: each piece sits on the
  host's disk for its life, and 0x0.st says in its terms that automated uploads are what it blocks
  its users for. That is Q78's point (a last resort whatever the terms) and the note of its
  ruling: a service of one volunteer can close for each user. T-738 makes the road bound its rate
  and its pieces, and say so to the user before the first upload.

**T-573: VMess. Passes; T-739 is filed.**

- **The protocol** (v2fly's page "VMess" [R573-1]; Xray's outbound page [R573-2]). VMess is a
  stateless protocol over a TCP stream, with no handshake before data. The request is, in the
  AEAD form, 16 bytes `EAuID` (an AES block of an 8-byte time, 4 random bytes and a CRC32), an
  encrypted 2-byte length with its 16-byte GCM tag, an 8-byte nonce, the AEAD-sealed header
  (version 1, the IV and key of the body, option bits, padding, the cipher, the command, port and
  address, an FNV-1a checksum), then the data. `CmdKey` is `MD5(UUID + "c48619fe-8f02-49e0-b9e9-edf763e17e21")`;
  every other key is HMAC-SHA-256 nested over a path of labels, from the root "VMess AEAD KDF"
  [R573-1][R573-3]. The data is chunks of a 2-byte length and a sealed payload, with a zero length
  as the end. The cipher byte is `0x03` AES-128-GCM, `0x04` ChaCha20-Poly1305, `0x05` none, `0x06`
  zero, `0x01` the legacy AES-128-CFB [R573-1].
- **The form that servers refuse.** The MD5 form, with an `alterId` above 0, is marked deprecated
  on v2fly's protocol page ("MD5 authentication is deprecated, use AEAD") and the config page
  says a client whose `alterId` is 0 uses AEAD, that servers adapt to both, and that "from
  2022-01-01 the server disables the MD5 form by default" (the switch `v2ray.vmess.aead.forced`
  turns it back) [R573-1][R573-4]. Xray's outbound page has no `alterId` at all, so a modern
  client sends the AEAD form with `alterId` 0 only [R573-2]. Whether Xray's server still takes
  the MD5 form was not found in the documents read, and the entry's test against Xray-core
  settles it. A client of AEAD alone is the whole of podssh's part; the MD5 form stays out.
- **Over a WebSocket and TLS.** The stream rides binary messages after the upgrade, with a path,
  a `Host`, and an optional early first packet in the path (`?ed=2560`) or in the
  `Sec-WebSocket-Protocol` header; TLS is `http/1.1` by ALPN [R573-5][R573-6]. The VLESS road of
  `ws.rs` of `pod_egress::vless` (PodUtils/podcrates) carries the same shape, so the WebSocket and the TLS are
  podssh's already; the early data stays off, as in VLESS.
- **The ciphers against podssh-ws's.** All of them are in the workspace in pure Rust: `aes-gcm`
  0.11 and `chacha20poly1305` 0.11 (`Cargo.toml`), `sha2` and `hmac` for the KDF, `md5` 0.8 for
  `CmdKey` (`crates/podssh-ws/Cargo.toml`), `aes` for the block of `EAuID`, and `base64`. Two
  small things are written, CRC32 and FNV-1a, each some lines. The one new crate would be SHAKE-128
  (`sha3`), for the option bits M (masked lengths) and P (padding): the client sets the options
  in its own header [R573-7], so it sends neither, and the entry's test against Xray-core finds
  whether a server refuses a header with neither. The legacy AES-128-CFB is not needed. Rule 4 of
  `AGENTS.md` (changed by T-685) leaves nothing to fear in any cipher; none needs C.
- **The share, counted on 2026-11-10 at about 04:30 UTC**, on two of the lists that T-574 reads
  (the files `All_Configs_Sub.txt` of `barry-far/V2ray-Config` and `sub/sub_merge.txt` of
  `mahdibland/V2RayAggregator`, fetched whole through fetch.web.pkgforge.dev [R573-8]; they are
  the lists' repositories as T-574 names them, not necessarily the very files that `pod-services`
  holds; the third list, `v2go`, was not read):

  | List | Lines | VMess | VLESS | Trojan | VMess on 443 with a WebSocket and TLS (of them `alterId` 0) | VLESS or Trojan on 443 with a WebSocket or XHTTP and TLS |
  | --- | --- | --- | --- | --- | --- | --- |
  | `barry-far` | 8,803 | 389 | 6,370 | 750 | 45 (45) | 2,026 |
  | `mahdibland` | 4,585 | 1,803 | 0 | 766 | 890 (708) | 183 |

  So the nodes of a list that speak VMess alone are not rare: `mahdibland`'s list holds no VLESS
  line at all, and 890 of its 1,073 nodes on 443 over a WebSocket and TLS are VMess (83 %); in
  `barry-far`'s list VMess is 2 % of those. Of the VMess nodes on 443 over a WebSocket, 182 of
  890 in `mahdibland` have an `alterId` above 0 and so may be old servers, which AEAD may not
  reach. These counts are of lines, with no filter of Q79, and no node was tried.
- **The verdict.** VMess joins T-574's fallback as one more line form (`vmess://`, a base64 JSON
  with `add`, `port`, `id`, `net`, `tls`, `host`, `path`, `sni`, `aid`), kept when it is on 443,
  `net` is `ws` and `tls` is on, and `aid` is 0; the filters of Q79 at run time stay the same. T-739.

**T-577: Bare servers as a hop to a WebSocket road. Passes in design, with a short list of
nodes; T-740 is filed.**

- **The WebSocket form** (TompHTTP's `BareServerV3.md` [R577-1]; V2 in [R577-2]). The client opens
  a WebSocket to `/v3/` of the server and sends a first text frame (a binary frame ends the
  connection) of JSON: `{"type":"connect","remote":"wss://HOST/PATH","protocols":[],"headers":{...},"forwardHeaders":[]}`;
  `remote` takes `ws:` or `wss:` alone; `headers` holds the request headers that the server sends
  to the far end, `Origin` and `Host` among them. The server dials, and answers a text frame
  `{"type":"open","protocol":"","setCookies":[]}`. Then it pipes: "Message types must be
  preserved. If text is sent to the server, text will be sent to the client. If binary data is
  sent to the server, binary data will be sent to the client. Vice versa", and a close at one
  side closes the other. So binary messages pass both ways, and the far URL and its headers are
  the client's. V2 named the far host by `X-Bare-*` headers, with `/ws-new-meta`; V3 dropped
  those endpoints [R577-1][R577-2].
- **A refusal by a list.** The specification has none. The server of `tomphttp/bare-server-node`
  takes an operator's `filterRemote(url)` and a `lookup` function "to block IPs" [R577-3], so a
  node's operator can refuse a far host by name or address, and a node's rules are the operator's.
- **The public servers.** `nirholas/openbare` is the one network that the sweep named: its README
  calls itself "a decentralized, censorship-resistant web proxy network", tells the user to deploy a
  node on Cloudflare Workers, Render, Fly.io or Docker, and lists one "Live Example", `openbare.xyz`
  [R577-4]. It says that no public registry is hosted (`registry.openbare.dev` does not resolve),
  so there is no list of nodes to read, and the one named node's operator, terms and registration
  were not found: the README gives no terms, and the registry of `.xyz` answered the RDAP query
  403 [R577-5]. Whether the node is run for the use of others, and whether it passes Q79, stays
  unread; the domain category services read it as clear of every filter class [R577-5].
- **The use, and its limit.** A WebSocket road of podssh (a forwarder's, Wisp's, a relay host's)
  reached through a Bare node shows the proxy `openbare.xyz` as its name, and the node dials the
  relay host: for a proxy that refuses the relay's name and lets a web proxy's, it is a hop. The
  node's own TLS ends the connection to the far host, so the SSH and the end-to-end channel keep
  the bytes private, as Q78 says, and the node sees the far host's name. A node that runs on
  Cloudflare Workers may refuse a WebSocket to another host that Cloudflare serves; that was not
  read, and the entry's short live test finds it.
- **The verdict.** It passes Q78's test (no account, carries bytes). T-740 builds it as a hop,
  the last of the WebSocket roads (Q78), with its nodes a service kind of `pod-services` and not
  a host in this repository (rule 5 of the migration, Q79); with one node and no registry, its
  first step is to read that node's operator and terms, and its Decision says what follows if
  none is found: nothing is built for a node that fails Q79.

### T-738's second reading of the file hosts (read on 2026-11-12)

T-738's first step read the four hosts of T-572 again, through the services of web.pkgforge.dev
(read, fetch, domain, archive and search). Nothing was uploaded to a host, and podssh connected
to none. The sources are in "Sources", under "T-738".

| Host | Its name (Q79) | Upload | Answer and download | Size, life, rate | Delete | Operator and rules, as read |
| --- | --- | --- | --- | --- | --- | --- |
| tmpfiles.org | resolves: two A and two AAAA records of Cloudflare [R738-1]; held since 2015-07-27 at one registrar, until 2027-07-27 [R738-4] | `POST /api/v1/upload`, `file`, `expire` in seconds, 60 to 172,800, 3,600 by default [R738-5] | JSON, the URL at `data.url`, `https://tmpfiles.org/{id}/{name}`, a page; the file is under `/dl/` before the id, which a third party's client reads and the API page does not say [R738-5][R738-9] | 100 MiB; 1 to 48 hours (the API takes 60 s); 200 uploads an hour for each user [R738-5][R738-6] | none in its API [R738-5] | Terms of 2025-12-01: "Do not attempt to bypass usage limits or use the service for commercial automation without permission"; files may be removed after a report. The operator is not named: an address of the site, a Telegram bot, and a link to a permanent host; the registrant is redacted [R738-6][R738-4] |
| litterbox.catbox.moe | resolves: one A record; its files are served from `litter.catbox.moe`, at the same address [R738-1]; `catbox.moe` held since 2015-04-06, until 2028-04-05 [R738-4] | `POST /resources/internals/api.php`, `reqtype=fileupload`, `time` of `1h`, `12h`, `24h` or `72h`, `fileToUpload` [R738-7] | the URL as text; a GET downloads [R738-9] | 1 GB; 1 to 72 hours [R738-7] | none: "only 1 request type" [R738-7] | Catbox LLC, under the law of California (terms of 2019-05-14): no "unreasonable burden", a commercial use needs approval, the IP of a violation is blacklisted, `.exe`, `.scr`, `.cpl`, `.doc*` and `.jar` are refused; its FAQ says that it cannot be reached from Australia, Iran, Afghanistan, Turkey, Comcast or Spectrum, and that it removes an upload made by "an AI Agent" for $5 a file [R738-8] |
| temp.sh | resolves: one A record at OVH [R738-1]; held since 2018-12-19, until 2027-12-19, by the organization "tempsh" of Ireland [R738-4] | `curl -F "file=@test.txt" https://temp.sh/upload` [R738-10] | the URL as text; the download is a POST to it, then a GET, in a third party's client [R738-9] | 4 GB; 3 days, with no field of life [R738-10] | none read | one person's page ("I just made this"), a contact address and donations; no terms; its links to `up.sh` and `temp.sh.sxcu` answer 404 [R738-10]. A comparison site says that a file is deleted after its first download; the host does not say it, so it is not taken [R738-11] |
| 0x0.st | resolves: one A and one AAAA record of Hetzner [R738-1]; held since 2015-02-26, until 2027-02-26 [R738-4] | `POST /`, multipart `file`, with `secret` and `expires` in hours [R738-3] | the URL as text; a GET downloads | 512 MiB; 30 days to a year by size, shortened by `expires`; no rate published [R738-3] | `POST` to the file's URL with `token` (the `X-Token` of the upload) and `delete` [R738-3] | One person in Germany, as T-572 read. Its page of 2026-11-03 adds a banner against machines ("CLANKERS ARE NOT WELCOME HERE"), blocks Tor's exit nodes, keeps each upload's IP and User-Agent, and still lists "other automated mass uploads" and "CI build artifacts" as what it is not for [R738-3]. Its page answered 500 through the fetch service's egress on 2026-11-12, the Wayback Machine's captures since 2026-06 alternate 200 and 418 [R738-2], and a third party's client says that its uploads are "often disabled by operator" [R738-9] |

- **The verdict: each of the four passes, as the last of the last fallbacks (Q78).** Each name
  resolves, and each has been held by one registrant for years, with the service that T-572 read:
  none looks taken over (Q79). The operators of tmpfiles.org and temp.sh are not named on their
  pages; temp.sh's registrant is an organization of Ireland, tmpfiles.org's is redacted. That is
  not Q79's test, which is about a name that changed hands, so they stay in, and the line of the
  road says that nobody vouches for them.
- **Their rank, for `pod-services`.** tmpfiles.org first: it publishes its rate, so the road paces
  under it, and its shortest life is 60 s. Litterbox second: a company, a life of 1 hour. temp.sh
  third: a piece stays 3 days, as it takes no life. 0x0.st last: it alone deletes after a read, but
  its terms and its page are against automated uploads, its operator blocks by IP, and it answered
  500 on the day of the reading; the road's probe at run time decides, and a refusal moves the next
  piece to the next host.
- **The board that carries each URL.** No host lets the uploader name the path, so the far end
  learns each URL from a meeting point. T-737's public MQTT broker can be that board: shiftr.io's
  MQTT interface keeps retained messages in memory (lost when the instance restarts), takes 64 KB a
  message and topics of 128 characters [R738-12]; a retained message is the one that a broker keeps
  for each topic, a new subscriber gets it at once, and an empty retained message clears it (MQTT
  3.1.1, section 3.3.1.3). Its HTTP interface on 443 publishes and reads a retained message by
  `POST` and `GET` of `broker/TOPIC?retained=true`, with the instance's name and token as its
  login [R738-12]; whether the public instance takes its public login there was not read.
  `pod_wormhole::mqtt` (podcrates v0.33.0) writes each `PUBLISH` with no retain and subscribes to
  the topic of a code alone, so the board needs a retained publish, a read of one topic and a
  clear from it: asked of podcrates (T-738's Done). The board carries the small writes too (T-773): a write of at most 16 KiB less its seal (under the 64,000 bytes of `pod_wormhole`'s board) rides sealed in its note, with no host and no turn of a host's pace, so the handshakes above the road end within their 30 s; only a larger write is a piece on a host. A write's number orders notes and pieces alike, and a client's link starts once the node took its hello.

### The verdicts of T-566 and T-567 (read on 2026-11-13)

Each source below was read on 2026-11-13 through the services of web.pkgforge.dev (forge, domain
and archive), and none by a connection of podssh to srv.us or tunnl.gg. Each server is open
source, so the facts are read in its Go code at a named commit, not inferred from a page. The
sources are in "Sources", under "T-566 and T-567". Q78 makes each a last fallback, whatever its
terms.

**T-566: srv.us. Passes, as a word of T-565's module whose name a client derives from the node's
key, with no meeting point.**

- **The name, exactly** [R566-1]. `endpointURLs` of `backend/main.go` hashes, with SHA-256, the key
  of the login in SSH's wire form (`ssh.PublicKey.Marshal()`: for Ed25519 the string `ssh-ed25519`
  and the string of the 32 bytes, each after its length in 4 bytes), one zero byte, and the port
  of the remote forward in decimal (`strconv.Itoa`); it keeps the first 16 bytes and writes them in
  RFC 4648's base32, in lower case with no padding (`base32.NewEncoding("abcdefghijklmnopqrstuvwxyz234567")`),
  26 characters, under the domain that the server runs as (`-domain`, `srv.us` by default): so
  `-R 1:...` of a key is `https://LABEL.srv.us/` for as long as the key and the port are the same.
  The bind address is not hashed. With a user whose GitHub or GitLab login holds the key, it adds
  `USER.gh.srv.us` and `USER-P.gl.srv.us`, after asking `https://github.com/USER.keys` and
  `https://gitlab.com/USER.keys`; the user `nomatch` skips both lookups [R566-1][R566-3].
- **The vectors.** The repository holds no test of the function, and the README's sample
  (`qp556ma755ktlag5b2xyt334ae`) names no key: the archived key of that login (the Wayback
  Machine's capture of 2022-05-17 of `github.com/pcarrier.keys`) and the key of today give other
  labels, so the sample's key is unknown [R566-4]. podssh's vectors were computed by the steps above,
  read from the source, with Python's `hashlib` and `base64`, on RFC 8032's test keys 1 and 2
  [R566-2]; `crates/podssh-relay/src/ssh_http/srv_us.rs` holds them.
- **The login** [R566-1]. `PublicKeyCallback` lets in any key; `golang.org/x/crypto` v0.41.0 of its
  `go.mod` lets the login pass only once the key signed, and is past the fix of CVE-2024-45337,
  where a server that remembers the last key offered could be given a key that never signed. So a
  stranger cannot take a node's name; and the end-to-end channel refuses one all the same. No
  password and no keyboard-interactive: a client needs a key, and podssh's node logs in with its
  own (its public key is in its record and the net already). The server logs "IPs & ports, SSH
  usernames & keys, connections, tunnels, and byte counts for up to 1 day" [R566-3].
- **The order of a session** [R566-1]. A forward's line (`P: https://NAME/, ...`) goes to the
  session's channel before the forward's reply, through a channel that only an open session reads:
  a client that waits for the reply before it opens a session waits for ever. A session that asked
  for no forward within 1 s is closed with status 1. So the node opens its session, then asks the
  forward at once, as OpenSSH does without waiting. The server sends `keepalive@openssh.com` each
  5 s and ends a connection after 10 s with no answer.
- **The edge** [R566-1]. The HTTPS port reads the ClientHello, ends TLS for a name under its domain
  with its own certificate of Let's Encrypt (ALPN `http/1.1` alone), and then copies the bytes of
  the connection to a `forwarded-tcpip` channel both ways, with no reading of HTTP: so a WebSocket
  upgrade and a streamed body pass whole, as any other protocol ("Non-HTTP protocols work too"
  [R566-3]). A name with no tunnel gets `503 No tunnel available.`. Several tunnels of one name
  share its visitors at random, with no check of health. No limit of size, rate or time is in the
  code; the README says that heavy use "may require financial contribution to avoid throttling".
- **The host** [R566-5]. `srv.us` resolves to one address of Hetzner (A and AAAA), and each name
  under it is a CNAME of `srv.us`: no CDN. It has been held since 2004-06-02, at NameCheap, until
  2027-06-01; no filter category. Its SSH is on port 22 alone (`-ssh-port`); the HTTPS port speaks
  no SSH.
- **The verdict.** A word of T-565's module: the user `nomatch`, the node's own key, the forward of
  port 1, the session before the forward, the marker `1: https://`. The client derives the name
  from the node's whole key (a fingerprint does not do), so the road needs no record, as the ssh-j
  road. Last of the module's words but tunnl.gg, as its edge was not measured live.

**T-567: tunnl.gg. Passes, as a word of T-565's module; the record carries its random name.**

- **The login and the name** [R567-1]. A login with no key (`authNone`) is let in as any user but
  `stable`, `pro` (with accounts) and the users of a key command; its name is random,
  `ADJ-NOUN-HEX`, 8 hex digits, new at each connection. `stable@` asks a key, any key, and its
  name is HMAC-SHA-256 of the key's wire form under a secret derived from the server's private
  host key: "The URL can't be worked out from your public key", and it changes with the host key.
  So no client can derive it: the record carries the name, and the node sends no key of its own.
- **The session** [R567-1][R567-2]. The server waits 30 s for the forward (any port: it is kept,
  never checked; the bind address names a subdomain only for an account), then 5 s for a session,
  then 5 s for a shell or an exec; the exec's command is its options, and `output=json` makes the
  first line `{"event":"tunnel","url":"https://NAME.tunnl.gg",...}`, then a line for each request.
  With a shell and no terminal the banner is drawn for a person, so the node asks `output=json`.
  The server asks a keepalive after 15 quiet seconds and ends a connection after 45 s with nothing
  from the client.
- **The edge** [R567-1][R567-3]. An HTTP proxy in Go: a WebSocket upgrade is hijacked and copied
  raw both ways (100 a tunnel, 20 a visitor, 1 GB each way, 2 hours idle); a request's body and an
  answer's are 64 MB at most, and a request ends after 2 minutes with no byte either way; 25
  requests a second a visitor, 50 a tunnel; 3 tunnels an IP; 2 hours idle, 24 hours at most; 5 GB a
  day an IP, WebSockets counted. A browser's `User-Agent` meets a warning page once a day; podssh's
  is no browser's. Each name under `tunnl.gg` resolves to Cloudflare's addresses, the server's
  proxied names; `proxy.tunnl.gg`, the SSH host, is one address of Hetzner, its Ed25519 host key
  `SHA256:5uQ6VobmUpY4wyMmm5jnAwFtt3aX06WYDDM4ER+2WUw` (README, and an SSHFP record under DNSSEC).
  The cut of `ff-relay` (T-567's Correction, 520,192 bytes of an HTTP/2 fetch) is no limit of the
  code: the body's limit is 64 MB and the idle one 2 minutes; Cloudflare in front, or the run, is
  left; a WebSocket, which podssh takes, has its own limit of 1 GB, and the live run of 1 MiB down
  measures it.
- **The host** [R567-4]. `tunnl.gg` was registered on 2025-12-03, at NameCheap, the registrant
  redacted; Cloudflare's intelligence files it as "Anonymizer", which a filter of a cage may
  refuse. One person runs it, with sponsors and a "Pro" plan.
- **The verdict.** A word of T-565's module: the user `tunnel`, no key, the forward of port 80 as
  its README asks, the command `output=json`, the marker `"event":"tunnel"`; the record and the
  cache carry the name. Last of the module's words.

## The reverse road

podssh already protects a session on a carrier that it does not trust
([design.md](design.md), section 5):

- The end-to-end channel, Noise XX with each end's Ed25519 key, ends the
  session on a message that is changed, dropped, repeated or reordered; the
  node gives its verdict before it dials.
- The resumable layer numbers each byte, keeps 4 MiB to send again, resumes
  on any new link with a proof under a secret that the carrier never sees,
  sends a heartbeat each 10 s, moves at 48 MiB or 11 h, and opens spare
  links.

So a carrier is trusted for availability only: it gives a meeting point by
a key or a name, and bytes in order. It still sees keys, times, volumes and
the addresses of the egress. A carrier of datagrams needs an adapter under
the layer that sends again, as a gap ends a link.

The candidates, ranked:

1. **n0's public iroh relays.**
   - Who, and the account: Number 0, for "development and hobby use only"
     [R1]; no account.
   - Through a proxy: a WebSocket over HTTPS ([design.md](design.md),
     section 7); a proxy that re-terminates TLS passes it when podssh trusts
     the proxy's CA (Inferred).
   - Limits: a limit for each connection, not published, that slows the
     sender [R2]; a paid tier at $19 a month gives 5 MB/s [R4].
   - Rust and C: built (`pod-iroh` of PodUtils/podcrates); its ring is C,
     which is allowed outside the library crates.
   - Effort: S. Risks: only the newest iroh is supported [R1]: a relay
     that refuses the iroh of a binary is named, with `podssh update` and
     `--iroh-relay` as the ways out. The release binaries have the road
     since T-348 (Q50).
   - Read again on 2026-11-02: "We monitor public relays for abuse. If we
     detect malicious activity, we reserve the right to block offending IP
     addresses or users" [N5]. Cloudflare Gateway puts `iroh.link` in the
     categories "DNS Tunneling" and "CIPA Filter", with a security flag,
     and n0's relays and `dns.iroh.link` inherit both (Verified [N8]).
     Inferred: a proxy or a resolver that blocks "DNS Tunneling" refuses
     the road that podssh tries first, and the record of Q57, so a second
     and a third provider with clean names matter.
   - The sweep of 2026-11-02 named three relays under `relay.iroh.network.`
     [W1], names of n0's older documents (Inferred): n0's page names no
     host on 2026-11-02 [N5], and podssh's table is that of iroh 1.4.1's
     `defaults::prod` (`crates/pod-iroh/src/relays.rs` of PodUtils/podcrates).
2. **Tailscale's DERP relays for tailcat** (`tc301a.ipn.dev` to
   `tc304a.ipn.dev`).
   - Who, and the account: Tailscale, "our free rate-limited DERP relays"
     for tailcat, which has no accounts [R5] [R6]; no account.
   - Through a proxy: derper always serves a WebSocket at `/derp` [R7], and
     the fleet does too (Inferred: tailcat's demo in a browser uses DERP
     alone [R5]); the fork in `vendor/tailscale-rs` speaks it.
   - Limits: rate-limited, in four regions [R6]; a packet is 64 KiB at most
     [R8]; the server drops packets when a client's queue of 32 is full
     [R9]; public since 2026-08-31 [R6].
   - Rust and C: DERP's framing is pure Rust, but the fork's TLS takes
     aws-lc-rs, so the link moves onto podssh-ws.
   - Effort: M in the study; L with an adapter under the layer. Risks: the
     use by other clients is not stated, and Tailscale's terms were not
     read. derper can verify its clients, refuse names of applications, or
     admit clients by a URL [R7]; the main fleet, "free-to-use" in
     Headscale's words [R10], is for Tailscale's clients. T-349; Q50 makes
     it a fallback that podssh may try unasked.
   - Built (T-349, drafted 2026-10-31): the link in `podssh-relay`, feature
     `derp`, on podssh-ws, with an adapter under the layer that sends again
     what a server drops ([design.md](design.md), section 8). derper
     upgrades its WebSocket only with the subprotocol `derp`, and ends a
     connection at a message of more than 32,768 bytes [R46] [R47]; a full
     queue drops its oldest packet [R9]; a client names its program, which
     a server may refuse [R48]. tailcat refuses its own test of throughput
     through the fleet [R5], so no throughput run goes there. The command
     line and the race follow (T-379).
   - Tailscale's main fleet (read on 2026-11-02 for the sweep, which counted
     88 servers in 28 regions in Tailscale's map, 85 of which answered `/`
     [W1]). A `200` on `/` says nothing of who may relay: derper admits each
     key unless it runs with `--verify-clients` or `--verify-client-url`
     [W7], and whether Tailscale's servers do was not read. Each server says
     of itself that it relays "end-to-end encrypted traffic for Tailscale
     clients" [W8]; Tailscale's documents say "DERP servers only serve as the
     connective tissue between devices in your tailnet" [W9]; its terms
     (last updated 2026-08-25) bind each one "accessing or using the
     Services" to use them "solely in accordance with the Agreement, our
     Documentation" (section 2.5), and forbid to "circumvent any security
     measure" (section 2.3) [W10]. Tailscale made tailcat's servers for
     clients with no account, and "may revoke access to them at any time,
     for any reason" [W11]. `tailscale.com`, and so each of its DERP
     servers, is "Anonymizer" in two filter lists, where `tc301a.ipn.dev`
     has no category (Verified [N8]): where a filter blocks anonymizers, the
     main fleet adds no reach (Inferred). The operator ruled Q74
     (2026-11-02): podssh tries the main fleet after tailcat's servers,
     once a short test shows that they let podssh in. T-534 runs that test
     first, from GitHub Actions and the session's host, then adds the
     fallback. Headscale's documents read the map at
     `https://controlplane.tailscale.com/derpmap/default` (read again on
     2026-11-02 [R10]).
   - Community DERP servers: the sweep found 8 on public lists of
     Headscale's users, and 1 answered; their operators and terms could not
     be read [W1]. podssh names none; `--derp-server` takes a server that the
     user trusts (T-379).
3. **Least Authority's magic-wormhole transit relay** (read on 2026-11-02;
   T-436).
   - Who, and the account: Least Authority, the servers behind its Winden
     and Destiny [N11]; no account. Its terms (Winden's General Terms, last
     updated 2022-09-27): "Both Sender and/or Receiver can use the Service
     without prior registration" (section 1.2), and "It is technically
     possible to connect and use the backend servers used by Winden with
     applications other than Winden. By using these servers with other
     applications, you agree to be bound to these same Terms" (section
     1.6); they forbid misuse, and let Least Authority block or limit for
     good cause (sections 3 and 4) [N12]. They describe a transfer between
     a sender and a receiver; Inferred: a node that opens a waiting
     connection for each client that it expects keeps closer to that than
     one that waits all day.
   - The protocol: a client writes `please relay TOKEN for side SIDE\n`;
     the relay waits for a second connection with the same TOKEN and
     another SIDE, sends `ok\n` to both, then copies the bytes, over TCP or
     a WebSocket, "including mixing and matching", whose binary messages
     are a byte stream [N9] [N10]. A pair relay by token: the shape of a
     podssh pair.
   - Through a proxy: `wss://relay.mw.leastauthority.com` answers on 443,
     with TLS 1.2, ALPN `h2` and a Let's Encrypt certificate valid to
     2026-12-09, and has no category (Verified [N8] [N13]); a WebSocket by
     name, so it needs the upgrade. The default transit of magic-wormhole,
     `tcp:transit.magic-wormhole.io:4001`, has no WebSocket, and its port is
     one that the measured cage refuses [N11].
   - Limits: the reference server documents a wait of 30 s, 10 MB and
     60 s, each marked unused in its source [N10]; those of Least
     Authority's deployment are not published.
   - Rust and C: the `magic-wormhole` crate is EUPL-1.2 [N14]; podssh needs
     the handshake line and `ok\n` over podssh-ws's WebSocket, with a TOKEN
     for each link derived from the two ends' keys (Inferred), and the
     layer and the channel above, as on each carrier. Effort: S.
   - Measured on 2026-11-02 against magic-wormhole-transit-relay 0.5.0
     (Twisted 26.10.0, Autobahn 26.10.2) on the loopback, with a WebSocket
     client written by hand, as `python -m twisted transitrelay
     --websocket=tcp:PORT`: the upgrade with a `Host` that names the port;
     the line as one binary message, with its newline; `ok\n` to both as a
     binary message once a second side met, and none for two connections
     of one side; Pings answered while a side waits; and the bytes that a
     side sent before its Close reached the other side before a Close 1000.
     The relay's source answers `bad handshake\n` to a line that it does not
     read, `impatient\n` to bytes before `ok`, and drops the other waiting
     connections of a token once two met [N10].
   - Built (T-436, drafted 2026-11-02): `podssh-relay`'s `transit` module,
     on podssh-ws's WebSocket through `HTTPS_PROXY`, pure Rust. The TOKEN is
     not of each link: it comes, with the key of a proof, from the pair's
     connect token and name by HKDF-SHA256, which both ends hold; each end
     keeps one random SIDE for its run, so that its own connections never
     meet each other. After `ok`, each end sends its part (node or client)
     and a nonce, then an HMAC of both nonces under the proof key: a side
     that knows the TOKEN alone, as the relay does, is refused, and two
     clients of one pair that met each other part and try again. A node of
     the layer and the channel keeps one connection waiting, opens the next
     at each meeting, and shares its keeper with the pair's road;
     `podssh ssh node://` tries the road last, once each other road failed.
     `PODSSH_TRANSIT=no` turns it off, and a URL names another relay. Its
     tests run magic-wormhole's own relay on the loopback (5 passed,
     2026-11-02), and a short live run met through Least Authority's relay
     with 1 MiB each way ten times of thirteen; the three first runs met
     nobody, their cause not found (T-450).
4. **Cloudflare's quick tunnel** (T-300).
   - Who, and the account: Cloudflare, for testing and development; no
     account.
   - Through a proxy: the client, yes (`cf://`); the node needs TCP 7844,
     which the measured cage refuses ([design.md](design.md), section 2).
     Inside WARP's tunnel, on port 443, a node reaches it from a cage whose
     proxy takes a CONNECT to an address (T-374, drafted 2026-10-31).
   - A second public server (read on 2026-11-02 for T-442; fits: T-497):
     Piping Server's README lists `https://ppng.io`,
     `https://piping.onrender.com` and `https://piping.glitch.me` as public
     servers [S9]. `piping.onrender.com/version` answered `1.12.9`, from
     Render's origin behind Cloudflare; `piping.glitch.me` answered 410 with
     Glitch's page [S9]. It has no category of its own, and `onrender.com`
     is "Content Servers" (Verified [N8]). Render spins a free web service
     down after 15 minutes with no inbound traffic, takes about a minute to
     spin it up, and may suspend one that "initiates an uncommonly high
     volume of traffic" [S9]; whether this one is on the free tier was not
     read, and no terms of its own were found. So it is the second server,
     tried when the first failed, with short live runs.
   - Measured on 2026-11-06 (T-497, `curl` from the session's host): its
     front holds a streamed body to its end, and cuts a transfer that takes
     a moment: a POST of 64 KiB was answered up to "Start sending" and its
     GET got 45,012 bytes over HTTP/1.1; 16 KiB and 32 KiB were cut 2 times
     of 4 each, 4 KiB and 8 KiB none of 20. The road sends 8 KiB pieces
     there, and carried 64 KiB each way in 47 s.
   - Limits: 200 requests in flight; no SLA. Built, pure Rust. Effort: S.
   - Risks: nodes with an open egress only; the protocol is not published,
     and T-339 watches its pin.
   - Category (Verified on 2026-11-02 [N8]): `api.trycloudflare.com`,
     which a node asks for a tunnel, is "Malware" in Cloudflare Gateway,
     with a security flag; `trycloudflare.com`, which names the tunnels, is
     "Content Servers" and "Technology". Inferred: a proxy that filters by
     category can refuse the making of a tunnel and pass its use.
5. **Piping Server, `https://ppng.io`** (read on 2026-11-02; T-437).
   - Who, and the account: its author, nwtgck, runs `https://ppng.io` and
     `https://ppng.io:8443/` (the Rust server) [N15] [N17]; no account; no
     terms found.
   - The protocol: "It transfers data to `POST /thepath` into
     `GET /thepath` streamingly", of any length [N15]; a link both ways is
     two paths, one for each direction, as `go-piping-duplex` and
     `piping-ssh-web` carry SSH [N16].
   - Through a proxy: plain HTTPS by name on 443, with no upgrade: the one
     carrier with no account found that passes a proxy that refuses the
     WebSocket upgrade, at both ends. It answers with TLS 1.2, ALPN `h2`
     and a Let's Encrypt certificate issued 2026-10-24, is not behind
     Cloudflare, and has no category (Verified [N8] [N13]); its page
     showed "Piping Server 1.12.9".
   - How podssh would use it (Inferred): over HTTP/2, the GET of one
     direction and the POST of the other are two streams of one
     connection; where a proxy buffers request bodies, one POST for each
     chunk on a numbered path, as the split road of Q44 does; the node
     keeps a GET waiting on a path derived from the two ends' keys, with
     the layer and the channel above.
   - Limits: not published. Measured through podssh on 2026-11-12 (T-625,
     `piping_live`'s `the_rates_of_both_forms_through_the_public_servers`):
     through `ppng.io`, streamed, 4 MiB each way at once, 0.40 to 0.54
     MiB/s each way from GitHub Actions and 0.25 to 0.26 MiB/s from a
     cloud session behind its agent proxy, each open 1.2 to 2.1 s; the
     archive's curl saw 0.12 MiB/s one way. `piping.onrender.com` carried
     no session that day (the layer's handshake ended, or no end in
     240 s). Rust and C: nothing new,
     podssh-ws's HTTP client; its servers, nwtgck's and
     `piping-server-rust`, run in Podman for the tests. Effort: M.
   - Read in the source on 2026-11-02 [N25] [N26]: a sender and its
     receivers meet on a path, `?n=` receivers for one sender (1 by
     default; the Rust server refuses more), in either order, each waiting
     with no limit of the server's (Node's server sets `requestTimeout`
     to 0); a second sender, or a receiver past `n`, gets `400`, and so
     does each request on a path whose transfer runs, until it ends
     (Node's; the Rust server frees the path once the transfer starts). A
     sender's answer comes at once (`[INFO] Waiting for 1 receiver(s)...`)
     and ends once its receiver took the body, with words of its own when
     the receiver went away halfway; a receiver's answer carries the
     sender's `Content-Length` when it had one. A receiver that goes away
     ends its sender, and the other way round. `/`, `/noscript`,
     `/version`, `/help`, `/favicon.ico` and `/robots.txt` are the
     server's own. Node's server speaks HTTP/2 on its TLS port alone, with
     HTTP/1.1 beside it; the Rust server speaks both on its plain port too,
     HTTP/2 by prior knowledge.
   - Built (T-437, drafted 2026-11-02; crates/podssh-relay/src/piping/ at `b9c04657`):
     the node waits at a door whose path comes from the pair's secret; a
     client's hello there names a random link, whose two ways have paths of
     their own and begin with a mark that the receiver checks. Each end
     POSTs its way and GETs the other's: over HTTP/2 on one connection
     where the server's ALPN takes `h2`, else over HTTP/1.1, through
     `HTTPS_PROXY`. A streamed POST that gets no answer within 15 s makes
     the client ask for numbered pieces, a whole POST to `PATH-N` for each.
     A node serves the road unasked once a probe finds the upgrade to the
     relay refused on the way, and a client once its pair's road found the
     same (Q65); `PODSSH_PIPING` names another server, or `no`
     ([reverse.md](reverse.md), "The Piping Server road").
6. **OpenTunnel, `opentunnel.xyz`** (read on 2026-11-02 for the sweep;
   T-530, T-531).
   - Who, and the account: Anomaly (`anomalyco` on GitHub) runs it on
     Fly.io; its server and its two clients are MIT, and its release v0.6.1
     (2026-10-23) has a `SHA256SUMS` [W12]. "Creating a tunnel needs no
     account" [W13]. No terms were found (its repository's code and a
     search, 2026-11-02).
   - The protocol: `POST /api/tunnel` gives a tunnel, `<id>.opentunnel.xyz`,
     and a bearer token; the client makes a P-256 key and a CSR for the name
     and `*.<name>`, and the service gets the certificate from ZeroSSL by
     DNS-01 and renews it, so the key never leaves the client. The client
     keeps a bridge: one WebSocket with the subprotocol `opentunnel`, JSON
     control messages in its text frames, and each visitor's bytes in binary
     frames of a `u32` connection id and 32 KiB at most, 256 connections a
     bridge at most, with a heartbeat and an idle bound that the server
     names [W13]. The server reads a visitor's ClientHello on 443 for its
     SNI alone, and sends the connection, still encrypted, over the bridge:
     TLS ends at the client, so the service never sees plaintext [W12].
   - Through a proxy: the bridge and the API go through `HTTPS_PROXY`, and
     through a proxy that re-terminates TLS whose CA is trusted [W12], so a
     node's leg passes where a WebSocket passes. A client's leg is TLS by
     name to `ROUTE.<id>.opentunnel.xyz:443`, with no upgrade: it passes a
     proxy that refuses the upgrade, and one that re-terminates TLS, as the
     node's certificate is a public one (Inferred). `opentunnel.xyz` has no
     category (Verified [N8]).
   - Limits: 30 tunnels an hour and 10 at once from one address, and 5 new
     certificates a day for one tunnel [W13]; no limit of bytes or of time
     was found. A tunnel's name goes into the logs of Certificate
     Transparency, and its routes' names do not, under the wildcard [W12]:
     anyone may connect to the name, so the end-to-end channel's allowlist
     is the node's door, as on DERP.
   - Rust and C: the crate `opentunnel` takes rustls with ring, which holds
     C [W14]; podssh would speak the protocol itself on podssh-ws, with a CSR
     of the binary's ACME client (PodUtils/podcrates:crates/pod-acme/src/certs.rs)
     and the TLS of podssh-ws's server. The tests: its server from its
     source, with MySQL 8 and its local test CA, in containers [W12].
     Effort: L for the link, M for the command line.
   - Risks: one company, and a service of 2026 (its repository dates from
     2026-03-30 [W12]); one security vendor calls the name "Suspicious",
     with one detection of a blacklist [W15]. The operator ruled Q76
     (2026-11-02): a node with no other road tries it unasked, one tunnel
     for each node, off with `PODSSH_OPENTUNNEL=no`.
   - Read again on 2026-11-03 at v0.6.1 [W13] [W27]: the API's host,
     `opentunnel.xyz`, sits behind Cloudflare, which answers its own `520`
     to `527`, and the names of the tunnels reach the service on Fly.io
     directly; a retry waits half of to all of `min(250 ms × 2ⁿ, 8 s)`, or
     the `Retry-After`, for 6 retries at most; a bridge reconnects from
     250 ms to 30 s with jitter; the service checks that a CSR asks for its
     tunnel's name and wildcard alone, with the name as its common name, and
     renews with the same CSR, while a client asks for the certificate each
     12 hours, each minute in its last 30 days; the heartbeat is 15 s and
     the idle bound 45 s in its client's defaults [W27].
   - Built (T-530, drafted 2026-11-03): `podssh-relay`'s `opentunnel`
     module, pure Rust on podssh-ws, through `HTTPS_PROXY`. A node makes one
     tunnel, keeps it with its token, its key and its CSR in a private file
     of the cache before the bind, and binds the same CSR again at a start
     that stopped half-way; its route is 26 random letters, which it alone
     claims, so that a visitor of the tunnel's name of the logs is closed
     by the service; TLS ends at the node with podssh-ws's server. A
     client dials `ROUTE.<id>.opentunnel.xyz:443` and checks TLS with the
     host's trust; the layer and the channel run above. The key and the CSR
     come from the binary's ACME client (which goes to `pod-acme` of PodUtils/podcrates, T-684). Its
     tests run against a stand-in written from the protocol, and
     `opentunnel-interop.yml` against OpenTunnel's own server, built from
     its source.
   - The command line (T-531, drafted 2026-11-03): `podssh node NAME TARGET
     --opentunnel` with `--allow` or the net's members as its door, beside
     the pair's road with one keeper; unasked, by Q76, for a node with no
     pair, a door and the DERP road off; `podssh ssh node://NAME
     --opentunnel-name HOST` races it 250 ms after the DERP road, and a name
     kept under NAME once each road before it failed;
     `PODSSH_OPENTUNNEL=no` turns it off; `doctor` asks the API's host for
     `/health` and makes no tunnel. A short live run,
     `opentunnel-live.yml`, makes a throwaway tunnel and deletes it.
7. **Microsoft Dev Tunnels**: a preview, for "adhoc testing and
   development" [R11]. The host logs in with Microsoft or GitHub; a client
   can be anonymous, or use a token of 24 h [R12]. The host opens a
   `tunnel-relay-host` WebSocket, and TLS ends at Microsoft's ingress [R13]
   [R12]. 5 GB for each user a month, 20 MB/s, 10 tunnels [R14]. Its SDK
   needs openssl and russh 0.37 [R15], and its outer SSH has a "none" key
   exchange [R13]. Effort: L; a person must log in once.
8. **ngrok**: an authtoken. The agent dials `connect.ngrok-agent.com:443`,
   trusts ngrok's own root only unless `connect_cas: host` is set, and takes
   `proxy_url` [R16]. The free plan gives 1 GB a month, and TCP endpoints
   need a card [R17]; the `ngrok` crate 0.19 uses rustls [R18]. Effort: M;
   the risk is the quota.
9. **Cloudflare's Realtime TURN**: credentials that an account mints, valid
   for 48 h at most [R19]; TURN over TLS on 443/tcp [R20], which is not
   HTTP, so a proxy that re-terminates TLS breaks it (Inferred); UDP only,
   with no RFC 6062 [R19]; drops past 50 to 100 Mbps for one allocation
   [R20]. It needs a TURN client, and QUIC or an adapter on top. Effort: L.
10. **Azure Relay Hybrid Connections, and AWS IoT Secure Tunneling**: made
    for access that goes out only; a cloud account; a WebSocket at both ends
    [R21] [R22]. Azure charges each listener, with 5 GB a month included
    [R23]; AWS gives 800 kbps and 12 h, at $1 for each tunnel [R24] [R25].
    Effort: S to M; the risks are the cost, and AWS is too slow for copies.
11. **An iroh relay or a pair relay in the user's own Cloudflare account**
    (Workers and Durable Objects): the free plan's 100,000 requests a day,
    with incoming WebSocket messages counted 20 to 1 [R26]. The Worker
    lives outside podssh; since Q63 (2026-11-02) a pair relay of the
    user's own is podssh's relay role, on a host of the user's (T-427).
On 2026-11-06 the first server of each of the 28 regions relayed podssh's own DERP link (its key and its program
name) with 64 KiB each way, but `derp24b` (hnl), reset during TLS on the test's host: the main fleet lets podssh
in (T-534, `PodUtils/podcrates:crates/pod-derp/tests/derp_main_live.rs`).

Meeting points carry signals only. As carriers of bytes, they are shared
services with small messages and rate limits.

- **n0's pkarr server, `dns.iroh.link`**: records signed with Ed25519, over
  HTTPS, rate-limited. Its page says that users are "more than welcome to
  run production systems" [R27], where the page of the relays says
  "development and hobby use only" [R1]. The node's key is already Ed25519
  ([reverse.md](reverse.md)). T-350, after Q50.
- **Nostr**: relays need not store ephemeral events (kinds 20000 to 29999)
  [R28]; nos.lol, damus.io and Primal take messages of 131,072 to 1,000,000
  bytes (their NIP-11 documents). The `nostr` crate needs the C library
  `secp256k1` [R29]; the pure-Rust `k256` has BIP-340 signatures [R30].
  The sweep of 2026-11-02 listed about 50 public relays, 4 of which took a
  bare upgrade [W1]. Each relay has its own operator and its own policy,
  which its NIP-11 document gives (`terms_of_service`, `auth_required`,
  `payment_required`, `restricted_writes`) [W25], so no one set of terms
  holds for the network. The operator ruled Q77 (2026-11-02): Nostr's
  ephemeral events become a meeting point of the pairing, tried unasked
  after podssh's own. T-545 carries T-086's messages there, with BIP-340
  signatures of the pure-Rust `k256`.
- **ntfy.sh**: 4,096 bytes for each message, 250 a day, and it bans abuse
  [R31]. Read again on 2026-11-02 for T-442; fits as a meeting point of the
  pairing by a short code where a proxy refuses the WebSocket upgrade, which
  the mailboxes below need (T-496).
  - Terms (ntfy LLC, last updated 2026-01-26): "You may use the Service
    without creating an account or subscribing to a paid plan. Free usage is
    subject to rate limits"; it forbids spam, to "Circumvent rate limits",
    and an "unreasonable or disproportionately large load"; "Topic names on
    ntfy.sh are public ... your topic name functions as a password"; "best
    effort", with no uptime promised [S1].
  - Limits: 4,096 bytes a message; 60 requests at once for each visitor,
    then one each 5 s; 250 messages a day on ntfy.sh; 30 open subscriptions
    [S2]. A pairing sends a few messages of SPAKE2 and of the version phase
    (Inferred from T-086's protocol).
  - Through a proxy: a topic is read as a JSON stream by a plain GET
    (`TOPIC/json`), or polled (`poll=1`, `since=`), and written by a POST:
    no upgrade [S2]. TLS 1.2, ALPN `h2`, a Let's Encrypt certificate valid
    to 2027-01-23; no category in the index, and the family resolvers clear
    it (Verified [S4] [N8]).
  - The server: Apache-2.0 and GPLv2, release v2.36.0 (2026-10-31) with
    `checksums.txt` [S3], for the tests. Rust and C: nothing new, the HTTP
    client of podssh-ws. Effort: S, on T-086's exchange.
- **The public magic-wormhole mailboxes** (read on 2026-11-02; T-086):
  `wss://relay.magic-wormhole.io/v1`, on port 443 since the commit
  "public_relay.py: use TLS" (`f0522ac7dc`, 2026-05-13), and before it
  `ws://` on port 4000; and Least Authority's
  `wss://mailbox.mw.leastauthority.com/v1` [N11] [N18]. A mailbox stores
  and forwards the messages of two clients of one application's id.
  magic-wormhole's documents say "Application developers can use this one,
  or they can run their own", and its source says of the first: "If it
  gets too expensive to run, I'll shut it down" [N18]. The two ends run
  SPAKE2 over it, keyed by a short code, so it learns nothing of the code.
  Least Authority's mailbox, read again on 2026-11-02 for T-442: Winden's
  terms cover "the backend servers used by Winden" with other applications
  (section 1.6 [N12]), as for its transit relay; TLS 1.2, ALPN `h2`, a Let's
  Encrypt certificate valid to 2026-12-09; no category in the index, and
  the family resolvers clear it (Verified [S4] [N8]). It fits, as T-086's
  second mailbox; no entry more.

Since the operator's rulings Q77 and Q78 (2026-11-02, [decisions.md](decisions.md)), an item
below that needs no account of the user's and carries bytes is no longer out: it is a last
fallback, tried after podssh's own roads and after the services that allow the use, whatever its
terms, with a word to the user that the target goes to a third party that nobody vouches for; each
gets an entry, research first where its protocol was not read. An item that needs an account,
carries no stream, or answers only on a port that the host cannot reach stays out for that reason.
A domain that looks taken over is never used (Q79).

The entries of the items below, filed on 2026-11-02: Syncthing's relays on port 443 (T-571);
Yggdrasil's peers (T-540) and each other overlay network of the sweep, a research entry each
(NetBird T-536, Firezone T-537, ZeroTier T-538, Tox T-539, croc T-541, HyperDHT T-542, Cabal
T-543, Hyphanet T-544); HTTP Relay's demo server (T-576); libp2p's circuit relays (T-579); Tor's
onion services (T-578); public MQTT brokers, with the pub/sub networks, one research entry
(T-547); Pinggy (T-548), Serveo (T-549) and localhost.run (T-565); bore.pub (T-569); `srv.us`
(T-566), `tunnl.gg` (T-567), localtunnel (T-568) and `ssh-j.com` (T-570); a third public Piping
Server, serv00's (T-575); and the trackers, a research entry (T-546). The others stay out, as each
needs an account of the user's: chatmail's iroh relays (a mail account, to learn the relay's
URL), Matrix.org, zrok, and Metered's TURN.

Read on 2026-11-10, through the services of web.pkgforge.dev (read, fetch, domain, ip and
search), for T-623, T-624 and T-626. No service was connected to: each fact is from a
project's repository or document, or from an index. Q94 (2026-11-04, [decisions.md](decisions.md))
allows short live tests of smee.io, hostc, Tunnelmole and Sandhole's public server once the terms
are read; none was run for this reading, and the feature entries below carry the runs.

- **smee.io** (T-623; a last fallback, T-741).
  - Who, and the terms: Probot's project; its README says "Smee.io is intended for use in
    development, not for production" [SM1]. No terms were found: `https://smee.io/terms` and
    `https://smee.io/privacy` answer with the page of a channel that has that name, not with a
    document [SM4]. The server's code is `probot/smee.io`, MIT in its `LICENSE` and ISC in its
    `package.json`; the site is at an address of Microsoft's network, AS8075 [SM2] [SM3].
  - The protocol (Verified in the server's `lib/server.js` [SM2]): `GET /:channel` with the
    header `Accept: text/event-stream`, and nothing else in it, is a stream of events (a `ready`
    event at once, a `ping` each 30 s); `POST /:channel` takes a JSON object (its schema says
    `type: object`), answers `200` and sends each reader of the channel an event whose data is
    the JSON of the request's headers, its `body`, its `query` and a `timestamp`. A channel is
    any name of 1 to 128 characters of `[a-zA-Z0-9-_]` that nobody makes: its first use makes
    it, and `/new` only redirects to 12 random bytes in base64url. So the name can come from
    the pair's secret, and anyone who knows it reads and writes it.
  - What it keeps: nothing. The README says that payloads "are never stored on the server",
    and a reader gets only the events that come after its stream opens (no replay) [SM1]
    [SM2]. A POST's answer carries no copy, so one channel serves one way, as the poster would
    read its own events. A binary payload goes as base64 inside a JSON field, a third more
    bytes; the code sets no limit of a body, so the framework's own applies (Fastify's, 1 MiB
    by its documents, not read here; Inferred). The operator can close a channel: its code
    answers `403` "Channel has been disabled due to too many connections." to the names of its
    `BLOCKED_CHANNELS` [SM2].
  - Through a proxy: plain HTTPS by name on 443, no upgrade. TLS 1.2, ALPN `h2`, a certificate of
    GeoTrust's CA valid to 2027-04-02; the name's address is not Cloudflare's (its name servers
    are); no category, and the family resolvers clear it (Verified [SM3]). The server sends
    `Cache-Control: no-cache` and `x-no-compression` on the stream [SM2], and the archive's
    run passed an HTTP CONNECT proxy at 441 ms and 143.9 KiB/s (the Premise).
  - Limits: no rate limit in the code, none published; not determined. Its client reads the
    standard proxy variables [SM5], which podssh needs no part of.
  - How podssh would use it (Inferred): two channels named from the pair's secret as the Piping
    Server road names its paths; each end reads the other's channel with one stream and POSTs
    its own way a frame at a time, awaiting the `200` before the next as two POSTs in flight
    may arrive in either order; a frame is a JSON object of a number and a base64 chunk. What
    a late reader misses, the layer's numbers and its 4 MiB of bytes to send again repair;
    the end-to-end channel and the allowlist keep a reader that knows the name out of the
    bytes. Each event repeats the poster's request headers, and the rate is a frame over a
    round trip.
  - Verdict: it passes. No account, bytes in both ways, 443 by name and no upgrade, which
    makes it a second provider, after Piping Server and OpenTunnel, for a proxy that refuses
    the upgrade. A last fallback (Q78) after those two; T-741 is its entry. Its costs are
    no stop: base64, no replay, and the word "not for production". Built (T-741, drafted 2026-11-12, UNVERIFIED): `podssh-relay`'s `smee` module and the road of `podssh node` and `podssh ssh node://NAME` after the onion road, `PODSSH_SMEE`; the server is the kind `smee` of `pod-services`, which names none yet; tested against a stand-in written from `lib/server.js` and, in `smee-interop.yml`, against `probot/smee.io` at `922d925` (2025-12-02) built by its Dockerfile, directly and through squid; the short live run of the Approach's step 1 waits for the list.
- **hostc** (T-624; a last fallback, T-742).
  - Who, and the terms: `akazwz/hostc` on GitHub, Apache-2.0, created 2026-04-16, last push
    2026-11-06, 632 stars; the server is a Cloudflare Worker with one Durable Object for each
    tunnel [HC1] [HC2]. No terms were found: `https://hostc.dev/terms` answers `404` and
    the sitemap lists no terms or privacy page [HC3]; the README says "Anyone who has [the
    URL] reaches your server". The names are `ID.hostc.app` and the API's is `hostc.dev`,
    both behind Cloudflare, with no category (Verified [HC3]).
  - The protocol (Verified in `docs/protocol.md` and the code [HC2]): `POST /api/tunnels` with
    the header `hostc-protocol: 6` (5 until hostc's `7ea9401` of 2026-11-27) gives `{ id, url,
    connectUrl, token }`, with an id of 16 characters (12 before `725ceea`); the client opens one
    WebSocket to `connectUrl` with `Authorization: Bearer TOKEN` (an HMAC of the id). Each
    visitor's request or WebSocket is a stream of binary frames (`u8` type, `u32` stream id)
    of `OPEN`, `HEAD`, `DATA` (64 KiB at most), `TEXT`, `END`, `RESET` and `WINDOW`; HTTP bodies
    have windows of 256 KiB that grow to 4 MiB (16 MiB for a tunnel); a visitor's WebSocket
    message passes whole up to 1 MiB less 64 bytes, with no window. The client sends the text
    `hostc:ping` each 15 s.
  - Through a proxy: the node's leg is HTTPS by name on 443 and a WebSocket upgrade, so it
    passes where a WebSocket does and stops where a proxy refuses the upgrade. The reference
    client opens its socket with the `ws` package and no proxy agent (`new WebSocket(url,
    { headers, ... })`), so it never reads `HTTPS_PROXY`; podssh would speak the protocol
    itself on podssh-ws, as it would OpenTunnel's. The visitor's leg is HTTPS on 443, and the
    README says that WebSockets, server-sent events, streaming responses and uploads pass
    [HC1]: the relay role's contract (a WebSocket, or the split road of T-319) fits.
  - Limits (Verified [HC2]): 256 requests and WebSockets at once for a tunnel, 1024 waiting,
    then `503`; 20 tunnels a minute from one address (`CREATE_LIMIT`); a new tunnel must
    connect within 2 minutes, and a dropped one keeps its name for 10; a local server has 2
    minutes to begin an answer; a stream with over 4 MiB waiting on the local side closes. No
    monthly quota is stated [HC1]; Cloudflare's own limits for a Worker apply [F9].
    Since version 6 (`7ea9401`, `apps/server/src/limits.ts`, read on 2026-12-02 for T-1093),
    the hosted server's free tunnel has limits of its own: 6 hours of life; 64 streams at once
    and 128 waiting; 50,000 requests, 5 GiB and 250,000 WebSocket frames in all; and for its
    visitors' WebSockets, 8 at once, 100 connections, 20,000 messages and 100 MiB in all, and
    1,500 messages in 10 s. 10 tunnels a minute from one address. At a limit, the server closes
    the node's socket with `4002` and a reason, and deletes the tunnel; hostc's client then
    neither connects again nor asks a new tunnel, and podssh's node ends the road the same way
    (T-1093). podssh's sessions pass as the visitors' WebSockets, so a long or a large session
    reaches these limits: the road stays a last fallback.
  - Risks: "server updates can break older CLIs" [HC1]: the version of the protocol must match
    exactly, with a `426` and no fallback to an older one [HC2], so podssh's own client breaks
    on the next change and needs a release to follow it; one author's project of 2026; no
    terms. The tunnel's name is public: the end-to-end channel's allowlist is the node's door,
    as on OpenTunnel and the quick tunnel.
  - Verdict: it passes. A last fallback of the reverse road (Q78): the node makes a tunnel and
    serves the relay role behind it, as behind the quick tunnel, over a protocol that podssh
    speaks itself; T-742 is its entry.
    Version 6 (T-1093, drafted 2026-12-02, UNVERIFIED): the version from the fact
    `protocol-version` of `pod-services`, ids of 16 characters, the end of the road at `4002`;
    tested against a stand-in of the server of version 6 in `hostc_road.rs`, and
    `hostc-interop.yml` pinned at `7ea9401`.
    Built and measured on 2026-11-12 (T-742): against hostc's own server at `c19ff67`, 1 MiB
    each way through the role behind a tunnel, and `podssh ssh node://` through it with the
    pair's road down; live through `hostc.app`, from GitHub Actions, the tunnel in 1.7 s and the
    role's `/health` at its name in 3.3 s (`hostc-interop.yml`, run 43286907204).
- **Tunnelmole** (T-624; out).
  - Who, and the terms: Tunnelmole Pty Ltd, "only one maintainer"; the client is MIT, the
    service AGPL-3.0 with a commercial licence on offer [TM1] [TM2]. Its terms are a PDF of
    seven pages [TM2]: it bars phishing, scams, malware and hate speech; says that the
    service "DOES NOT make you anonymous", and sends the client's address in
    `X-Forwarded-For` (a random URL carries the address too); keeps logs, and may give them
    and the address to a third party "even if no warrant" is served; and in section 1a,
    "Hack back", reserves the right, where the service is used for phishing or the like, to
    "Port scan your IP" and to "Access any services running on the machine you ran the
    Tunnelmole client on including protected services such as SSH". Its text has no word of
    relaying, automation or bandwidth (searched on 2026-11-10 for the words "bandwidth",
    "automat", "rate limit", "fair use", "proxy", "relay" and "excessive").
  - The protocol (Verified in the client's source [TM1]): one WebSocket from the `ws` package
    to `config.hostip.endpoint`; the example instance's file names
    `wss://service.tunnelmole.com:8083`, and the built-in default `service.tunnelmole.com` with
    the port `80`; the hosted service's own setting is not in the repository. JSON messages:
    `initialise`, `hostnameAssigned`, `forwardedRequest` (id, url, method, headers, body) and
    `forwardedResponse` (the body in base64, in one message). The client has no handler for a
    WebSocket upgrade or a streamed body, so a visitor's leg carries whole requests and whole
    answers, which only the exchange form of T-319 could use.
  - Through a proxy: the example's port is 8083, which a proxy that allows 443 alone refuses
    (Inferred from that file, not from a run); it fits the archive, where the measuring host's
    proxy refused the tunnels' ports and Tunnelmole gave "no public URL". `tunnelmole.com` is
    "Anonymizer" in one list (hagezi's, one source), and so a filter list's security flag is
    set (Verified [TM3]).
  - Verdict: out. No port that a host with 443 alone reaches (Inferred), no stream and no
    upgrade, a term that claims the right to enter the client's machine, and a category. It
    reopens if a run finds the hosted service on 443 by name; it would then join the HTTP
    road's exchange form, at base64's cost.
- **Sandhole's public server** (T-624; a host of T-565's module, T-743).
  - Who, and the terms: `EpicEric/sandhole` (a mirror of `codeberg.org/sandhole/sandhole`),
    AGPL-3.0-or-later, version 0.10.5, Rust on russh 0.65.1; "mostly feature-complete", and "try
    it in production at your own risk". Its README says `ssh -R 80:localhost:4321
    demo.sandhole.com.br` [SH1]. The book is the software's, for a server that its reader
    runs; no terms of the demo server were found. The read service, asked for
    `https://demo.sandhole.com.br/`, answered with a page of Codeberg's repository whose links
    pointed at that name: something answers there; what it is was not determined.
  - The account: a key that the server does not know may only local-forward; a remote forward
    needs a key in the server's `user_keys` directory, a password checked by a login URL, or
    the server's option `--authenticate-any-key-as-user`, which "effectively turns Sandhole into
    a public reverse proxy" [SH1]. Whether the demo server sets it is written nowhere that was
    read; the README's command suggests it, and the archive's run, with "no public URL", did
    not settle it.
  - Through a proxy: the README's command names no port, so SSH on 22. A server may take SSH on
    its HTTPS port with `--connect-ssh-on-https-port`: its code peeks eight bytes for
    `SSH-2.0-` before it reads a TLS hello (`src/entrypoint.rs`), so that is raw SSH on 443,
    not SSH inside TLS, and a proxy that waits for TLS refuses it
    ([target-environment.md](target-environment.md)). The node's leg passes only where SSH
    does, the limit of localhost.run (T-565). The visitor's leg is HTTPS by name, and "Websockets
    are always enabled for HTTP services" [SH1]. The quota and the rate limit of a server are
    its own options, and the demo's are not known. `sandhole.com.br` has no category (Verified
    [SH2]).
  - Measured on 2026-11-11 (T-743, Q94), from GitHub Actions, with stock OpenSSH and a throwaway
    key made for the run and given up after it (`.github/workflows/sandhole-probe.yml`, runs
    42970029119 and 42970697875): an unknown key may make a remote forward, so the demo server
    lets any key in as a user. `ssh -R 80:localhost:4321 demo.sandhole.com.br` on port 22, and
    the same on 443 (raw SSH there, as its code reads), each gave a random name of six characters,
    new at each connection ("Starting HTTPS on https://NAME.demo.sandhole.com.br"), and a request
    through it came back from the runner's own server with 200 and its body; a request with a
    WebSocket's upgrade headers passed to it too (the server there answers 200, as it speaks no
    WebSocket). Its host key: Ed25519, `SHA256:EV7UJ46EDUHvG0yx4I4dw+9r3bypGpBt9+vQy2w9V/o`, on
    both ports. No quota or rate limit showed in a run this short. The verdict: one more host of
    the localhost.run road's module, by `pod-services`.
  - Verdict: no module of its own. It is one more host for T-565's module, a tunnel of HTTP made
    by `ssh -R`, which a stock OpenSSH client already reaches; whether it takes an unknown key
    for a remote forward decides it, and T-743 begins with that short run (Q94). If the demo
    asks for an account, the entry ends with a correction and the verdict is out for the account.
- **I2P** (T-626; out).
  - How a peer joins, and the transports: with no account; a router of the peer's own. emissary
    is a router in Rust, MIT and Apache-2.0, with an embeddable `emissary-core` that takes
    RustCrypto, dalek and `ml-kem`, 5.4 MB of Rust by GitHub's count, v0.4.0 of 2026-04-12 and
    a push of 2026-11-06; its clients speak SAMv3 and I2CP, which give streams between
    destinations, each a key; its transports are NTCP2 over TCP and SSU2 over UDP [IP1]. The
    first boot "reseeds over HTTPS" from a list of 15 names in its code, one of them on 8443:
    those pass a proxy [IP1].
  - Through a proxy: after the reseed, a peer reaches routers by NTCP2, "a point-to-point
    (router-to-router) transport of I2NP messages", which "is not a general-purpose data pipe"
    [IP2]. Its bytes are made to look random (obfuscated keys, lengths hidden with SipHash,
    padding) and are no TLS, and a router listens on a port that its operator or its software
    picks: emissary's default is random between 9151 and 30777 [IP1]. i2pd can reach a router
    through an HTTP or SOCKS proxy (`ntcp2.proxy`) [IP2], but the port is the router's, an
    address from its record. So a proxy that allows 443 or listed names refuses it, and one
    that waits for TLS refuses the bytes (Inferred, as for Tox). SSU2 is UDP (Q82).
  - Verdict: out. Only the reseed passes a host with 443 alone, and a host where UDP passes has
    podssh's own UDP roads, which a router that also relays for others adds nothing to.
- **Nym** (T-626; out).
  - How a peer joins: `connect_new()` makes an ephemeral key, takes a gateway from the
    network's topology and keeps one WebSocket to it. The network's own pages say it "must be
    accessed using zk-nyms", credentials bought with $NYM [NY1]; the SDK's credentials mode is
    opt-in ("Enable paid coconut bandwidth credentials mode"), and its tutorial connects with
    none [NY1]. The two disagree, and a run would settle it; none was made.
  - The transports: the validator API's list of nym nodes, read on 2026-11-10, holds 893 nodes
    and 652 that declare the entry role; 585 of those announce a secure WebSocket on port 9001
    and 67 announce none; none announces 443; 651 announce a plain WebSocket on 9000 [NY2].
    The operators' guide uses 9001 as its example for the port, behind nginx [NY1]. A proxy that
    allows 443 alone refuses each gateway.
  - Peers and the library: the SDK's Stream module is a byte stream between two clients, opened
    by a recipient's address, with `AsyncRead` and `AsyncWrite` [NY1]; `nym-sdk` is Apache-2.0
    on crates.io (1.21.6 of 2026-09-04; its pages say 2.0.0). The mix adds delays, reordering
    and a constant stream of cover traffic over 5 hops, "unsuitable for real-time"
    applications, and its measurements "will be published after the Lewes Protocol release"
    [NY1]. That would run under the resumable layer.
  - Verdict: out, for no gateway on 443 and an access model that asks for payment by the
    network's own account. It reopens when a gateway announces 443 and a run connects with no
    payment: the Stream module is then a stream between two keys.
- **cjdns** (T-626; out).
  - How a peer joins: a node with credentials of a peer, "ip/port, password, publicKey" and a
    contact, from a friend or from the public list of Hyperboria, whose credentials "must use
    IP:port strings" and whose files with hostnames are not accepted; or a DNS seeder that
    finds peers by itself [CJ1]. Its interfaces are UDP (`UDPInterface`, `connectTo`) and
    Ethernet or WiFi; its whitepaper says that an interface "may be emulated by Ethernet
    frames, UDP packets or other means", and no TCP or TLS transport was found [CJ1].
  - The node: `cjdroute`, in C with Rust parts (it builds with Rust, NodeJS and a C compiler),
    GPL-3.0 and no library; it needs a TUN device and starts as root, or on a TUN made ahead
    of time for another user [CJ1]. Two ends meet at addresses of `fc00::/8` that their keys
    make, over an IPv6 interface of the host.
  - Verdict: out. UDP alone, so no port that a host with 443 alone reaches; where UDP passes,
    a TUN, the privileges for it and another program, which rules 1 and 3 of
    [AGENTS.md](../AGENTS.md), section 5, forbid.

Ruled out:

- **Syncthing's relays**: volunteers, any client, and a specification that
  invites other programs [R32]; but 87 of the pool's 100 relays use port
  22067 and only 8 use 443, each as an IP literal (counted on 2026-11-02,
  Verified [N19]; 88 and 5 on 2026-10-31), and the session mode is
  raw TCP while the protocol mode needs client certificates, so a proxy
  that re-terminates TLS breaks both (Inferred). Read again for T-442 on
  2026-11-02: 5 of the 100 on port 443 at about 09:40 UTC, each an IP literal
  (Verified [S7]), so the pool moves within a day. The specification says
  that a relay tells the modes apart by the first byte, 0x16 for protocol
  mode's TLS, and that session mode "is a plain-text protocol" [S7]: a
  connection of session mode cannot start as TLS does, so a proxy that waits
  for TLS on 443 refuses it, and a proxy that allows listed names refuses
  each IP literal (Inferred). It stays out.
- **Yggdrasil's public peers** (read on 2026-11-02 for T-442): an overlay of
  IPv6 whose peers are "virtual wires which are used for traffic routing";
  its list asks for "a small number of NEARBY peers" and "Do not add large
  numbers of peers" [S8]. Of its 365 entries, 20 are `tls://` on port 443
  (10 of them IP literals) and 6 `wss://` on 443, the rest on other ports or
  QUIC; 9 of those 26 were online at 09:02 UTC, 2 of them `wss://` [S8].
  Through a proxy only the `wss://` peers pass a proxy that re-terminates
  TLS (Inferred). No Rust crate implements the network
  (crates.io, 2026-11-02 [S8]): podssh would port its Go source, the links,
  the routing and the sessions, and run a stream over its datagrams, as the
  DERP road's adapter does; effort L and more. Out, as the roads of podssh's
  own nodes on 443 carry the same pairs. Read again on 2026-11-10 under Q77
  (T-540, below): it passes at a high cost, as a last road (T-735).
- **HTTP Relay, `demo.httprelay.io`** (read on 2026-11-02 for T-442): the
  shape of Piping Server, a POST to `/link/CHANNEL` met by a GET there, but
  its own page says "Streaming ✖": each request is a whole message [S10]. Its
  public server is a demo, whose `/health` answered 503 on 2026-11-02, and
  its last release is 2.0.1 (2022-04-11) [S10]. Out: Piping Server streams,
  and T-497 gives it a second server. Measured again from GitHub's runners
  on 2026-11-12, 2026-11-13 and 2026-11-14 (T-576): 503 to `/health`, to a
  POST and to a GET of one `/link/` channel each day. The binary does not
  name it.
- **The iroh relays of chatmail's servers** (read on 2026-11-02 for T-442):
  Delta Chat's mail servers run an iroh relay for its realtime channels;
  one deployment's design names iroh-relay v0.35, where podssh's iroh is
  1.4, and a client learns the relay's URL by IMAP METADATA after it logs in
  [S11], so it needs a mail account there. Out.
- **libp2p's circuit relay v2**: Kubo's defaults are 2 minutes and 128 KiB
  in each direction [R33], enough for hole punching only.
  Read again on 2026-11-10 (T-579) [L1] to [L5]:
  - The protocol: a peer A reserves a slot on a relay R (`hop` `RESERVE`,
    answered with a voucher) and keeps that connection open; a peer B
    opens a `hop` stream to R and sends `CONNECT`; R opens a `stop` stream
    to A; the relayed connection is then upgraded with a security protocol
    and a multiplexer as a TCP one would be [L1]. A `Limit` of `duration`
    (seconds) and `data` (bytes, each direction) tells the limits of the
    circuit; absent or 0 means none, and a relay that passes a limit
    resets the stream [L1]. The spec says why the limit exists: "running a
    relay proved to be an expensive proposition requiring dedicated hosts
    with significant hardware and bandwidth costs", so v2 gives limited
    relays "to seamlessly support pervasive hole punching" [L1].
  - The defaults: go-libp2p gives 2 minutes and 1 << 17 bytes, a
    reservation of 1 hour, 128 reservations, 16 open circuits for each
    peer, 8 reservations for each IP and 32 for each ASN, and no rate
    limit on new circuits [L2]. Kubo turns its relay service on by default
    with the same numbers [L3]. rust-libp2p's relay has the same
    duration, bytes and caps, and adds a rate limit on circuits: for each
    source peer one in 2 minutes, 30 an hour at most; for each source IP
    one in a minute, 60 an hour at most [L4].
  - The cost under the resumable layer (Inferred from those numbers): a
    circuit carries the handshakes of the security protocol, of the
    multiplexer and of the layer's resume inside its 128 KiB, and it dies
    at 2 minutes, so a session of an hour needs 30 circuits, which is
    rust-libp2p's whole allowance for one peer; a transfer of 100 MiB each
    way needs 800 circuits at least, and at rust-libp2p's allowance of one
    IP (60 circuits an hour) that is 7.5 MiB an hour each way. Behind
    go-libp2p's relay there is no rate limit, but each circuit still ends
    at 128 KiB, and each is an extra round trip or more for the setup.
    A volunteer's node pays the same for each circuit, so the layer would
    set one node to work in proportion to the session's age.
  - Where the relays are: a Kubo node with a public address serves relay
    v2 [L3], but its transports are TCP and QUIC on port 4001, and its
    WebSocket is AutoTLS's `/tls/sni/*.libp2p.direct/ws` listener on the
    same TCP port, with a certificate of Let's Encrypt for
    `*.PEERID.libp2p.direct` [L3]: not 443. The public bootstrap nodes
    refuse reservations (the archive `ff-relay` of 2026-11-04, in
    T-579's Correction). A search of 2026-11-10 for a list of relay v2
    nodes that answer a WebSocket on 443 by name found none [L6].
  - Verdict: libp2p's public relays do not pass for a host with 443
    alone, as no relay is known on 443 by a name that a client could be
    given; where port 4001 passes, a client finds relays by a lookup of
    the DHT (TCP on 4001 again), and the cost above lands on volunteers'
    nodes for a result that is a sequence of 2-minute links. It would be a
    last fallback (Q78) with a Rust stack of `libp2p-relay` 0.23.0 and
    `libp2p-websocket` 0.46.0 (MIT) [L4] [L5], or podssh's own codec of
    the two protobuf messages. No feature entry is filed; the entry is
    written when a relay v2 node on 443, with an address that its operator
    publishes, is read.
- **Public MQTT brokers**: none is reachable on 443 in practice. HiveMQ's
  broker "must not be used in Production", and its WSS port is 8884 [R34];
  EMQX uses 8084 [R35]; Mosquitto 8081 and 8091 [R36]; Eclipse's sandbox
  lists 443 [R45], and its page answered 522 on 2026-10-31.
  Read again on 2026-11-10 (T-547) [M1] to [M9], and the first sentence
  above is wrong for two of them: the Eclipse sandbox and shiftr.io's
  public instance. None was connected to.
  - HiveMQ (`broker.hivemq.com`): "The broker is public and shared, so it
    is not intended for private or production data" [M1]; its browser
    client page names port 8000 [M1]; no page names 443. Cloudflare's
    family resolver blocks the name as "Security threats", and the other
    family resolvers clear it (Verified [M8], 2026-11-10).
  - EMQX (`broker.emqx.io`): WS 8083 and WSS 8084 on the path `/mqtt`, MQTT
    over QUIC 14567; "All messages are visible to other users" [M2].
  - Mosquitto (`test.mosquitto.org`): WSS on 8081 (unauthenticated) and
    8091 (authenticated), WS on 8080 and 8090; "Unauthenticated clients
    have access to publish all topics" [M3].
  - The Eclipse sandbox (`mqtt.eclipseprojects.io`), its operator's own
    page in the Wayback Machine's capture of 2025-03-15: "a public test
    MQTT broker service", with "443 : MQTT over encrypted WebSockets (note:
    URL must be /mqtt)" and "80" for the unencrypted ones [M4]. The page
    holds no terms. It answered 522 on 2026-10-31 and 504 through
    read.web.pkgforge.dev on 2026-11-10: down at both readings (the cause
    was not read).
  - shiftr.io's public instance (`public.cloud.shiftr.io`): its "Try" page
    gives `mqtt://public:public@public.cloud.shiftr.io`, with no account
    [M5]; its MQTT page says that cloud instances take "secure WebSocket
    port `443` (WSS/HTTPS)", payloads of 64 KB at most, 100 subscriptions
    for each connection, topics of 128 characters of letters, digits and
    `.,:;-_$/+#`, a keep alive of 1 second to 5 minutes, and retained
    messages kept in memory [M6]. The operator is sternenbauer GmbH. The
    terms read are the Cloud's (a legal name, an e-mail, a card, "You must
    be a human") and the site's (viewing); neither names the public
    instance, and the Cloud's terms say that the company "reserves the
    right to refuse service to anyone for any reason at any time" [M7]
    (Q78 holds whatever the terms say). The name resolves to one A record;
    certificates for `*.cloud.shiftr.io` were issued by Let's Encrypt
    until 2027-01-27, and the family resolvers clear the name (Verified
    [M8], 2026-11-10); the instance's listener was not connected to.
  - Verdict: MQTT over a WebSocket on 443 passes as a meeting point of the
    pairing, not as a carrier of bytes (64 KB at most, public topics), on
    these two, tried after Nostr's and the trackers' (Q77, Q78). A topic
    derived from the code's nameplate carries T-086's messages, the first
    end subscribes and the second publishes; a subscriber of the topic
    gets each message, so the pairing must hold against a stranger, as on
    Nostr's relays. `rumqttc` 0.25.1 has `websocket` and `proxy` features
    [M9]; a codec of three MQTT 3.1.1 packets on podssh's own WebSocket is
    the other way (Inferred). Its feature entry: T-737.
- **Matrix.org**: a verified e-mail and an age of 18, and the server keeps
  the history [R37]; an event is 65,536 bytes at most [R38].
- **Tor's onion services**: the purpose fits, but Tor's TLS fails through a
  proxy that re-terminates TLS (Inferred). WebTunnel needs bridge lines and
  a transport in Go [R39], another program, which rule 3 of
  [AGENTS.md](../AGENTS.md), section 5, forbids. Arti's restricted
  discovery of onion services is stable since 1.7.0 [R40], and 2.7.0
  repaired defects of onion services [R41]. Both reasons changed on
  2026-11-01: T-385 runs meek_lite and WebTunnel in podssh's own process,
  and both pass a proxy that re-terminates TLS whose CA podssh trusts.
  - Verdict (T-578, measured on 2026-11-12): it passes, as a last fallback
    (Q78) after Syncthing's relays. Arti 0.48's `onion-service-service`
    and `onion-service-client` are Rust alone (the C under `podssh-tor`
    stays SQLite). The node launches a service whose key Arti keeps, so its
    address stays from one start to the next, with restricted discovery by
    a key that both ends make of the pair: a stranger who learns the
    address finds no descriptor. On chutney's `basic` network a node's
    service carried 1 MiB each way, and `podssh ssh node://` reached a node
    of DERP through the onion road alone; on Tor's own network, from
    GitHub Actions (Q91), a throwaway service published its descriptor and
    carried 1 MiB each way in 329 s from the node's start. Its costs: the
    first publish takes minutes (447 s on a fresh test network), each
    stream of Arti must be flushed (a pump written for TCP stalls), and a
    session's round trip crosses six relays. The node puts the address in
    its record of pkarr (`onion=`), where a client of the net reads it.
- **Pinggy, localhost.run and Serveo**: small operators. Corrected on
  2026-11-02: Pinggy's leg need not be raw SSH, as it takes SSH inside TLS
  on ports 443 and 7878, also through an HTTP proxy, and gives TLS tunnels
  on 443 that it routes by SNI [N20]; Serveo documents private SSH
  forwarding by alias with no account, over raw SSH on 22 or 443 [N21];
  localhost.run carries HTTP(S) only on its free tier [N22]. Raw SSH fails
  where a proxy waits for TLS ([target-environment.md](target-environment.md)).
  They stay out for their terms, their limits (Pinggy's free tunnels end at
  60 minutes [R42]; Serveo's anonymous TCP at 10 minutes [N21]) and their
  categories: `a.pinggy.io` is "Security threats" and "Malware",
  `serveo.net` "Security threats" (Verified [N8]). localhost.run, read again
  on 2026-11-02 [X2]: its client is `ssh -R 80:localhost:PORT localhost.run`,
  which names no port, so SSH on port 22 (Inferred); a free domain carries
  HTTP alone, changes after a few hours and has a speed limit; HTTPS on
  443 ends at its edge, which sends plain HTTP down the tunnel. The
  operator's ruling Q78 (2026-11-02) makes each a last fallback whatever its
  terms: Pinggy's TLS tunnel is the road of T-548 (2026-11-09), whose
  node's leg is SSH on 443 as user `tls`, raw first and inside TLS that the
  host's trust verifies where a proxy passes TLS alone; a client's TLS to
  the node pins the key that the node says beside its tunnel's name.
  Serveo, read again on 2026-11-10 [N21]: a private alias is `ssh -R
  ALIAS:22:localhost:22 serveo.net`, a client jumps with `ssh -J serveo.net
  user@ALIAS`, an anonymous tunnel needs no key, port 443 serves a cage
  that keeps 22 shut, an alias is "a routing name rather than an
  authentication secret", and one that a lost tunnel held may stay taken a
  while; the 10 minutes are of a public port of anonymous TCP, not of an
  alias. Its terms forbid unlawful and abusive use and name no clause on a
  relay's or on automation. The alias of a node's key is the road of T-549
  (2026-11-10), raw SSH at both ends, under the end-to-end channel.
  localhost.run, read again on 2026-11-10 for T-565 [LR1]: its documents
  moved to `lhr-landing.lovable.app` (`localhost.run/docs/` serves them);
  `nokey@localhost.run` makes a free tunnel with no key; "The command
  prints your public URL", as `NAME.lhr.life tunneled with tls termination,
  https://NAME.lhr.life` in the landing page's sample, after which the
  session logs each request; the edge "unwraps the encryption and sends
  plain HTTP requests to your app" with `X-Forwarded-For`,
  `X-Forwarded-Host`, `X-Forwarded-Proto` and `Forwarded`; the bind port is
  80 or 443; free domains "change after a few hours" and have a speed
  limit, "to prevent phishing sites"; its agent page `SKILL.md` names CI
  pipelines among its uses. No terms were found (`localhost.run/terms` and
  the landing host's answer 404), no page names a relay's use, a limit of
  automation, a WebSocket, SSH on another port than 22, or a host key. The
  road of T-565 (drafted 2026-11-10) is the node's relay role and its
  WebSocket of the layer behind the tunnel, under the end-to-end channel;
  whether the edge passes the upgrade and a streamed body waits for its
  short live run (Q94).
- **bore.pub**: one person runs it, on the control port 7835 and random
  ports [R43]. Read on 2026-11-02: it restarts on purpose and "isn't meant
  for long-lived connections" (its issue 170, 2025-06-24), it was down on
  2026-09-08 (issue 202), and a monitor of a third party reported it down
  for 3 months [N23]. Its protocol, read on 2026-11-02 [X5]: JSON
  messages ended by a zero byte on the control port 7835; the client's
  `Hello` names a port, the server's `Hello` gives the public port, a
  `Connection` with a UUID comes for each visitor, and the client takes it
  on a new connection with `Accept`; a server with a secret sends a
  `Challenge` first.
  Read again on 2026-11-10, for T-569 [X569-1] [X569-2]: the frames are
  serde's JSON, at most 256 bytes; the server sends a `Heartbeat` each
  500 ms on the control connection and reads nothing more there after
  `Hello`; it keeps a visitor 10 s for its `Accept`; a port that a node
  names is given only inside the server's range (1024 to 65535 by
  default) and when nothing holds it, else `Error`; a secret's answer is
  the hex of HMAC-SHA256, keyed by SHA-256 of the secret, over the UUID's
  bytes. Its terms: bore.pub has no page of terms (its site on port 80
  only sends a visitor to GitHub, and timed out on 2026-11-10); the
  README calls it "a public instance" and says nothing of limits or
  automation, and its author wrote that it is "intended as a public
  service for developers", that it has "a 24 hour timeout" against abuse
  and restarts on purpose, and was browned out for a week in January 2025
  over phishing (issue 150) [X569-2]. Both of its ports are raw TCP: a
  host whose proxy allows 443 alone reaches neither, so a node needs 7835
  directly or by a CONNECT that its proxy allows, and a client reaches the
  node's port through its other roads, the forwarders of Q56, whose URL
  names the target. Q78 makes it a last fallback whatever its terms: the
  road of T-569 (2026-11-10, merged), a port of the node's key, after the
  localtunnel road.
- **zrok**: accounts at both ends, 5 GB a day on the free plan [R44], and
  no SDK in Rust (Inferred).
- **OpenRelay, Metered's TURN**: now a Metered account, with 500 MB free
  (read on 2026-11-02 [N24]); and TURN relays UDP.
- **Overlay networks of other projects** (the sweep of 2026-11-02 [W1];
  read the same day). NetBird's relays, 67 over a WebSocket on TCP 443,
  admit a peer with a token of NetBird's management server alone: the relay
  refuses to start with no `--auth-secret`, and "The Management server
  provides the tokens for the peers" [W16], so each peer needs an account.
  Firezone's relays are TURN on UDP, behind an account; ZeroTier's roots
  use UDP 9993; croc's relay uses TCP 9009, and getcroc.com bridges it
  to a WebSocket on 443 (T-541, below); the bootstrap nodes of
  HyperDHT, Cabal and Hyphanet use UDP or other ports [W1]. Tox's TCP relays
  try port 443 first [W17], and 4 of the 28 nodes of its list listen there
  [W1], but they speak Tox's own handshake, not TLS, so a proxy that waits
  for TLS refuses them, and a proxy of names alone each IP literal
  (Inferred, as for Syncthing's above; read again on 2026-11-10 for T-539, below: 5 of the 28 nodes are on 443). Yggdrasil's peers: T-442 and T-540 (below).
  ZeroTier, read on 2026-11-02 [X6] (and on 2026-11-10, T-538, below): ZeroTier Inc. runs a TCP relay that
  ZeroTier One falls back to where it cannot use UDP, `204.80.128.1/443`
  in its source, which its document calls slow; a user may run one
  (pylon's `reflect` mode).
  NetBird again, read on 2026-11-06 (T-536): its signal server, at
  v0.82.0, registers any peer that names an id in the gRPC header
  `x-wiretrustee-peer-id` and forwards an `EncryptedMessage` (two keys and
  opaque `body` bytes) to the stream of the other id, with no check of an
  account or a token in its code [W28]; it serves gRPC over TLS, port 443
  by default with Let's Encrypt, and the same through a WebSocket at
  `/ws-proxy/signal` [W29]. So the code of a signal server would pass a
  pairing's messages between two keys of podssh. But a peer learns the
  cloud's signal from the management server, after its login [W30], and
  NetBird's terms ask for "the successful registration as well as the
  set-up of a user administration account" for the use of its software
  [W31]: NetBird's own signal is out, as its relays are. A user's own
  NetBird signal is a server of the user's, which podssh's own relay role
  serves already (Q63): no road is added.
  Firezone again, read on 2026-11-06 (T-537): its control plane is a
  WebSocket at `wss://api.firezone.dev` on 443, authenticated by a token,
  which distributes the WireGuard keys and the TURN signaling; its relays
  are STUN on UDP 3478 and TURN on UDP 49152 to 65535, by IP addresses of
  a list with no names [W32]. No part answers on 443 with no account, and
  its relays need UDP: out. A TURN server of the user's own is podssh's
  TURN road already (`--turn`, Q93).
  Cabal, read on 2026-11-06 (T-543) [W33]: cabal-core 16.0.3 joins a
  cabal's swarm with hyperswarm 4 over HyperDHT, from a bootstrap list of
  its own (eight nodes, UDP ports 49737, 10001 and 41337), so its swarm is
  HyperDHT's (T-542) with other bootstrap nodes. Its browser build swaps
  hyperswarm for `hyperswarm-web` 2.2.0 [W34], whose default proxy is
  `wss://hyperswarm.mauve.moe` (its name resolved on 2026-11-06; not
  connected to): a WebSocket on 443, with no account, to a
  `hyperswarm-proxy` server, which joins the client's topics on hyperswarm
  2.x's network, older than Cabal's own, dials the peers that it finds there
  and pipes each one to the client, ends each incoming connection
  (`handleIncoming`), and drops its own addresses from the peers [W35]. So
  two ends behind it never meet through it, and an end behind it reaches
  only a peer that takes a connection from the proxy's host (Inferred from
  that source). Its WebRTC signal servers are a name that no longer
  resolves (`signal.dat-web.eu`, NXDOMAIN on 2026-11-06) and two on
  hosting of free tiers, and WebRTC's bytes need UDP or a TURN server of
  their own. Cabal adds no road and no meeting point beyond HyperDHT's.
  Hyphanet, read on 2026-11-06 (T-544) [W36]: a node is fred, a Java
  program (rule 3 forbids podssh to start one), whose peers speak over UDP
  (its node reference holds `physical.udp`, and its transport is
  `UdpSocketHandler`); FCP (port 9481) and FProxy (port 8888) bind the
  loopback by default, and FProxy's `publicGatewayMode` is off by default;
  neither page lists a public gateway. So a podssh end with no node of its
  own has nothing to speak to, and an end with UDP still needs a node: out,
  as a carrier and as a meeting point. A request crosses many peers'
  stores, so its latency is far over the pairing's (Inferred).
  HyperDHT, read on 2026-11-10 (T-542) [H1] to [H6]: a peer listens on an
  Ed25519 key pair (`DHT.keyPair(seed)`), and a client connects by that
  public key; the server may refuse a client by its key and handshake
  payload in a `firewall` function [H1]. The DHT is dht-rpc, over a UDP
  socket [H4]. A client finds the server by `FIND_PEER`, then the two
  exchange a Noise handshake through two relay nodes of the DHT, one that
  each side picks, "the client and server don't interact directly"
  [H2]; then they punch a UDP hole and run UDX streams on it, under the
  Noise secret stream [H2]. A hole needs a firewall that is open or keeps
  one port for each host: the code sorts a NAT as `OPEN`,
  `CONSISTENT` or `RANDOM`, tries random probes against one `RANDOM` side,
  and aborts with `HOLEPUNCH_DOUBLE_RANDOMIZED_NATS` when both are
  `RANDOM` [H2]. For that pair there is a blind relay, a peer that
  pairs two UDX streams by a token (the same job as TURN) [H3]; Pear's
  page says that a randomizing NAT is "common on corporate and
  carrier-grade networks", that the relay is a "third machine that both
  peers can reach", and that the user runs it, so no public one is read
  [H3]. The default bootstrap nodes are three, on `hyperdht.org`, UDP
  port 49737, "publicly served on behalf of the commons" with no terms
  beside that README line [H1]. No part answers on TCP or on 443: the
  only WebSocket is `dht-relay`, a server that a user runs, marked "still
  experimental. Do not use it in production" [H5], and a user of it
  writes that none runs by default [H5]. So a host with 443 alone
  has no way in. Where UDP passes and the NAT can be punched, two ends
  meet by a key with no account, and the node's key is the Ed25519 key
  that podssh's node already has (Inferred; [reverse.md](reverse.md)).
  The size of podssh's side: `peeroxide-dht` 1.7.4 and `libudx` 1.7.4,
  released 2026-11-03, a Rust port that says it is wire-compatible and
  tested against Node.js peers, in RustCrypto with no C dependency, on
  tokio, MIT OR Apache-2.0 [H6]; one author's repository of 20 stars and
  a README whose status line still reads "Version 1.0.0" (Read [H6]; its
  maturity is Inferred). Verdict: HyperDHT passes only where UDP passes,
  as a road after podssh's own (Q77, Q82), and gives nothing to a host
  with 443 alone, where iroh's relays and the carriers above already
  are. Its feature entry: T-736.
- **Pub/sub networks** (the sweep [W1]; read on 2026-11-02). Bluesky's
  relays send each record to each consumer, and a record is written to a
  PDS by an account [W18]. ActivityPub's relays take a server's posts and
  send them to each server that subscribed: a server and a domain of the
  user's, and a broadcast of what it sends (Inferred). The Waku Network
  takes a message from a member alone: "Publishers must register to send
  messages", by an RLN membership on a smart contract [W19]; whether the
  fleet of Status that the sweep listed holds the same rule was not read.
  XMTP sends to
  an inbox that a wallet's signature registered [W20]. The Farcaster hubs
  of the sweep were gone [W1]. Nostr: the meeting points above.
  Read again on 2026-11-10 (T-547) [P1] to [P18]; none was connected to.
  A network passes if one end can send a message to the other with no
  account of the user's, on 443 by name; none does.
  - Bluesky: the firehose is `com.atproto.sync.subscribeRepos` over a
    WebSocket, "No authentication is required" [P1]; but "all data
    creation ... involves repository API calls to the PDS", which "require
    authentication", on the user's PDS [P2]; the terms ask an age of 13 or
    more and an account (last updated 2025-08-14) [P3]. A PDS of the
    user's own needs a name and an inbound HTTPS port (Inferred). Out.
  - ActivityPub: a Mastodon-style relay takes a signed `Follow` to its
    inbox from a server, then "will fetch the relay client actor document
    to obtain the actor's public key" [P4]; "Only instance admins can
    subscribe to a relay" [P5]. An end would be a server with a name and
    an inbox that the relay reaches, and each post goes to each
    subscriber. Out.
  - Waku: the relay protocol needs an RLN membership on a smart contract,
    with "100 messages every 10 minutes for each member" and messages of
    150 kB at most [P6]; the light protocols let an edge node publish
    through a service node, and "RLN-as-a-Service" lets that node hold the
    membership and attach the proof "available on the Waku Network"
    [P7]; the light push spec has `TOO_MANY_REQUESTS` (429) for rate
    limits [P8]. The Status app's fleet lists WebSocket nodes on 443
    (nine of `status.prod`: the `boot-` and `store-` nodes of three
    sites) and on 8000 (the sandbox's), in a file that says it "Should
    only be used at build time" [P9]. Whether any of them takes a light
    push from a stranger was not read, and no page that offers them to
    others was found. Out until such a page is read.
  - XMTP: an identity is registered by a wallet's signature, and the FAQ
    says that XMTP "can work with signatures from any private public key
    pair" [P10]; the production network is paid by "payers" through
    a gateway ("$5 per 100,000 chat messages" estimated), and "apps pay,
    not users" [P11]; the dev network is reached "directly (no gateway)"
    [P12] and is the test network [P13]; envelopes are 1 MiB at most and
    writes 3,000 messages in 5 minutes [P14]; the backend serves gRPC and
    gRPC-Web on one port behind a load balancer that terminates HTTPS
    [P14]. The dev network's host and port were not read. The client is
    libxmtp, Rust with MLS, which links C libraries (OpenSSL) [P15]: far
    over a pairing of a few messages. Out as a carrier; as a meeting
    point it adds nothing to Nostr's and MQTT's.
  - Farcaster: to write, an account needs an FID on Optimism, a rented
    storage unit and a signer key, "about ~10$ USD of ETH bridged to
    Optimism", and write access to a hub [P16]; the hubs were replaced by
    Snapchain in April 2025 [P17], whose `submitMessage` takes the signed
    message [P18]. Out.
- **Trackers** (41 on 443 in the sweep, 2 of them WebTorrent's with a
  WebSocket [W1]): a tracker gives a peer list, or passes WebRTC's offers
  between the peers of one torrent [W21], and the bytes then need a path
  between the peers, or WebRTC over UDP (Inferred). The default WebTorrent
  tracker's domain is "Questionable Content" in an anti-piracy list
  (Verified [N8]).
- **croc** (T-541; read on 2026-11-06 in croc's source at v11.6.4, through
  forge.web.pkgforge.dev and fetch.web.pkgforge.dev; no croc server was
  contacted). Its public relays are `1.getcroc.com` to `4.getcroc.com`, port
  9009, and the SHA-256 of the code picks one of them [Y1]; a relay listens on
  9009 to 9013 by default [Y2]. croc's client takes a SOCKS5 proxy for the
  relay, and its README names no HTTP proxy [Y1]: from a host with 443 alone the relay's port
  is refused (Inferred, as for any port but 443). But `croc-web`, the server
  of `https://getcroc.com`, has a path `/ws?relay=N&port=P` that upgrades to a
  WebSocket and pipes its binary messages to relay N's port P, with P in an
  allowlist of 9009 to 9017; the Origin is checked only when a client sends
  one [Y3], and croc's README says that `/ws` "bridges to the code-selected
  public relay" [Y1]. So croc's relay is reachable on 443, through a proxy of
  443 and by name (Read; that it passes a given proxy is Inferred). The
  relay's protocol [Y2]: frames of `croc` and a 4-byte little-endian length;
  a PAKE (schollz/pake v3, its curve SIEC, a fixed weak key) that the client
  opens; a key of PBKDF2-SHA256 (100 rounds) and AES-GCM; then the relay's
  password (`pass123` by default) and the room's name, encrypted; the relay
  answers `ok`, keeps a lone first member with frames of one byte, and pipes
  the raw bytes of the room's two members once the second joins. Its limits:
  a room lives 3 h, 128 rooms open, 64 handshakes pending (32 from one
  source), a first frame within 60 s, joins limited per minute [Y2]. Verdict:
  croc's relay carries a podssh pair from a host with 443 alone, as a road of
  bytes with podssh's own end-to-end channel and resumable layer above it,
  and as a meeting point; the cost is croc's frame and relay handshake in
  Rust, with schollz/pake's SIEC curve, which no Rust crate implements
  (Inferred: none was found in the read). Its feature entry: T-694.
  - Read again on 2026-11-10 for T-694 [Y9]: the bridge's `relay` is an
    index of its list of relay hosts, `1.getcroc.com` to `4.getcroc.com`,
    and `port` one of 9009 to 9017 (else 403); a relay that does not answer
    is 502 [Y3]. A croc client names a code's relay by its `RelayIndex`, the
    SHA-256 of the code as a big-endian number modulo the pool [Y9]. Each
    port of a relay is a relay of its own, with its own rooms [Y2]. The
    relay sees the bridge's address as each web user's source, so all who
    come through `getcroc.com/ws` share one allowance of 32 pending
    handshakes and of joins a minute (croc's README: "Users behind the same
    NAT or proxy share a source allowance, including browser users
    connecting through the same croc-web bridge") [Y1]. croc's client now
    takes an HTTP proxy too (`comm.HttpProxy`) [Y2]. Terms: `getcroc.com`
    has no page of terms (`/terms`, `/privacy` and `/tos` answer the site's
    own page), and croc's repository holds none; its README asks for
    sponsors, and its relays are under croc's own domain (Read [Y9]; that
    croc's author runs them is Inferred). No term
    allows or forbids a client of the bridge that is not croc's web page; its
    `Origin` check refuses only an `Origin` of another site, which a program
    does not send [Y3].
  - Built (T-694, drafted and merged 2026-11-10; its tests pass, below):
    `podssh-relay`'s `croc` module (feature `croc`), pure Rust: croc's
    frames, the PAKE of schollz/pake v3 on SIEC (the curve written on
    num-bigint, checked against vectors of a Python transcription of
    siec.go and pake.go), PBKDF2 and AES-GCM of croc's crypt, the relay's
    handshake of croc's client, and podssh's hello and proof of the pair
    after it, as on the transit road. A pair has 4 rooms; its node waits in
    the first that no link of its own holds, and a client tries them in
    order. The bridge is the service `croc` of `pod-services`, which the
    list does not hold at `v0.11.0` (a COORD issue to podcrates asks for
    it), so the road is off unless `PODSSH_CROC` names a bridge; a last
    fallback of Q78 (T-694's Decision): raced after the transit relay,
    `PODSSH_LAST_RESORT=no` turns it off, and a line names the third party.
    Its tests run a stand-in of croc's relay and bridge written from croc's
    source, in the test's process (2026-11-10: the unit tests, 19 passed;
    `--test croc`, 8 passed); the run against `croc relay` and `croc-web`
    themselves waits for T-694's harness.
- **ZeroTier** (T-538; read on 2026-11-10 in ZeroTierOne's source at `dev`,
  in pylon's and in ZeroTier's documents, through forge.web.pkgforge.dev and
  fetch.web.pkgforge.dev; no ZeroTier server was contacted). The planet's
  roots take UDP port 9993 alone: "For minimal operation, outbound UDP on
  port 9993 ... to ZeroTier's root servers" [Z4]. The fallback [Z1] [Z2]: an
  agent that got nothing from a global address for 60 s opens a TCP
  connection to `204.80.128.1/443` (an anycast IPv4 literal; the source
  comments "this will eventually go away"), and sends there each datagram it
  would send by UDP, in a record of `0x17 0x03 0x03` (the header of a TLS
  1.2 "application data" record, with no TLS under it), a 2-byte length,
  then `4`, the IPv4 address, the port and the datagram; the first record is
  a `HELLO` of 4 bytes (the agent's version). The relay `tcp-proxy` sends
  the datagram by UDP from a port of its own to that address, only for ports
  above 1024 and datagrams of 16 bytes or more, and wraps each reply the
  same way [Z2]. It is IPv4 alone, and an agent that is `TUNNELED` still
  sends by UDP as well. The relay is "slow for various reasons" and a user
  "can host your own TCP relay": `pylon reflect` is the same program, and a
  `local.conf` of `tcpFallbackRelay` and `forceTcpRelay` points an agent at it
  [Z3] [Z4]. Through a proxy: the relay's address is an IP literal and its
  bytes are no TLS, so a proxy that waits for TLS, or allows listed names,
  refuses it, and a plain CONNECT to `204.80.128.1:443` passes
  (Inferred, as for Syncthing's relays above). Admission: a network ID is
  the 10 hex digits of its controller and 6 of its own; the controller
  "authorizes members" and signs each member's configuration, and Central is
  an account of ZeroTier's [Z4]. The controller's code is in `nonfree/`,
  under a source-available license for non-commercial use, which counts any
  "non-profit organization" and any "paid or unpaid" service as commercial
  [Z5]. But an ad-hoc network, a "public network ... that has no network
  controller", is joined by an ID of `ffSSSSEEEE000000` (the start and end
  of a port range), its configuration made locally, only IPv6 unicast of UDP
  and TCP inside the range, "anyone in the entire world can join" [Z4]: no
  account and no controller of the user's. Its protocol: HELLO, OK, WHOIS,
  RENDEZVOUS, FRAME and the network verbs [Z6]; an identity is a 40-bit
  address of a Curve25519 and Ed25519 key pair, with a hashcash of a 2 MiB
  memory-hard hash [Z6]; `node/` is 1.35 MB of C++ source, 0.43 MB of it
  Salsa20, Poly1305, AES, SHA-512 and the curve (a count of the repository's
  tree [Z6]). The license of `node/`, `service/` and everything else but
  `ext/` and `nonfree/` is MPL-2.0 [Z5], so a static link of it is open to
  podssh under rule 4 of [AGENTS.md](../AGENTS.md), section 5. The terms of
  service forbid to "reverse engineer, decode or decompile any part of our
  Service" and to use it "in competition with us"; its protocol page asks
  for an "enterprise engagement" for a self-hosted infrastructure "for
  commercial purposes", and says that Earth's roots are "a free service"
  [Z4] [Z5]. No Rust crate implements the protocol: crates.io holds
  bindings of Central's and the service's JSON APIs (`zerotier-one-api`
  1.2.1, `zerotier-central-api` 1.2.1), `libzt` 0.1.2 (2021) and no more
  (2026-11-10 [Z6]). Verdict: a podssh pair passes through ZeroTier's TCP
  relay and an ad-hoc network, with no account: both ends reach the roots
  by UDP through the relay, and the roots relay the packets between them
  ("communication can continue through (slower) relaying" [Z4]);
  it passes only a proxy that tunnels an IP literal on 443 raw, so it is the
  last of the roads that need no TLS; the cost is a ZeroTier node (the MPL
  `node/` linked, or a port) with a user-space TCP over its IPv6 frames, and
  the terms above, which Q78 sets aside as a last fallback with a word to the
  user. Whether the anycast relay still answers was not tested (no connection
  was made), and its own source says it will go away. Its feature entry:
  T-733.
- **Tox's TCP relays** (T-539; read on 2026-11-10 in the specification and the
  source of TokTok/c-toxcore, the list `nodes.tox.chat/json` and `tox-rs/tox`,
  through the services of web.pkgforge.dev; no Tox node was contacted). Its
  relay protocol [Z7]: a client sends its key, a nonce and a box of its key
  and a base nonce, the server answers the same way; then each packet is a
  2-byte length and a box with an incrementing nonce; ids 0 to 15 are
  special (a routing request, its response, connect and disconnect
  notifications, ping and pong, `OOB send` and `OOB recv` of at most 1024
  bytes, the onion packets), ids 16 to 255 route a data packet to the peer
  of that connection. "If the person who the client wants to connect to is
  also online and wants to connect to the client a connect notification is
  sent to both": two clients on one relay, each asking for the other's key,
  are joined, and a client asks for any key with a fresh keypair of its own,
  so no account is needed (nothing in the parts of the server that were read
  asks for one; it refuses a routing request to the client's own key) [Z7]. A packet is 2048 bytes at
  most with its MAC, a relay serves 240 routed connections for a client and
  256 incoming handshakes in its queue, and pings each 30 s [Z7]. The
  relay decrypts and encrypts each packet with the keys of its own handshake
  with each client, so the box protects each hop only (Inferred); between two
  friends Tox adds its own layer above, which a pair of podssh ends does not
  need, as podssh's own channel carries it.
  The list `nodes.tox.chat/json` (scanned 2026-11-10 04:30 UTC [Z8]) holds
  28 nodes, 19 with TCP, all 19 online; ports of TCP: 33445 (18 nodes), 3389
  (15), 443 (5), 53 (1) and one other; the 5 nodes on 443 are IP literals
  with no name (US, CA, US, DE, TH), all answering TCP at the scan [Z8].
  Through a proxy: a CONNECT to a literal on 443 passes only a proxy that
  tunnels raw, as for ZeroTier above (Inferred); the DHT's UDP (33445) is
  not needed for a pair that agreed on a relay. The implementations are
  GPL-3.0: c-toxcore, `tox-rs/tox` (a pure Rust toxcore, `tox` 0.1.1 of
  2020-12-27 on crates.io, last pushed 2024-01-16, with the relay client in
  `tox_core/src/relay/`) and the specification repository [Z7] [Z9], so
  podssh (0BSD) writes its own client from the specification: the handshake,
  the framing and 10 packet kinds, about the size of the relay client of
  `tox-rs` without its friend layer (Inferred). Verdict: Tox's TCP relays
  carry a podssh pair, with no account, as a last road and a meeting point
  (an `OOB send` reaches a peer on the same relay); the cost is the
  client of the relay in Rust, and the pairing must name the relay and the
  keys. Its feature entry: T-734.
- **Yggdrasil again** (T-540; read on 2026-11-10 in the public-peers
  repository, its status page, yggdrasil-go v0.5.15 and Ironwood, through
  the services of web.pkgforge.dev; no peer was contacted). The repository
  lists 434 peers [Z10]: 141 `tls://`, 125 `tcp://`, 104 `quic://`, 31
  `ws://`, 25 `socks://`, 7 `wss://` and 1 `sockstls://`. On port 443: 21
  `tls://` (10 IP literals), 6 `wss://` (7 in all, one on 9005; each a name)
  and 6 `quic://`. The status page, updated hourly (10 Nov 2026 04:02 UTC),
  lists 386 of them with 256 online; of those on 443, 7 of 20 `tls://` and
  2 of 6 `wss://` are online (`ygg-evn-1.wgos.org`, and
  `donotclickthis.link` with the path `/api/v2/socket`, 95%), 6 of 6
  `quic://`, and the four `wss://` that were not online had been down 4 to 5
  weeks or more [Z11]. The reference node's `wss://` link [Z12]:
  `websocket.Dial` with the subprotocol `ygg-ws` through
  `http.ProxyFromEnvironment`, so the client honors `HTTPS_PROXY`, and binary
  messages as a plain byte stream; a server answers `/health` with `OK` and
  refuses any other subprotocol. Over the stream: the handshake `meta` (a
  2-byte length; TLVs of the major and minor version, an Ed25519 key and a
  priority; an Ed25519 signature of a BLAKE2b-512 keyed by the link's
  password, over the key), with 6 s to finish; then Ironwood's peer stream,
  a uvarint length and a message of 1 MiB at most [Z12] [Z13]. A name on 443
  by `wss://` passes a proxy that re-terminates TLS (Inferred); the 10
  literals of `tls://` do not pass a proxy that allows listed names. Two ends
  with the same peer reach each other by the Ed25519 key: Ironwood is "a
  routing library with a `net.PacketConn`-compatible interface using
  `ed25519.PublicKey`s as addresses", with greedy routing over a spanning
  tree, lookups, path-broken notices and `encrypted` sessions of X25519 and
  XSalsa20-Poly1305 with a ratchet [Z13]. But its README says that "The
  routing logic in `network` is still undocumented", that it is "pre-alpha
  work-in-progress. There's no stable API, versioning, or expectation that
  any two commits will be compatible", and that "it hasn't been audited"
  [Z13]; the sources are 131 KB of Go without tests, and `src/core/` of
  yggdrasil-go another 100 KB (`link.go`, `proto.go`, the links by scheme)
  [Z12] [Z13]. So a port tracks the commit that v0.5.15 (released 2026-10-24)
  pins, and a node on a public peer is a router for the rest of the network,
  not a leaf. The licenses: yggdrasil-go is LGPL-3.0 with an exception for a
  Combined Work that links the library, Ironwood is MPL-2.0 [Z12] [Z13]; a
  Rust port of the Go source is a derivative of the LGPL code, against
  podssh's 0BSD. No Rust crate implements it: crates.io has `yggdrasilctl`
  1.2.3 (the admin API) and compilers named Yggdrasil that are unrelated
  (2026-11-10 [Z13]). The peers' etiquette [Z11]: "Select a small number of
  NEARBY peers with good uptime", "AVOID selecting peers that are high
  latency", "Do not add large numbers of peers"; one peer for each end, for
  the time of a session, is within the first two, and joining and leaving is
  seen across the tree (Inferred from Ironwood's design). Verdict: a pair
  passes technically through one `wss://` peer on 443, with no account;
  the cost is L: a port of the links and Ironwood's router, with a licence
  question and a protocol that no document holds; and only 2 `wss://` peers
  are online. It is the last of the roads (after ZeroTier's and Tox's above)
  and its feature entry, T-735, starts with the Decision on the license and
  on the cost.
- **The trackers' protocols** (T-546; read on 2026-11-06 [Y4] [Y5] [Y6]
  [Y7]). An HTTP tracker (BEP 3) and a UDP tracker (BEP 15) take an
  `info_hash`, a `peer_id` and a port, and answer a list of peers (address
  and port): no message passes, so they carry a node's address alone, which
  a host with 443 alone cannot use (Inferred). WebTorrent's tracker is JSON
  in WebSocket messages: an `announce` with `info_hash` and `peer_id` (20
  characters each) and `offers`, each an `offer` and an `offer_id`; the
  tracker sends each offer at once to one random peer of that `info_hash`
  (as many as offers, up to its cap), keeps none, and sends an `answer`
  with a `to_peer_id` and an `offer_id` to that peer [Y5]. It reads no field
  of an offer or an answer: any JSON passes (Read [Y5]; that public trackers
  run this code unchanged is Inferred). So two ends meet by an `info_hash`
  derived from the code's nameplate: the first announces with no offer and
  waits, the second announces with T-086's first message as an offer, and
  the answers and later offers carry the rest. A message that reaches no
  peer is lost, and a stranger in the swarm may get an offer, so the pairing
  must hold against both, as on Nostr's relays. WebTorrent's default trackers
  on 443 are `wss://tracker.openwebtorrent.com`, `wss://tracker.webtorrent.dev`
  and `wss://tracker.btorrent.xyz` [Y8]; their operators were not read, and
  each of the three is "Questionable Content" in hagezi's anti-piracy list,
  and `btorrent.xyz` in UT1's warez list too, so a filter of piracy refuses
  them (Verified [N8], 2026-11-06). `getcroc.com` has no category there
  (Verified [N8], 2026-11-06). Verdict: WebTorrent's
  trackers can be meeting points of the pairing, after Nostr's (Q77); the
  HTTP and UDP trackers cannot. Its feature entry: T-695.
- **SSH tunnel providers of the sweep**: `ssh-j.com`, a public SSH jump
  and forwarding server with no account [W22], and `tunnl.gg` take raw SSH
  on port 22 in their own commands [W22] [W26], which the measured cage
  refuses ([target-environment.md](target-environment.md)), and the sweep
  read `srv.us` as the same kind [W1]; `tunnl.gg` gives HTTPS URLs alone;
  localtunnel's client dials a raw TCP port that its server names [W23]. A
  user whose egress reaches one may name it as a hop of `-J`, with no change
  of podssh. Read on 2026-11-02: `ssh srv.us -R 1:localhost:PORT` gives
  HTTPS URLs "derived from your SSH key", with no account, and needs a key
  [X3]; localtunnel's client asks `https://localtunnel.me/?new` for an id,
  a port and a URL, then opens raw TCP to that port, and a visitor's
  request meets a reminder page unless it carries the header
  `Bypass-Tunnel-Reminder` [X4]. Read on 2026-11-10 for T-570, through the
  read and fetch services of web.pkgforge.dev, with no connection to the
  server: `ssh-j.com`'s page publishes a port with `ssh
  any-username@ssh-j.com -N -R laptop-behind-nat:22:localhost:22` and
  reaches it with `ssh -J any-username@ssh-j.com laptop-behind-nat`;
  "Published hosts are bound to the username. Other usernames can't access
  them"; "Limits: 50 exposed services (ports) per username"; it has an onion
  service too [X8]. No terms were found: `https://ssh-j.com/terms` answers
  404, and the page links nothing but its source [X8]. Its server is
  Dropbear with a table of names, `ValdikSS/dropbear-sshj`, whose README
  calls the code "provided as-is" and points to sish; its commit
  `d622b1e8fe35` (2021-04-02) keeps each remote forward's user, address (64
  bytes at most) and port, refuses a second forward of a name that the user
  holds, sends a `direct-tcpip` channel of the same user down that forward
  with its address and port in the `forwarded-tcpip` channel, and, with
  `IMPERSONATE_FORCE_PASSWORDLESS_AUTH`, lets each login in; its README says
  6 services a user where the page says 50 [X9]. Its author: "only with SSH
  as a destination you'll preserve end-to-end encryption" [W22]. The ssh-j
  road (T-570) derives the user and the name from the node's key and runs
  the end-to-end channel above them, so the server carries ciphertext.
  Read on 2026-11-10 for T-568, through the fetch, read, search and forge
  services of web.pkgforge.dev, with no tunnel asked: localtunnel's client
  asks `GET /?new`, or `GET /NAME` for a name of its own, and takes `id`,
  `ip`, `port`, `url` and `max_conn_count` (one where none is named), then
  opens that many TCP connections to `ip`, else the API's host, on `port`,
  each opened again when it dies [X10]; the server answers `{id, port,
  max_conn_count, url}` with `url` = `https://ID.` and its own host, checks
  a name as 4 to 63 of `[a-z0-9-]`, gives a random one where the name is
  held, listens for each tunnel on a port that its OS chooses ("any
  non-root TCP port (i.e. ports over 1000)", its README), takes 10
  connections at most, forgets a tunnel 1 s after its last connection
  closed, proves nothing of who connects to the port, sends each request
  down a kept connection through Node's HTTP agent and each upgrade as its
  head, then each byte both ways, so a WebSocket passes [X11]. The users'
  reports name hosted ports 14889, 38913 and 44972, refused by their
  firewalls (localtunnel/localtunnel#715, #156, #258) [X12]. So the node's
  connections need an egress that reaches a high port of the server's,
  directly or by a proxy whose CONNECT allows it: a host whose proxy lets
  CONNECT reach 443 alone cannot be the node (Inferred), and the road is
  for a node with a looser egress and a client that has 443 alone. The
  hosted server is run by one volunteer, TheBoroer, and its code is
  localtunnel/server "slightly more modified with the consent page
  middleware and not publically available" (2023-05-16, #598) [X12]. Since
  2023-05-15 its page for browsers asks for the tunnel's password, the
  public IP address of its maker, to fight phishing, about which abuse
  notices reached him (#598); the page "only shows up to standard browser
  User-Agent header values", `Bypass-Tunnel-Reminder` with any value that
  is not false passes it, and the page answers 511 (2024-07-30, #663)
  [X12]. Of limits, the project's author: "There are no limitations -
  abuse happens, server goes down, comes back up sometime later"
  (2019-09-16, #288) [X12]. No terms were found: the landing pages of
  `localtunnel.me` and `loca.lt` name none, and `https://loca.lt/terms`
  and `https://localtunnel.me/terms` answer `503 - Tunnel Unavailable`
  [X13]; nothing read speaks of relaying or of automation, but the
  operator's fight against bots that make phishing portals (#702,
  2025-03-01) may close the service to automated clients at any time.
  `localtunnel.app`, whose search result shows terms, is another party's
  site of the same name, not the hosted server's (Inferred), and is never
  used. The localtunnel road (T-568) asks a name that the node's key
  gives and runs the end-to-end channel above it: the server ends the
  visitors' TLS and sees the layer's bytes, and the channel refuses a
  stranger at the name or at the port.
- **Other public Piping Servers**: of the servers that Piping Server's wiki
  names, the sweep found `ppng.io` alone alive, and by a search
  `piping.onrender.com` (T-442's research) and `p.kokoro.serv00.net` [W1].
  The last runs on serv00, whose terms forbid to "use account for" "Proxy
  software", "VPN" and "Tunneling software" (item 7) [W24].

The chain that the study recommends, for `podssh node` and
`podssh ssh node://` with no pair, raced as T-164 races the roads:

1. iroh through n0's relays (T-348);
2. DERP over a WebSocket through tailcat's relays (T-349), a second
   provider under the same layer and channel;
3. the quick tunnel, where the node reaches TCP 7844 (T-300);
4. a carrier that the user supplies: an iroh relay in their own Cloudflare
   account, n0's paid relays, Dev Tunnels, or Azure Relay.

The meeting point stays the ticket, or the key and the relay, pinned by a
label, with a pkarr record for a node whose home relay changed (T-350); on
DERP, a client tries the other servers of the fleet after the ticket's. The
operator's ruling Q50 (2026-10-31) puts the iroh road in the release
binaries (T-348), and lets n0's relays and tailcat's be tried when the user did not
ask (T-349, T-350; [decisions.md](decisions.md)).

Since Q65 (2026-11-02), Least Authority's transit relay follows DERP in
that chain (T-436), and Piping Server carries the road where a proxy
refuses the WebSocket upgrade, which none of the others passes (T-437).
The study of 2026-11-02 ranks the carriers with no account in this order:
n0's relays, tailcat's DERP, the transit relay, the quick tunnel, Piping
Server; the categories above make a second and a third provider worth
more than a faster first one. The triage of the sweep of 2026-11-02 puts
OpenTunnel (item 6) after them: its client's leg needs no upgrade and its
TLS ends at the node, so a client behind a proxy that refuses the upgrade
has a second carrier beside Piping Server (T-530, T-531), and `podssh
funnel` a name whose TLS the edge does not end (T-532). A node with no
other road tries it unasked (Q76, 2026-11-02).

A carrier with no endpoint (T-595, GitHub #124): a tester's container,
whose egress allowed a list of names, reset each road of this page, while
the platform's own `ssh` into the container worked. A stream that exists
already then carries the node's socket of the reverse road: the stdin and
stdout that such a channel gives the program that it starts, a descriptor,
or a program that the client starts (`--carrier ADDR`, [cli.md](cli.md)).
The client serves the relay role's side of the socket in its own process.
It needs no endpoint, no account and no upgrade: the platform that carries
the stream is the door, and it sees the frames, their sizes and their
times; the end-to-end channel keeps the bytes from it, and the layer runs
above it as on each road.

A bucket as that stream (T-725, cfb's ask A-S-17): a host whose one way
out is an object store of the S3 API (`--carrier s3:FILE`). Each end writes
its way's objects under one prefix and reads the other's, so each end's key
needs a write right on one prefix and a read right on the other: one key
pair, two, or none for a reader of a public prefix. The road is the file
hosts' carrier of T-738 with the bucket as its board
(`podssh_relay::bucket`): each write one object, sealed with AES-256-GCM
under a key of a secret that both ends hold, its name a MAC of that key, so
the reader needs no LIST and the bucket holds no byte in clear. A client's
hello at the node's door opens the stream; a hello older than 10 minutes by
the server's clock opens nothing, for a reader that may not delete. The
signature is pod-link's SigV4 (PodUtils/podcrates), tested there against
AWS's own examples. Each request goes on one connection, through
`HTTPS_PROXY`, one at a time (rule 2).

Its honest limits. The latency is a poll's: a reader asks for the next name
each 2 s while its own end writes, and each 3 s at most when idle (the relay
role gives a node 15 s to answer an open, which crosses the bucket twice); a
node's door each 10 s at most (the relay role pings the node from the
client's first moment, and gives it 60 s). So a round trip takes seconds.
The cost: the role pings the node each 20 s, so an idle stream makes about
6 PUTs and 40 GETs a minute at each end, about 3,000 requests an hour, and
a node that waits for a client 6 GETs a minute; each is billed at most
providers (AWS bills PUT and GET per thousand). An object is at most 4 MiB, a write of the layer. A reader that
may not delete leaves each object to the bucket's own lifecycle rule. The
node serves one stream, as each carrier's node does: start it again for the
next client.

### A carrier in DNS (T-835, read on 2026-11-24)

A last resort for a host that reaches a recursive resolver and nothing else:
the stream goes up in the base32 labels of a name under a zone of the user's
own, and comes down in TXT records, one datagram to a record. The full reading
is [research/dns-carrier.md](research/dns-carrier.md). Its verdict:

- **The road is built.** PodUtils/podcrates has it in `pod-link`, feature
  `dns`: the names, the TXT answers, a poll that starts at 5 ms and doubles to
  2 s, an authoritative responder, the answer's size (512 bytes with no OPT
  record, 1232 with one), a cut answer, a selective-repeat ARQ and a TLS 1.3 with
  a pinned key. podssh writes no codec. What it lacks is glue, a probe and two
  rulings.
- **It does not serve the target sandbox**, which refuses UDP and port 53
  ([target-environment.md](target-environment.md)). It serves a captive or a
  locked guest network that lets UDP 53 out and passes a zone that its resolver
  does not know; a portal that answers every name itself ends it. Not measured.
- **It is slow.** At its defaults (20 queries a second, a zone of
  `t.example.com`) the ceilings are about 2.6 KB/s up and 18 KB/s down (7.8 KB/s
  where a resolver strips OPT). A key typed answers in a resolver's round trip
  and about 100 ms. Idle, it asks about 2,000 queries an hour. Arithmetic on
  the code, **UNVERIFIED** by a run.
- **The deployment is the user's**: a domain, an NS record and its glue for a
  zone, a host with a public address and UDP 53 (or a redirect to a high port),
  and a responder that the user starts on that host, as a node's listener only on
  the user's word. The address is `KEY@ZONE`, the key pinned.
- **It is seen.** A filter that classes "DNS Tunneling" as a threat (above, on
  iroh's names) blocks the zone, or the client. A resolver's log shows long
  random names under one zone.
- **The owner allowed UDP to a resolver** on 2026-11-24 (Q107, exception 11 of
  rule 2): only with `--carrier dns:FILE` or `doctor --dns-zone ZONE`, after a
  probe found UDP out, at most 20 queries a second and 8 in flight. A form over
  DNS over HTTPS stays inside rule 2 (one CONNECT to a resolver's name on 443):
  podcrates `v0.84.0` gave it (`Dns::over_https`), and T-900 wired it. T-875 (the probe), T-876 (four
  findings for podcrates) and T-877 (the road) hold the work.
- **The probe** (T-875, 2026-11-25): `podssh doctor --dns-zone ZONE
  [--dns-server ADDR]` opens a UDP socket toward the resolver (the one named,
  else the first nameserver of `/etc/resolv.conf`), which sends nothing; a host
  that refuses UDP gets one `FAIL` and nothing is sent. Then it asks a TXT query
  for a random name under ZONE with an OPT record of 1232 bytes, and one with
  none, 3 s each. Each line says the RCODE, the time, the size, TC, whether the
  OPT record came back, and any record of another type, as a portal that
  answers each name itself gives. pod-link's responder at podcrates `v0.83.0`
  answers a name that is not one of its own datagrams with an empty NOERROR
  (T-876, finding 1), so a zone that it serves reads `ok`. Tested against six
  stand-in resolvers and pod-link's responder; no real network was measured.
- **The road** (T-877, 2026-11-25): `--carrier dns:FILE` at both
  ends, pod-link's carrier with podssh's glue. FILE names the `zone`, the
  client's `resolver` (an address, or the first nameserver of
  `/etc/resolv.conf`), the node's `listen`, this end's `key-file` and the
  other end's `peer`; the TLS under the ARQ pins each key, and the
  end-to-end channel runs above it as on each carrier. A UDP socket toward
  the resolver, which sends nothing, is the client's probe (69 with nothing
  sent where UDP is refused), and FILE may lower Q107's 20 queries a second
  and 8 in flight, never raise them. The node's listener is one that the
  user asks for (exception 1), and it serves one stream. The deployment is
  the table of the research's section 6. Tested against stand-in resolvers
  on the loopback in front of pod-link's responder, and through `unbound` as
  the recursor with query-name minimisation on and off (4 KiB each way, both
  ends 0). The rates above, and a run of 1 MiB, are not measured. The form over
  DoH is T-900.

## Servers that a user runs

Since Q66 (2026-11-02, [decisions.md](decisions.md)), podssh speaks, as a
client, the standard protocols of servers that a user runs, so that such a
server is a road with no relay: HTTP CONNECT to a second proxy over TLS
(`--via`, T-439), VLESS over a WebSocket and over XHTTP (`--vless`, T-440)
and wstunnel's protocol (`--wstunnel`, T-441), after Shadowsocks' AEAD form
(`--shadowsocks`, T-373). The research of T-442 read the protocols below on
2026-11-02, in their specifications and their servers' sources; it ran
none of them. "Passes" means: through an HTTP CONNECT proxy to port 443,
with TCP and TLS alone.

1. **chisel** (fits: T-490).
   - What it is: one binary, MIT, run as `chisel server`, often behind TLS
     on 443; release v1.13.0 (2026-10-11) with `chisel_1.13.0_checksums.txt`
     [S12].
   - The protocol: a WebSocket with the subprotocol `chisel-v3`, which the
     server requires; SSH in its binary messages (Go's `crypto/ssh`, the
     server's version `SSH-chisel-v3-server`), with password authentication
     by `--auth user:pass` or an authfile of the targets that each user may
     reach; the server's key checked by "hashing the ECDSA public key using
     SHA256 and encoding the result in base64", 44 characters; a global
     request `config`, JSON of the client's version and its remotes; then a
     channel `chisel` for each tunnel, its extra data `HOST:PORT`, which the
     server dials before it accepts; `ping` requests both ways [S12].
   - Passes: yes, with the upgrade; a proxy that refuses the upgrade stops
     it. The SSH inside is checked against the server's key, so a proxy that
     re-terminates TLS passes it when podssh trusts the proxy's CA
     (Inferred).
   - Rust and C: podssh-ws's WebSocket with russh's client inside it. russh
     links aws-lc, so this client lives in the binary's crates, not in
     podssh-ws (rule 4 of [AGENTS.md](../AGENTS.md), section 5). Effort: M.
   - Read again at v1.13.0 for T-490 (2026-11-06): the server's upgrader
     names no subprotocol in its 101, so the 101 alone proves no chisel; an
     upgrade that it does not take gets its reverse proxy or a 404 "Not
     found"; the server checks a user's authfile again at each channel, and
     answers the client's `ping` with `pong`, and its own `ping` takes any
     answer. podssh speaks it as `--chisel` (T-490), with russh's channel
     of any type (`vendor/patches/russh/0005-channel-open-raw.patch`).
2. **Trojan** (fits: T-491; podssh speaks it as `--trojan`, in TLS alone
   and in a WebSocket over TLS).
   - The protocol: after a real TLS handshake, `hex(SHA224(password))`,
     CRLF, a request of SOCKS5's shape (CONNECT, an address's type, the
     address, the port), CRLF, then the payload, in one write; a server that
     reads a wrong password or request hands the connection to a preset
     endpoint, an HTTP server by default, so that it looks like a web site
     [S13]. Xray-core writes the same request, and serves it over TLS and
     over a WebSocket; trojan-go has a WebSocket mode too, for a CDN [S13].
   - The servers: trojan-gfw's own, GPL-3.0, its last release 1.16.0
     (2020-06-10) with a PGP signature for each file; trojan-go 0.10.6
     (2021-09-14); Xray-core, whose v26.10.21 T-440's tests pin [S13].
   - Passes: over TLS by name on 443, yes. A proxy that re-terminates TLS
     and reads HTTP inside refuses the request, which is not HTTP; the
     WebSocket form passes there where the upgrade passes (Inferred).
   - Rust and C: SHA-224 of the `sha2` crate, which podssh-ws holds, and
     podssh-ws's TLS and WebSocket. Effort: M, less than VLESS's.
3. **Shadowsocks 2022, SIP022** (fits: T-492).
   - The protocol: a pre-shared key of 16 or 32 bytes in base64, never a
     password; each stream's key by BLAKE3's `derive_key` over the key and a
     salt; a request of a salt, a fixed header (a type, a timestamp, a
     length) and a header of the address with padding or payload; the
     response's header holds the request's salt; a timestamp more than 30 s
     off is a replay; `2022-blake3-aes-128-gcm` and `2022-blake3-aes-256-gcm`
     are mandatory, `2022-blake3-chacha20-poly1305` is optional [S16].
     `--shadowsocks` speaks the three since T-492, and refuses a key of several
     users (SIP023's `iPSK:uPSK`) by its name.
   - Passes: as T-373's AEAD form, raw TCP to the server's port, so a proxy
     that waits for TLS on 443 carries none (Inferred, as for SSH, T-317).
   - The server: shadowsocks-rust, MIT, v1.25.0 (2026-08-26) with a
     `.sha256` for each file [S16]; the gate's image installs its `ssserver`
     for T-373's tests.
   - Rust and C: `blake3` 1.8.7 with its feature `pure` builds no C and no
     assembly [S16], and podssh-ws takes it so (T-492); AES-GCM and
     ChaCha20-Poly1305 are in podssh-ws. Effort: M.
4. **Shadowsocks in a WebSocket, Outline's** (fits: T-493).
   - What it is: Outline's server, outline-ss-server (Apache-2.0), serves
     Shadowsocks in a WebSocket by a path since 1.9.0 (2025-02-11):
     `websocket-stream` for TCP and `websocket-packet` for UDP, on a web
     server of its own that a TLS front such as Caddy covers; v1.9.2 has a
     `checksums.txt` [S17]. The Outline SDK's endpoint carries the stream as
     it is in binary messages, and refuses a message of another kind [S17].
   - Its keys: a dynamic access key is the location of a configuration,
     `ssconf://` read as `https://`, in JSON (`server`, `server_port`,
     `password`, `method`) or in a YAML whose TCP part names
     `$type: websocket` and a `wss://` URL; "A dynamic access key URL is a
     credential" [S17].
   - Passes: yes, a WebSocket over TLS by name, where T-373's raw TCP does
     not pass a proxy that waits for TLS.
   - Rust and C: T-373's codec and podssh-ws's WebSocket; a reader of the
     key's YAML. Effort: M.
   - Built (T-493): `ssconf://` and `key https://` lines of `--shadowsocks`,
     a server in a WebSocket. outline-ss-server dials no private address
     (`onet.RequirePublicIP` in `service/tcp.go` at v1.9.2), so its interop
     reaches GitHub's SSH endpoint.
5. **NaiveProxy's server** (fits, through `--via`: T-494).
   - What it is: Caddy with klzgrad's fork of forwardproxy, Apache-2.0,
     release v2.11.7-naive2 (2026-10-22): an HTTP/2 CONNECT proxy over TLS
     with a layer of padding [S18].
   - The padding is opted into by a `padding` header in the CONNECT and in
     its answer, and its servers "should interoperate with any regular HTTP/2
     clients"; the fork pads only a request that has the header [S18]. So
     `--via` (T-439) should reach it as it is (Inferred). With
     `probe_resistance`, a request whose credentials fail goes to the next
     handler, a web server, in place of a `407` [S18], and `--via` gives its
     words to a `407` alone.
   - Passes: as `--via`. Effort: S, a measurement and the words of that
     refusal.
6. **frp** (fits: T-498).
   - What it is: frps and frpc, Apache-2.0, about 110,000 stars, release
     v0.71.1 (2026-10-14) with `frp_sha256_checksums.txt` [S19]. Many users
     run a frps on a public host already.
   - The protocol: the transports `tcp`, `kcp`, `quic`, `websocket` and
     `wss`; the WebSocket at the path `/~!frp`, in binary frames; messages of
     a type byte and JSON, `Login` with a `privilege_key`; "STCP (Secret
     TCP)", a service with a `secretKey` and no public port, which another
     frpc visits with the same key (`NewVisitorConn`, with a `sign_key` and a
     timestamp); TLS on by default since 0.50 [S19]. Its other parts, read
     in the source at v0.71.1 for T-498: frpc's default wire v1 (a type
     byte, an i64 length of 8 bytes big-endian, JSON of 10,240 bytes at
     most); fatedier/yamux, hashicorp's, inside one connection, the client's
     stream ids odd from 1, a window of 256 KiB; the login on the first
     stream in clear, then that stream in AES-128-CFB each way, its key
     PBKDF2-HMAC-SHA1 of the token (salt `frp`, 64 rounds, 16 bytes), each
     side's random IV first; each auth key hex(MD5(secret + the decimal
     timestamp)); frp's TCP with TLS starts with the byte 0x17. frps reads
     the WebSocket's request in clear: `wss://` needs the user's TLS front
     end before frps. Read from memory of Go's `golang.org/x/net/websocket`
     for T-498's harness, and measured by its run against frps v0.71.1
     (2026-11-09, 13 passed): frps serves its WebSocket with
     that library's `Handler`, which refuses an upgrade with no `Origin`
     (frpc sends `http://HOST`), and which sends text frames unless told
     otherwise, whatever the bytes; podssh sends frpc's `Origin` and takes
     each of frps's data frames as bytes. A visitor of frpc names its run id
     after a login as its `user`, which frps checks against the service's
     `allowUsers` (by default the service's own user); a service of a frpc
     with a user is `USER.NAME` on frps.
   - Passes: over `wss://` on 443, with the upgrade, or frp's TCP with TLS
     on frps's port through CONNECT. Done by T-498: `podssh node NAME
     TARGET --frp FILE` logs in as a frpc with an STCP service of its name,
     and `podssh ssh node://NAME` with `PODSSH_FRP=FILE` visits it, one road
     of the race once each road before it failed; the end-to-end channel and
     the resumable layer run above, and frp's own encryption stays off. The
     file's `user` logs the road in as frpc's user; a visitor's file may
     also name the service's `owner` (frpc's `serverUser`) and `plain`, a
     real frpc's STCP service of an sshd, which `podssh ssh`, `cp`, `scp`
     and `sftp` reach with SSH on the visit itself.
     `scripts/interop-frp.sh` runs frps and frpc of v0.71.1.
   - Rust and C: podssh-ws's WebSocket and JSON, its own client of yamux
     and its own CFB (`crates/podssh-ws/src/frp/`). Effort: L.
7. **connect-tcp, the IETF's template-driven CONNECT** (waits for its RFC:
   T-499).
   - The draft: version 17 (2026-10-29), an Internet-Draft; a URI template
     with `target_host` and `target_port`; on HTTP/1.1 a GET with
     `Upgrade: connect-tcp`, on HTTP/2 and HTTP/3 an extended CONNECT with
     `:protocol = connect-tcp`; the payload in capsules DATA (0x08) and
     FINAL_DATA (0x09); for the interop of this version, the token
     `connect-tcp-12` [S14].
   - The servers: none of the working group's own. The author's fork of
     masque-go speaks HTTP/3 alone and cites draft 09; erlang_masque speaks
     HTTP/2 and HTTP/3 but carries raw bytes with no capsules, an earlier
     form [S14]. The wire moved between drafts, and no server over HTTP/2
     that speaks draft 17 was found, so there is nothing to test against.
   - Passes: over HTTP/2 and HTTP/1.1 by name, as `--via` does (Inferred).
     Effort: M, once it is an RFC.
8. **Hysteria 2** (where UDP passes, Q82). The protocol "MUST be
   implemented on top of the standard QUIC transport protocol" with
   unreliable datagrams, and its server looks like an HTTP/3 server [S15]:
   UDP alone, which the hosts of podssh's design do not have, and where UDP
   passes the iroh road speaks QUIC already. The operator ruled Q82
   (2026-11-02): roads over UDP, Hysteria 2, TUIC and MASQUE over HTTP/3,
   tried only where a probe found that UDP passes, after the roads over
   TCP. Read again on 2026-11-02 [S15]: a client's first request is an
   HTTP/3 `POST /auth` with `Hysteria-Auth`, a server that accepts it
   answers status 233, and each TCP stream is a bidirectional QUIC stream
   that opens with a request of ID 0x401 and the address as `host:port`.
   Entries: T-580 (Hysteria 2, `--hysteria FILE`), T-581 (TUIC), T-582
   (MASQUE over HTTP/3).
9. **TUIC** (where UDP passes, Q82; read on 2026-11-02 [X1]). Version 5:
   each command is a version, a type and its data, on QUIC's streams and
   datagrams. `Authenticate` is a UUID and a token of 32 bytes that the TLS
   keying material exporter derives, with the UUID as its label and the
   password as its context; `Connect` names an address on a bidirectional
   stream, and the bytes follow it at once, as the server never answers a
   command; UDP goes in `Packet`s; a `Heartbeat` keeps the connection. The
   repository is GPL-3.0 and has no implementation of its own; its servers
   are mihomo, shoes, sing-box and Itsusinn's tuic. Entry: T-581.
   Read again for T-581 on 2026-11-12 [X1b]: the label of the exporter is
   the UUID's 16 bytes and the context the raw password (sing-box's
   `ExportKeyingMaterial(string(uuid[:]), password, 32)`, and wind-tuic's,
   which Itsusinn's tuic runs); a server that does not take the token
   closes the connection with code 0 (sing-box with no words, wind-tuic
   with `auth failed`), and sing-box first ends each stream that waited
   for the token; a target that sing-box cannot dial ends the stream
   (wind-tuic's way is unread: T-581's test measures it); both serve
   ALPN `h3` by default, and Itsusinn's tuic drops a loopback or
   private target unless its `experimental` settings allow it. A
   congestion control is each sender's own: no peer reads it.

## Sources

Read on 2026-10-31 through the services of web.pkgforge.dev.

The forward road:

- [F1] https://github.com/Diniboy1123/usque
- [F1b] https://github.com/Diniboy1123/usque-rs (its `Cargo.toml`)
- [F2] https://github.com/Diniboy1123/usque/wiki/HTTP-2-support
- [F3] https://github.com/Diniboy1123/usque/wiki/L4-proxy-mode
- [F4] usque: `api/masque.go`, `internal/consts.go` and `api/cloudflare.go`
- [F5] https://developers.cloudflare.com/cloudflare-one/team-and-resources/devices/cloudflare-one-client/deployment/firewall/
- [F7] https://blog.cloudflare.com/faster-sase-proxy-mode-quic/
- [F9] https://developers.cloudflare.com/workers/platform/limits/
- [F11] https://docs.deno.com/deploy/acceptable_use_policy/
- [F12] https://fly.io/legal/acceptable-use-policy/
- [F13] https://developers.cloudflare.com/realtime/turn/faq/
- [F14] https://docs.rs/arti-client/latest/arti_client/
- [F15] https://github.com/zydou/arti, a mirror of Tor's repository, as
  Tor's GitLab refused automated reads: `CHANGELOG.md` (2.2.0) and
  `crates/arti/src/arti-example-config.toml`
- [F16] https://bridges.torproject.org/moat/circumvention/builtin
- [F17] https://manpages.debian.org/testing/webtunnel/webtunnel-client.1.en.html;
  https://community.torproject.org/relay/setup/webtunnel/
- [F18] https://crates.io/crates/ptrs-gesher-webtunnel
- [F19] https://manpages.debian.org/testing/tor/torrc.5.en.html
- [F20] https://developers.cloudflare.com/cloudflare-one/networks/connectors/cloudflare-tunnel/use-cases/ssh/ssh-cloudflared-authentication/
- [F21] https://cloud.google.com/iap/docs/using-tcp-forwarding;
  https://cloud.google.com/iap/docs/faq
- [F22] https://emile.hofsink.net/posts/iap-deep-dive/
- [F23] https://docs.aws.amazon.com/AWSEC2/latest/UserGuide/connect-with-ec2-instance-connect-endpoint.html
- [F24] https://github.com/aws/aws-cli/blob/v2/awscli/customizations/ec2instanceconnect/eicesigner.py,
  and `websocket.py` beside it
- [F25] https://docs.aws.amazon.com/systems-manager/latest/userguide/session-manager-working-with-sessions-start.html,
  and `session-preferences-timeout.html` beside it
- [F25b] https://github.com/aws/session-manager-plugin/blob/mainline/src/message/clientmessage.go
- [F26] https://docs.github.com/en/site-policy/github-terms/github-terms-for-additional-products-and-features
- [F27] https://learn.microsoft.com/en-us/azure/azure-resource-manager/management/azure-subscription-service-limits;
  https://learn.microsoft.com/en-us/azure/developer/dev-tunnels/faq
- [F28] https://developers.cloudflare.com/cloudflare-one/tutorials/deploy-client-headless-linux/
- [F29] https://www.cloudflare.com/zero-trust/products/access
- [F30] https://www.bamsoftware.com/papers/fronting/
- [F31] https://crates.io/crates/smoltcp

The reverse road:

- [R1] https://docs.iroh.computer/iroh-services/relays/public
- [R2] https://docs.iroh.computer/relays/rate-limiting
- [R3] https://www.iroh.computer/blog/v1
- [R4] https://docs.iroh.computer/iroh-services/relays/shared
- [R5] https://github.com/tailscale/tailcat; https://tailcat.dev/derpmap.json
- [R6] https://tailscale.com/blog/tailcat
- [R7] https://github.com/tailscale/tailscale/blob/main/cmd/derper/derper.go
- [R8] https://github.com/tailscale/tailscale/blob/main/derp/derp.go
- [R9] https://github.com/tailscale/tailscale/blob/main/derp/derpserver/derpserver.go
- [R10] https://headscale.net/stable/ref/derp/
- [R11] https://learn.microsoft.com/en-us/azure/developer/dev-tunnels/overview
- [R12] https://learn.microsoft.com/en-us/azure/developer/dev-tunnels/security
- [R13] https://github.com/microsoft/dev-tunnels/blob/main/rs/src/connections/relay_tunnel_host.rs
- [R14] https://learn.microsoft.com/en-us/azure/azure-resource-manager/management/azure-subscription-service-limits
- [R15] https://github.com/microsoft/dev-tunnels/blob/main/rs/Cargo.toml
- [R16] https://ngrok.com/docs/agent/config/v3/;
  https://ngrok.com/docs/gateway/agent/connect-url
- [R17] https://ngrok.com/docs/pricing-limits/free-plan-limits;
  https://ngrok.com/docs/pricing-limits
- [R18] https://crates.io/crates/ngrok
- [R19] https://developers.cloudflare.com/realtime/turn/faq/
- [R20] https://developers.cloudflare.com/realtime/turn/
- [R21] https://learn.microsoft.com/en-us/azure/azure-relay/relay-hybrid-connections-protocol
- [R22] https://docs.aws.amazon.com/iot/latest/developerguide/secure-tunneling.html
- [R23] https://azure.microsoft.com/en-us/pricing/details/service-bus
- [R24] https://docs.aws.amazon.com/general/latest/gr/iot_device_management.html
- [R25] https://aws.amazon.com/iot-device-management/pricing/
- [R26] https://developers.cloudflare.com/durable-objects/platform/pricing/
- [R27] https://docs.iroh.computer/connecting/dns-address-lookup
- [R28] https://github.com/nostr-protocol/nips/blob/master/01.md
- [R29] https://crates.io/crates/nostr
- [R30] https://crates.io/crates/k256
- [R31] https://docs.ntfy.sh/publish/#limitations
- [R32] https://docs.syncthing.net/specs/relay-v1.html;
  https://docs.syncthing.net/users/strelaysrv.html;
  https://relays.syncthing.net/endpoint
- [R33] https://github.com/ipfs/kubo/blob/master/docs/config.md
- [R34] https://www.mqtt-dashboard.com/
- [R35] https://www.emqx.com/en/mqtt/public-mqtt5-broker
- [R36] https://test.mosquitto.org/
- [R37] https://matrix.org/legal/terms-and-conditions/
- [R38] https://spec.matrix.org/latest/client-server-api/
- [R39] https://community.torproject.org/relay/setup/webtunnel/
- [R40] https://blog.torproject.org/arti_1_7_0_released/
- [R41] https://blog.torproject.org/arti_2_7_0_released/
- [R42] https://pinggy.io/
- [R43] https://github.com/ekzhang/bore;
  https://github.com/ekzhang/bore/issues/196
- [R44] https://zrok.io/pricing/; https://docs.zrok.io/docs/concepts/sharing-private
- [R45] https://testmqtt.com/brokers/eclipse
- [R46] https://github.com/tailscale/tailscale/blob/v1.104.4/derp/derpserver/websocket.go,
  and `handler.go` beside it
- [R47] https://github.com/coder/websocket/blob/v1.8.15/read.go (`defaultReadLimit`)
- [R48] https://github.com/tailscale/tailscale/blob/v1.104.4/derp/derp_client.go,
  and `types/key/node.go`

Read or measured on 2026-11-02 through the services of web.pkgforge.dev,
for Q65 and the corrections of that day. "Verified" marks a measurement
through those services (a TLS handshake, a category lookup, or a count in a
public data file), not a run of podssh.

- [N1] https://github.com/MercuryWorkshop/wisp-protocol/blob/v2/protocol.md
  (version 2.1)
- [N2] https://wisp.mercurywork.shop/
- [N3] https://github.com/MercuryWorkshop/wisp-server-python (v0.8.3; its
  source at v0.9.0, read on 2026-11-02 for T-438)
- [N4] https://crates.io/crates/wisp-mux;
  https://github.com/MercuryWorkshop/epoxy-tls
- [N5] https://docs.iroh.computer/iroh-services/relays/public
- [N6] https://raw.githubusercontent.com/hullarb/ssheasy/HEAD/proxy/main.go
  (its last change `94592d8497`, 2024-03-06)
- [N7] https://onionoo.torproject.org/details?running=true&fields=or_addresses,flags,exit_policy_summary
  (the consensus of 2026-11-02 00:00 UTC, counted)
- [N8] https://domain.web.pkgforge.dev/category (Cloudflare Gateway's
  categories, and the flags of public filtering resolvers)
- [N9] https://github.com/magic-wormhole/magic-wormhole-protocols/blob/main/transit.md
- [N10] https://github.com/magic-wormhole/magic-wormhole-transit-relay
  (`src/wormhole_transit_relay/transit_server.py`, `server_state.py` and
  `docs/running.md`); https://meejah.ca/blog/wormhole-for-the-web
- [N11] https://github.com/magic-wormhole/magic-wormhole/issues/574;
  https://github.com/LeastAuthority/destiny/blob/main/FAQ.md
- [N12] https://winden.app/terms (last updated 2022-09-27; the read service
  answered from a stored copy)
- [N13] https://domain.web.pkgforge.dev/tls/HOST (TLS handshakes of
  `relay.mw.leastauthority.com`, `ppng.io` and `wisp.mercurywork.shop`)
- [N14] https://crates.io/crates/magic-wormhole;
  https://github.com/magic-wormhole/magic-wormhole.rs
- [N15] https://github.com/nwtgck/piping-server; https://ppng.io/
- [N16] https://github.com/nwtgck/go-piping-tunnel;
  https://github.com/nwtgck/go-piping-duplex;
  https://github.com/nwtgck/piping-ssh-web
- [N17] https://github.com/nwtgck/piping-server/wiki/Ecosystem-around-Piping-Server
- [N18] https://magic-wormhole.readthedocs.io/en/latest/server-protocol.html;
  https://magic-wormhole.readthedocs.io/en/latest/api.html;
  `src/wormhole/cli/public_relay.py` of
  https://github.com/magic-wormhole/magic-wormhole, and its history
  (`f0522ac7dc`, 2026-05-13)
- [N19] https://relays.syncthing.net/endpoint (counted)
- [N20] https://pinggy.io/docs/client_behind_proxy/;
  https://pinggy.io/docs/tls_tunnels/; https://pinggy.io/docs/tlstcp_tunnels/
- [N21] https://serveo.net/docs/; read again on 2026-11-10 with
  https://serveo.net/articles/remote-access-to-ssh-servers-using-serveo/ and
  https://serveo.net/terms/
- [N22] https://localhost.run/
- [N23] https://github.com/ekzhang/bore/issues/170; the issues of
  https://github.com/ekzhang/bore (202); https://www.saashub.com/bore-pub-status
  (a third party)
- [N24] https://www.metered.ca/tools/openrelay/; https://www.metered.ca/pricing
- [N25] https://github.com/nwtgck/piping-server: `src/piping.ts`,
  `src/index.ts` and `src/reserved-paths.ts` of its main branch, and its
  `package.json` (1.12.9, the version that `ppng.io` showed)
- [N26] https://github.com/nwtgck/piping-server-rust: `src/piping_server.rs`
  and `src/main.rs` of its main branch, and `src/main.rs` and `Cargo.toml`
  at v0.18.0 (hyper 1.2, hyper-util's server of both protocols)

Read or measured on 2026-11-02 through the services of web.pkgforge.dev,
for T-442. "Verified" marks a reading of those services, as above.

- [S1] https://docs.ntfy.sh/terms/ (last updated 2026-01-26)
- [S2] https://docs.ntfy.sh/publish/ (its "Limitations");
  https://docs.ntfy.sh/subscribe/api/
- [S3] https://github.com/binwiederhier/ntfy (its release v2.36.0)
- [S4] https://domain.web.pkgforge.dev/tls/HOST (TLS handshakes of
  `ntfy.sh`, `mailbox.mw.leastauthority.com` and `uptermd.upterm.dev`)
- [S5] https://github.com/owenthereal/upterm: its README,
  `host/internal/reversetunnel.go`, `ws/client.go` and `upterm/const.go` of
  its default branch, and its release v0.41.0 (2026-11-02)
- [S6] https://owenou.com/upterm/ (its author's page)
- [S7] https://relays.syncthing.net/endpoint (counted);
  https://docs.syncthing.net/specs/relay-v1.html
- [S8] https://publicpeers.neilalexander.dev/ (the list for v0.5 and its
  status of 2026-11-02 09:02 UTC, counted); a search of crates.io for
  `yggdrasil` and `ironwood`
- [S9] https://github.com/nwtgck/piping-server (its README, "Public
  servers"); https://piping.onrender.com/version;
  https://piping.glitch.me/version; https://render.com/docs/free
- [S10] https://httprelay.io/; https://httprelay.io/features/link;
  https://gitlab.com/jonas.jasas/httprelay (its releases);
  https://demo.httprelay.io/health
- [S11] https://madmail.chat/docs/TDD/11-proxy-services (a chatmail
  deployment's design)
- [S12] https://github.com/jpillora/chisel at v1.13.0: `share/version.go`,
  `client/client.go`, `client/client_connect.go`, `server/server.go`,
  `server/server_handler.go`, `share/tunnel/tunnel_out_ssh.go` and
  `share/tunnel/tunnel_in_proxy.go`; its release v1.13.0
- [S13] https://trojan-gfw.github.io/trojan/protocol;
  https://github.com/trojan-gfw/trojan (its release 1.16.0);
  https://github.com/p4gefau1t/trojan-go (its README and release v0.10.6);
  `XTLS/Xray-core:proxy/trojan/protocol.go` at v26.10.21
- [S14] https://datatracker.ietf.org/doc/draft-ietf-httpbis-connect-tcp/
  (draft 17); `bemasc/masque-go:proxy.go` (its branch `capsules`);
  https://github.com/benoitc/erlang_masque (its README,
  `benoitc/erlang_masque:docs/2-use/connect-tcp.md` and
  `benoitc/erlang_masque:docs/reference/conformance.md`)
- [S15] https://v2.hysteria.network/docs/developers/Protocol/
- [S16] https://shadowsocks.org/doc/sip022.html;
  https://github.com/shadowsocks/shadowsocks-rust (its release v1.25.0);
  `BLAKE3-team/BLAKE3:build.rs` and `BLAKE3-team/BLAKE3:Cargo.toml` at
  1.8.7
- [S17] https://developers.google.com/outline/docs/guides/service-providers/caddy;
  https://developers.google.com/outline/docs/guides/service-providers/dynamic-access-keys;
  `OutlineFoundation/outline-ss-server:cmd/outline-ss-server/config_example.yml`,
  and `main.go` beside it at v1.9.2, and its releases 1.9.0 and 1.9.2;
  `Jigsaw-Code/outline-sdk:x/websocket/endpoint.go`
- [S18] https://github.com/klzgrad/naiveproxy (its README, "Padding
  protocol, an informal specification");
  `klzgrad/forwardproxy:forwardproxy.go` (its branch `naive`), and its
  release v2.11.7-naive2
- [S19] https://github.com/fatedier/frp (its README);
  `fatedier/frp:pkg/util/net/websocket.go` and `fatedier/frp:pkg/msg/msg.go`
  at v0.71.1; its release v0.71.1

Read on 2026-11-02 through the services of web.pkgforge.dev, for the triage
of the operator's sweep of public relays. "Verified" marks a reading of
those services, as above. No host that the sweep lists was contacted for
this page: a host's own page is cited from a search index or an archive.

- [W1] The sweep: a report of the operator's research agent of 2026-11-02,
  measured from a host whose only egress is an HTTP CONNECT proxy and whose
  DNS does not resolve, by a `GET /` and a bare WebSocket upgrade with no
  frame for each host, with the pool files of Tailscale and Syncthing; about
  700 endpoints in twelve classes, about 315 of which answered; with its
  probe's results and the handshakes that it captured. Not in the
  repository.
- [W2] `0800WebDev/zinc:script.js`, read in the sweep's copy (its list of
  Wisp servers, and its table of the extensions of school filters)
- [W3] https://github.com/MercuryWorkshop/scramjet/commit/8a5444b5d6c3267c3934daac84ab992ad1fc6d80
  ("[scramjet/demo] set wisp url to anura.pro", 2026-02-19), read in a
  search result; the repository's description: "Scramjet is a versatile web
  proxy designed to bypass internet censorship"
- [W4] `copy/v86:docs/networking.md`
- [W5] `tomphttp/specifications:BareServerV3.md` and
  `tomphttp/specifications:README.md`; `nirholas/openbare:README.md`
- [W6] https://0x0.st/, its capture of 2025-12-02 in the Wayback Machine,
  through archive.web.pkgforge.dev ("Terms of Service")
- [W7] `tailscale/tailscale:cmd/derper/derper.go` (its flags
  `verify-clients` and `verify-client-url`, read in a search result);
  https://tailscale.com/docs/reference/derp-servers/custom-derp-servers
  ("Anyone that knows the IP address of your DERP server could add it to
  their DERP map")
- [W8] https://derp3g.tailscale.com/, as a search index holds it: "This is
  a Tailscale DERP server. It provides STUN, interactive connectivity
  establishment, and relaying of end-to-end encrypted traffic for
  Tailscale clients."
- [W9] https://tailscale.com/kb/1232/derp-servers (validated 2026-01-21)
- [W10] https://tailscale.com/terms (last updated 2026-08-25), sections 1,
  2.3 and 2.5
- [W11] `tailscale/tailcat:README.md`, its section "Stability"
- [W12] https://github.com/anomalyco/opentunnel: its README (the
  architecture, "Corporate proxies / custom CAs", the deployment on Fly.io,
  and the server's local run with MySQL 8 and its test CA), its creation
  (2026-03-30) and its release v0.6.1; the text of `opentunnel.xyz`, read
  in a search result
- [W13] `anomalyco/opentunnel:docs/protocol.md` (the HTTP API, the
  provisioning, the bridge) and `anomalyco/opentunnel:docs/server.md`
  ("Limits")
- [W14] `anomalyco/opentunnel:crates/opentunnel/Cargo.toml`
- [W15] https://gridinsoft.com/online-virus-scanner/url/opentunnel-xyz, read
  in a search result
- [W16] `netbirdio/netbird:relay/cmd/root.go` ("auth secret is required")
  and `netbirdio/netbird:shared/relay/auth/hmac/doc.go`, at `5b55b834bf`
  (2026-11-02)
- [W17] `irungentoo/toxcore:docs/TCP_Network.txt` ("The first port the
  server will try binding to is 443 followed by port 3389")
- [W18] https://docs.bsky.app/docs/advanced-guides/api-directory and
  https://docs.bsky.app/docs/advanced-guides/firehose, read in search
  results
- [W19] https://blog.waku.org/explanation-series-rln-relay/;
  `waku-org/specs:standards/core/rln-contract.md`; read in search results
- [W20] https://docs.xmtp.org/chat-apps/core-messaging/create-a-client,
  read in a search result
- [W21] `webtorrent/bittorrent-tracker:README.md`
- [W22] https://news.ycombinator.com/item?id=26500128 (its author's post);
  https://lottunnels.github.io/lottunnels/Binaries/sshj/; the text of
  `ssh-j.com`, read in a search result
- [W23] `localtunnel/localtunnel:lib/TunnelCluster.js`
- [W24] https://www.serv00.com/terms-of-service/
- [W25] `nostr-protocol/nips:11.md`
- [W26] https://github.com/klipitkas/tunnl.gg (its README, MIT), read in a
  search result
- [W27] `anomalyco/opentunnel:crates/opentunnel/src/protocol/bridge.rs`,
  `anomalyco/opentunnel:crates/opentunnel/src/tunnel.rs`,
  `anomalyco/opentunnel:spec/vectors/control.json` and the other vectors
  of `spec/vectors`, at v0.6.1, read on 2026-11-03 through
  forge.web.pkgforge.dev
- [W28] `netbirdio/netbird:signal/server/signal.go` (`RegisterPeer`,
  `forwardMessageToPeer`) and `shared/signal/proto/signalexchange.proto`,
  `shared/signal/proto/constants.go` (`HeaderId`), at v0.82.0
  (2026-10-29), read on 2026-11-06 through forge.web.pkgforge.dev
- [W29] `netbirdio/netbird:signal/cmd/run.go` (the port, Let's Encrypt,
  `wsproxy`) and `util/wsproxy/constants.go` (`/ws-proxy`, `/signal`), at
  v0.82.0, read on 2026-11-06
- [W30] https://docs.netbird.io/about-netbird/how-netbird-works ("Signal
  Service", the client's login through an IdP or a setup key), and
  `netbirdio/netbird:management/internals/server/config/config.go` (the
  `Signal` host that the management server gives), read on 2026-11-06
- [W31] https://netbird.io/terms, section 1 (registration and an account),
  read on 2026-11-06 through read.web.pkgforge.dev
- [W32] https://www.firezone.dev/kb/architecture/core-components (the
  control plane, its token) and https://www.firezone.dev/kb/reference/ports
  (the relays' ports and protocols), read on 2026-11-06 through
  read.web.pkgforge.dev
- [W33] `cabal-club/cabal-core:package.json`, `swarm.js` and
  `bootstrap_nodes.js`, on its default branch, read on 2026-11-06 through
  fetch.web.pkgforge.dev
- [W34] `RangerMauve/hyperswarm-web:index.js`, `package.json` and
  `README.md`, read the same day
- [W35] `RangerMauve/hyperswarm-proxy:server.js` and
  `RangerMauve/hyperswarm-proxy-ws:README.md`, read the same day; the names
  of the gateways looked up through domain.web.pkgforge.dev
- [W36] https://www.hyphanet.org/pages/documentation.html and
  https://www.hyphanet.org/pages/about.html (through read.web.pkgforge.dev);
  `hyphanet/fred:src/freenet/clients/fcp/FCPServer.java`,
  `src/freenet/clients/http/SimpleToadletServer.java` and
  `src/freenet/io/comm/UdpSocketHandler.java` on its branch `next`, read on
  2026-11-06

Read on 2026-11-02 through the services of web.pkgforge.dev (read, forge
and search), for the entries of the rulings Q74, Q75, Q77, Q78 and Q82
(T-534 to T-549 and T-565 to T-582). No host of the sweep's lists was
contacted beyond a public page that those services read: each fact is
from a project's own repository or document.

- [X1] https://github.com/tuic-protocol/tuic: `tuic-protocol/tuic:SPEC.md`
  (version `0x05`) and its README (its servers and clients); GPL-3.0, its
  last push 2025-05-15
- [X1b] Read on 2026-11-12 through web.pkgforge.dev (fetch, read, forge):
  `EAimTY/tuic:SPEC.md` at `dev`; `SagerNet/sing-quic:tuic/service.go`,
  `client.go`, `protocol.go` and `address.go` at `main`; sing-box's page
  of the TUIC inbound; `Itsusinn/tuic` at `v2.0.0-dev10`
  (`crates/tuic-server/src/config.rs`, `destination_guard.rs`, the
  release's assets and their SHA-256 in GitHub's API); and
  `rust-proxy/wind:crates/wind-tuic/src/server/mod.rs` and
  `quinn/inbound.rs` at `12fbf7a`
- [X2] https://localhost.run/docs/ (its pages "The Basics", "HTTP
  Tunnels", "TLS Passthru Tunnels", "CLI Reference", "Forever Free" and
  "FAQ")
- [X3] https://github.com/xmit-dev/srv.us (its README; 0BSD)
- [X4] `localtunnel/localtunnel:lib/Tunnel.js` and its README (MIT);
  its issues 663 and 407 (the header `Bypass-Tunnel-Reminder`) and 719
  (the tunnel password), read in search results
- [X5] `ekzhang/bore:src/shared.rs` (`CONTROL_PORT`, `ClientMessage`,
  `ServerMessage`)
- [X6] https://docs.zerotier.com/relay/;
  `zerotier/ZeroTierOne:service/OneService.cpp` (`ZT_TCP_FALLBACK_RELAY`),
  read in a search result
- [X7] The licenses of the servers that the tests of T-568, T-569, T-580,
  T-581 and T-582 would run, read in GitHub's records:
  `HyNetworks/hysteria` (MIT; its old name `apernet/hysteria`),
  `Itsusinn/tuic` (GPL-3.0), `quic-go/connect-ip-go` (MIT),
  `localtunnel/server` (MIT) and `ekzhang/bore` (MIT)
- [X8] https://ssh-j.com/ and https://ssh-j.com/terms (404), read on
  2026-11-10 through the read service of web.pkgforge.dev
- [LR1] https://localhost.run/docs/ (now
  https://lhr-landing.lovable.app/docs: "The Basics", "HTTP Tunnels", "CLI
  Reference", "Security", "Forever Free", "FAQ"), https://localhost.run/
  (the landing page's sample), https://lhr-landing.lovable.app/SKILL.md, and
  https://localhost.run/terms (404), read on 2026-11-10 through
  `read.web.pkgforge.dev`
- [X9] https://bitbucket.org/ValdikSS/dropbear-sshj/ : its README and the
  diff of commit `d622b1e8fe35` ("SSH-J.com improvements", 2021-04-02:
  `srv-tcpfwd-pseudodns.c`, `svr-tcpfwd.c`, `svr-auth.c`,
  `default_options.h`, `sysoptions.h`), read on 2026-11-10 through
  Bitbucket's API by the fetch service of web.pkgforge.dev
- [X10] `localtunnel/localtunnel:lib/Tunnel.js` and
  `localtunnel/localtunnel:lib/TunnelCluster.js` (version 2.0.2, MIT), on
  its branch `master`, read on 2026-11-10 through fetch.web.pkgforge.dev
- [X11] `localtunnel/server:server.js`, `localtunnel/server:lib/ClientManager.js`,
  `localtunnel/server:lib/Client.js`, `localtunnel/server:lib/TunnelAgent.js`
  and its README (version 0.0.8, MIT), on its branch `master`, read on
  2026-11-10 through fetch.web.pkgforge.dev
- [X12] localtunnel/localtunnel's issues 598, 663, 288, 702 and 715, their
  bodies and their maintainers' comments, read on 2026-11-10 through
  forge.web.pkgforge.dev; 156 and 258 in search results of
  search.web.pkgforge.dev
- [X13] https://localtunnel.github.io/www/ and https://loca.lt/ (which
  sends to https://theboroer.github.io/localtunnel-www/), and the two
  `/terms` above, read on 2026-11-10 through read.web.pkgforge.dev and
  fetch.web.pkgforge.dev
- [X569-1] `ekzhang/bore` at commit `00a735a89917` (2026-02-04; release
  `v0.6.0` of 2025-06-09 before it): `src/shared.rs`, `src/client.rs`,
  `src/server.rs`, `src/auth.rs`, `src/main.rs` and `README.md`, read on
  2026-11-10 through the forge and fetch services of web.pkgforge.dev
- [X569-2] `ekzhang/bore`'s issues 150 (2024-12-29, its author's comments
  of 2025-01-09), 170 (2025-06-24) and 202 (2026-09-08, its author's
  comment of 2026-09-19), read on 2026-11-10 through the forge service of
  web.pkgforge.dev; `http://bore.pub/` through its fetch service timed out

Read on 2026-11-06 through the services of web.pkgforge.dev (forge, fetch,
read and domain), for T-541 and T-546. No croc relay and no tracker was
contacted: each fact is from a project's own repository or specification.

- [Y1] `schollz/croc:README.md` and `schollz/croc:src/publicrelay/publicrelay.go`
  at v11.6.4 (released 2026-11-05); the README's "Use a Proxy" (`--socks5`
  alone)
- [Y2] `schollz/croc:src/tcp/tcp.go`, `src/comm/comm.go`,
  `src/crypt/crypt.go` and `src/tcp/defaults.go` at v11.6.4
- [Y3] `schollz/croc:src/webrelay/webrelay.go` at v11.6.4 (`/ws`, its
  allowlist of ports, `OriginPatterns`)
- [Y4] https://www.bittorrent.org/beps/bep_0003.html (the tracker's
  request and its answer)
- [Y5] `webtorrent/bittorrent-tracker:server.js` and
  `lib/server/parse-websocket.js` at 11.2.3 (the offers, the answer,
  `numwant`)
- [Y6] https://www.bittorrent.org/beps/bep_0015.html (the UDP tracker)
- [Y7] `webtorrent/bittorrent-tracker:README.md` at 11.2.3, as [W21]
- [Y8] `webtorrent/create-torrent:index.js` (its default `announceList`)
- [Y9] Read on 2026-11-10 through fetch.web.pkgforge.dev,
  forge.web.pkgforge.dev and read.web.pkgforge.dev, for T-694; no croc
  relay or bridge was contacted: `schollz/croc:src/codephrase/codephrase.go`,
  `src/cli/cli.go`, `src/models/constants.go` and `web/src/protocol/pake.ts`,
  `relay.ts`, `transport.ts` and `key.ts` at v11.6.4;
  `schollz/pake:pake.go` at v3.2.0 (croc's `go.mod`); `tscholl2/siec:siec.go`
  at `c2c6f6198406`; and the pages `https://getcroc.com/`, `/terms`,
  `/privacy` and `/tos` through read.web.pkgforge.dev (each the site's own
  page, with no terms)

Read on 2026-11-10 through the services of web.pkgforge.dev (forge, fetch and
search), for T-538, T-539 and T-540. No ZeroTier, Tox or Yggdrasil node or peer
was contacted: each fact is from a project's own repository, documents or
public list, or from a page that the services returned.

- [Z1] `zerotier/ZeroTierOne:service/OneService.cpp` at `dev`
  (`ZT_TCP_FALLBACK_RELAY`, `ZT_TCP_FALLBACK_AFTER`, `ZT_TCP_TUNNEL_HELLO`,
  the record written by `nodeWirePacketSendFunction`, `forceTcpRelay`,
  `tcpFallbackRelay`)
- [Z2] `zerotier/ZeroTierOne:tcp-proxy/tcp-proxy.cpp` and
  `tcp-proxy/README.md` (the frame, the ports above 1024, the datagrams of 16
  bytes or more)
- [Z3] `zerotier/pylon:README.md` and `pylon.cpp` (`reflect`, "a `reflect`
  instance is just a tcp-proxy"); MPL-2.0, last pushed 2025-07-25
- [Z4] https://docs.zerotier.com/relay/, https://docs.zerotier.com/whitelist/,
  https://docs.zerotier.com/protocol/ (ad-hoc networks, controllers),
  https://docs.zerotier.com/roots (Earth's roots)
- [Z5] `zerotier/ZeroTierOne:LICENSE.txt`, `LICENSE-MPL.txt`,
  `nonfree/LICENSE.md`; https://www.zerotier.com/tos
- [Z6] `zerotier/ZeroTierOne:node/Packet.hpp` (the verbs), `node/Identity.cpp`
  (the hashcash), the repository's tree (sizes of `node/`), crates.io's search
  for `zerotier`
- [Z7] `TokTok/c-toxcore:docs/TCP_Network.txt`, `toxcore/TCP_common.h`,
  `toxcore/TCP_server.c`, `toxcore/TCP_server.h`; GPL-3.0
- [Z8] https://nodes.tox.chat/json (`last_scan` 1794285053, 2026-11-10
  04:30:53 UTC)
- [Z9] `tox-rs/tox` (GPL-3.0, `tox_core/src/relay/`, `tox_packet/src/relay/`),
  crates.io's `tox` 0.1.1 and `tox-node` 0.1.1 (both 2020-12-27),
  `TokTok/spec` (GPL-3.0)
- [Z10] `yggdrasil-network/public-peers` (the files of each country and its
  `README.md`, counted by scheme and port)
- [Z11] https://publicpeers.neilalexander.dev/ (status of 2026-11-10 04:02
  UTC, and its advice on peers)
- [Z12] `yggdrasil-network/yggdrasil-go` at v0.5.15: `src/core/link_ws.go`,
  `link_wss.go`, `version.go`, `link.go`, `LICENSE`
- [Z13] `Arceliar/ironwood` (MPL-2.0): `README.md`, `network/`, `encrypted/`,
  `types/packetconn.go`; crates.io's search for `yggdrasil`

Read on 2026-11-10 through the services of web.pkgforge.dev (fetch, read,
search, forge, domain and archive), for T-542, T-547 and T-579. No
broker, relay, bootstrap node or network named above was connected to:
each fact is from a project's own repository, document or terms, or from
a service's answer about a name.

- [H1] `holepunchto/hyperdht:README.md`, `package.json` (6.36.0, MIT) and
  `lib/constants.js` (`BOOTSTRAP_NODES`), on its default branch
- [H2] `holepunchto/hyperdht:docs/handshake.md`, `lib/connect.js`,
  `lib/holepuncher.js` and `lib/nat.js`
- [H3] `holepunchto/blind-relay:README.md` (Apache-2.0), and
  https://docs.pears.com/p2p/how-to/connect-to-peers/relay-connections-through-a-blind-relay/
- [H4] `holepunchto/dht-rpc:README.md` and `package.json`
- [H5] `holepunchto/hyperswarm-dht-relay:README.md` and `package.json`
  (0.4.3, ISC); `MiguelMedeiros/ghostly:docs/wisps/103-hyperdht.md`
  (its browser profile: "none runs by default")
- [H6] `Rightbracket/peeroxide:README.md`, `Cargo.toml`,
  `peeroxide-dht/Cargo.toml` and `libudx/Cargo.toml` (1.7.4); the licence
  of `peeroxide-dht` 1.3.1 in docs.rs's page of its source; the
  repository's record in forge.web.pkgforge.dev (20 stars, last push
  2026-11-03)
- [L1] `libp2p/specs:relay/circuit-v2.md`
- [L2] `libp2p/go-libp2p:p2p/protocol/circuitv2/relay/resources.go` and
  `relay.go`
- [L3] `ipfs/kubo:docs/config.md`: `Swarm.RelayService` and its limits;
  `AutoTLS` (the `*.libp2p.direct` certificate); `Addresses.Swarm`
- [L4] `libp2p/rust-libp2p:protocols/relay/src/behaviour.rs` and
  `Cargo.toml` (`libp2p-relay` 0.23.0, MIT)
- [L5] `libp2p/rust-libp2p:transports/websocket/Cargo.toml`
  (`libp2p-websocket` 0.46.0); its licence in forge.web.pkgforge.dev
- [L6] The search of 2026-11-10 through search.web.pkgforge.dev for a
  list of relay v2 nodes on `/tcp/443/wss`: only the protocol's pages and
  the code of the relays came back
- [M1] https://www.hivemq.com/mqtt/public-mqtt-broker/,
  https://www.mqtt-dashboard.com/ and
  https://www.hivemq.com/demos/websocket-client/
- [M2] https://www.emqx.com/en/mqtt/public-mqtt5-broker
- [M3] https://test.mosquitto.org/
- [M4] https://mqtt.eclipseprojects.io/, the Wayback Machine's capture
  20250315152050 through archive.web.pkgforge.dev; the live page answered
  504 through read.web.pkgforge.dev on 2026-11-10
- [M5] https://www.shiftr.io/try
- [M6] https://www.shiftr.io/docs/broker/mqtt-interface
- [M7] https://www.shiftr.io/legal/cloud-tos and
  https://www.shiftr.io/legal/terms-of-service
- [M8] domain.web.pkgforge.dev: `/category` for `public.cloud.shiftr.io`,
  `broker.hivemq.com`, `broker.emqx.io`, `test.mosquitto.org` and
  `mqtt.eclipseprojects.io`; `/dns` and `/certs` for shiftr.io's names
- [M9] `bytebeamio/rumqtt:rumqttc/Cargo.toml` (0.25.1)
- [P1] https://docs.bsky.app/docs/advanced-guides/firehose
- [P2] https://docs.bsky.app/docs/advanced-guides/api-directory
- [P3] https://bsky.social/about/support/tos (last updated 14 August 2025)
- [P4] http://fep.swf.pub/fep/ae0c/fep-ae0c.html (FEP-ae0c, an
  informational description of the Mastodon and LitePub relays)
- [P5] https://joinfediverse.wiki/Fediverse_relays
- [P6] https://blog.waku.org/2024-07-10-rln-v2-stateless-light-clients and
  https://blog.waku.org/2024-03-26-waku-network-tech-overview, read in
  search results (the blog answers a challenge to a reader)
- [P7] https://blog.waku.org/explanation-series-rln-relay, read in a
  search result
- [P8] `logos-messaging/specs:standards/core/lightpush.md`
- [P9] https://fleets.status.im/ (its JSON, `fleets` and `meta`)
- [P10] https://docs.xmtp.org/chat-apps/core-messaging/create-a-client and
  https://docs.xmtp.org/intro/faq, read in search results
- [P11] https://docs.xmtp.org/fund-agents-apps/calculate-fees and
  https://docs.xmtp.org/fund-agents-apps/run-gateway, read in search
  results; `xmtp/smart-contracts:doc/architecture.md` (payers)
- [P12] `xmtp/gateway-console:.env.example` ("'dev' = direct connection to
  dev network (no gateway)")
- [P13] https://docs.xmtp.org/llms/llms-agents.txt ("dev for using the
  XMTP test network")
- [P14] https://xmtp.org/reference/limits,
  https://docs.xmtp.org/agents/deploy/rate-limits and
  https://xmtp.org/get-started/run-the-backend/
- [P15] https://pub.dev/packages/xmtp_plugin (libxmtp "links against
  platform-specific C libraries (OpenSSL, etc.)") and
  `xmtp/xmtp-qa-tools:README.md` (libxmtp on openmls), read in search
  results
- [P16] https://docs.farcaster.xyz/developers/guides/basics/hello-world
- [P17] https://nownodes.io/blog/what-is-farcaster/, a secondary source,
  read in a search result
- [P18] https://snapchain.farcaster.xyz/reference/httpapi/message

T-572, T-573 and T-577 (read on 2026-11-10 through the services of web.pkgforge.dev):

- [R572-1] https://0x0.st/, its capture of 2025-12-02 (`20251202063424`) in the Wayback Machine,
  through archive.web.pkgforge.dev, whole: the fields, the retention formula, the tokens, the
  notes for authors and the "Terms of Service"; `git.0x0.st/mia/0x0`, `instance/config.example.py`
  (the software's defaults, 256 MiB and 30 to 365 days; the live site's own are 512 MiB, in the capture)
- [R572-2] http://tmpfiles.org/api
- [R572-3] http://tmpfiles.org/tos (effective 2025-12-01) and http://tmpfiles.org/about
- [R572-4] https://litterbox.catbox.moe/tools.php
- [R572-5] https://litterbox.catbox.moe/ and https://litterbox.catbox.moe/faq.php
- [R572-6] https://catbox.moe/legal.php
- [R572-7] https://temp.sh/ (and `/faq`, 404)
- [R572-8] https://pastebin.com/doc_api
- [R572-9] https://paste.rs/
- [R572-10] https://uguu.se/faq; `bashupload.com`: Cloudflare error 1016 through fetch.web.pkgforge.dev
- [R573-1] https://www.v2fly.org/developer/protocols/vmess.html
- [R573-2] https://xtls.github.io/en/config/outbounds/vmess.html
- [R573-3] `v2fly/v2ray-core:proxy/vmess/aead/kdf.go`
- [R573-4] https://www.v2fly.org/config/protocols/vmess.html (the Chinese page; the English page
  at `/en_US/` says its documentation is missing)
- [R573-5] https://xtls.github.io/en/config/transports/websocket.html
- [R573-6] `v2fly/v2ray-core:transport/internet/websocket/dialer.go`
- [R573-7] `v2fly/v2ray-core:proxy/vmess/encoding/client.go`
- [R573-8] https://raw.githubusercontent.com/barry-far/V2ray-Config/main/All_Configs_Sub.txt and
  https://raw.githubusercontent.com/mahdibland/V2RayAggregator/master/sub/sub_merge.txt, through
  fetch.web.pkgforge.dev, counted by a script on 2026-11-10 (no node was tried)
- [R577-1] https://github.com/tomphttp/specifications/blob/master/BareServerV3.md
- [R577-2] https://github.com/tomphttp/specifications/blob/master/BareServerV2.md
- [R577-3] `tomphttp/bare-server-node:src/BareServer.ts` (the options `filterRemote` and `lookup`)
  and its README (GPL-3.0)
- [R577-4] https://github.com/nirholas/openbare (its README)
- [R577-5] https://domain.web.pkgforge.dev/openbare.xyz (its category, and the RDAP answer 403)

T-738 (read on 2026-11-12 through the services of web.pkgforge.dev; nothing was uploaded):

- [R738-1] https://domain.web.pkgforge.dev/dns/ for `tmpfiles.org`, `litterbox.catbox.moe`,
  `litter.catbox.moe`, `temp.sh` and `0x0.st`
- [R738-2] https://fetch.web.pkgforge.dev/https://0x0.st/ (500, through the egress `cf-fetch`), and
  the captures of https://0x0.st/ since 2026-06 listed by archive.web.pkgforge.dev (the Wayback
  Machine's)
- [R738-3] https://0x0.st/, its capture of 2026-11-03 (`20261103083434`) in the Wayback Machine,
  through archive.web.pkgforge.dev, whole
- [R738-4] https://domain.web.pkgforge.dev/rdap/ for `tmpfiles.org`, `catbox.moe`, `temp.sh` and
  `0x0.st` (the registry's RDAP, or its WHOIS)
- [R738-5] https://tmpfiles.org/api
- [R738-6] https://tmpfiles.org/tos (effective 2025-12-01) and https://tmpfiles.org/about
- [R738-7] https://litterbox.catbox.moe/tools.php and https://litterbox.catbox.moe/
- [R738-8] https://litterbox.catbox.moe/faq.php, https://catbox.moe/faq.php and
  https://catbox.moe/legal.php
- [R738-9] `evangit2/tmp-cli:tmpcli` (a third party's client of temporary file hosts, read by
  fetch.web.pkgforge.dev): tmpfiles.org's `/dl/`, temp.sh's POST, Litterbox's and 0x0.st's answers
- [R738-10] https://temp.sh/, and its `up.sh` and `temp.sh.sxcu` (404)
- [R738-11] https://fileshot.io/vs/temp-sh, in a search result (a secondary source, not taken)
- [R738-12] https://www.shiftr.io/docs/broker/mqtt-interface and
  https://www.shiftr.io/docs/broker/http-interface

T-566 and T-567 (read on 2026-11-13 through the services of web.pkgforge.dev: forge, domain and
archive; podssh connected to neither service):

- [R566-1] `xmit-dev/srv.us:backend/main.go` and `backend/go.mod` at `c153c354fbb622dfa786e73e8f767e50449ba8d1`
  (0BSD; GitHub's API answers `pcarrier/srv.us` with it, and the README links `xmit-co/srv.us`), through
  https://forge.web.pkgforge.dev/github/repos/xmit-dev/srv.us/contents/backend/main.go
- [R566-2] podssh's vectors, computed on 2026-11-13 by the steps of [R566-1] with Python's
  `hashlib.sha256` and `base64.b32encode`, on the public keys of RFC 8032, section 7.1, tests 1
  and 2 (https://www.rfc-editor.org/rfc/rfc8032#section-7.1)
- [R566-3] `xmit-dev/srv.us:README.md` and `non-http.md` at the same commit
- [R566-4] https://archive.web.pkgforge.dev/capture/20220517230203/https://github.com/pcarrier.keys
  and https://forge.web.pkgforge.dev/github/users/pcarrier/keys: neither key gives the README's
  sample, so it is no vector
- [R566-5] https://domain.web.pkgforge.dev/dns/srv.us, `/dns/zzrmnvgfo2simj7f57nztj24qq.srv.us`,
  `/rdap/srv.us` and `/category/srv.us`
- [R567-1] `klipitkas/tunnl.gg` at `ea47661c5bc75554a5ec4393636c07241836c0d0` (MIT):
  `pkg/server/ssh.go`, `auth.go`, `accounts.go`, `keycommand.go`, `http.go`, `pkg/config/config.go`,
  `pkg/subdomain/subdomain.go`, `pkg/tunnel/logbuffer.go`, through forge.web.pkgforge.dev
- [R567-2] `klipitkas/tunnl.gg:README.md` at the same commit ("Keep the same URL", "JSON output for
  scripts and agents", "Limits and protection", "Troubleshooting")
- [R567-3] https://domain.web.pkgforge.dev/dns/tunnl.gg, `/dns/proxy.tunnl.gg` and
  `/dns/calm-fox-00000001.tunnl.gg`
- [R567-4] https://domain.web.pkgforge.dev/rdap/tunnl.gg (the WHOIS of `.gg`) and
  `/category/tunnl.gg`

Read on 2026-11-10 through the services of web.pkgforge.dev (read, fetch, domain, ip and search),
for T-623, T-624 and T-626. No host of these services was connected to; each fact is from a
project's own repository or document, or from an index, and a path with a name before its colon
is a file of that repository.

- [SM1] https://smee.io/ and https://github.com/probot/smee.io (its README: "How it works",
  "Deploying your own Smee.io", the FAQ)
- [SM2] `probot/smee.io:lib/server.js`, `lib/keep-alive.js`, `lib/event-bus.js`, `LICENSE` (MIT)
  and `package.json` (`"license": "ISC"`), at the default branch
- [SM3] https://domain.web.pkgforge.dev/category/smee.io, `/dns/smee.io` and `/tls/smee.io`;
  https://ip.web.pkgforge.dev/20.119.128.0 (AS8075)
- [SM4] https://smee.io/terms and https://smee.io/privacy, read through the read service
- [SM5] https://github.com/probot/smee-client (ISC; "the standard proxy server environment
  variables")
- [HC1] https://github.com/akazwz/hostc (its README, Apache-2.0), https://hostc.dev/ and
  https://hostc.dev/llms.txt, https://www.npmjs.com/package/hostc, and GitHub's record of the
  repository (created 2026-04-16, last push 2026-11-06)
- [HC2] `akazwz/hostc:docs/protocol.md` (version 5 at `c19ff67`; version 6 at `7ea9401`, with
  `packages/client/src/tunnel.ts`, `apps/server/src/limits.ts` and `tunnel.ts`),
  `packages/protocol/src/constants.ts`,
  `packages/client/src/connection.ts` and `api.ts`, `apps/server/src/index.ts`,
  `apps/server/cloudflare.config.ts`, `apps/cli/tsdown.config.ts` and
  `docs/self-hosting.md`
- [HC3] https://hostc.dev/sitemap.xml, https://hostc.dev/terms (`404`); domain.web.pkgforge.dev
  `/category/hostc.app`, `/category/hostc.dev`, `/dns/hostc.dev` and `/tls/hostc.app`
- [TM1] `robbie-cahill/tunnelmole-client:README.md`, `LICENSE.md`, `config.ts`,
  `config-instance.example.ts`, `message-handlers.ts`, `src/websocket/connect.ts` and
  `src/message-handlers/forwarded-request.ts`, `src/messages/*`
- [TM2] https://tunnelmole.com/docs/Tunnelmole_Terms_Of_Service.pdf, https://tunnelmole.com/docs/
  and https://github.com/robbie-cahill/tunnelmole-service (AGPL-3.0)
- [TM3] https://domain.web.pkgforge.dev/category/tunnelmole.com
- [SH1] https://github.com/EpicEric/sandhole and https://codeberg.org/sandhole/sandhole (README);
  https://sandhole.com.br/ (the book: `configuration.html`, `cli.html`, `faq.html`,
  `exposing_your_first_service.html`); `EpicEric/sandhole:src/entrypoint.rs`, `src/ssh/auth.rs`
  and `Cargo.toml`
- [SH2] https://domain.web.pkgforge.dev/category/sandhole.com.br
- [IP1] https://github.com/eepnet/emissary (README; `docs/router-configuration.md`,
  `docs/embedding-overview.md`, `emissary-core/Cargo.toml`, `emissary-util/src/reseeder.rs`),
  GitHub's record of it (MIT and Apache-2.0, v0.4.0, languages)
- [IP2] https://geti2p.net/spec/ntcp2 and
  https://i2pd.readthedocs.io/en/latest/user-guide/configuration/
- [NY1] https://github.com/nymtech/nym (README); https://nym.com/docs/developers/rust and its
  pages `stream`, `importing` and `mixnet/tutorial`;
  https://docs.rs/nym-sdk/latest/nym_sdk/mixnet/struct.MixnetClientBuilder.html;
  https://nym.com/blog/nym-pay-as-you-go; https://nym.com/docs/network/mixnet-mode;
  https://nym.com/docs/operators/nodes/nym-node/configuration/proxy-configuration;
  https://crates.io/api/v1/crates/nym-sdk
- [NY2] https://validator.nymtech.net/api/v1/nym-nodes/described, read through the fetch
  service on 2026-11-10 (the fields `declared_role` and `mixnet_websockets`)
- [CJ1] https://github.com/cjdelisle/cjdns (README; `doc/peering.md`, `doc/non-root-user.md`,
  `doc/Whitepaper.md`) and https://github.com/hyperboria/peers (README)
