# The relay

podssh talks to a WebSocket-to-TCP relay. The relay's own document is the
contract. This page gives the parts that podssh uses, and how podssh selects
relay hosts. [carriers.md](carriers.md) studies the carriers that need no such relay.

- The live contract: <https://tcp.ssh.relay.ajam.dev/llms-full.txt>
- The pinned copy that the tests use:
  [`crates/podssh-probe/tests/spec/relay-spec-2027-01-02-r2.txt`](../crates/podssh-probe/tests/spec/relay-spec-2027-01-02-r2.txt)
- The version checked: `2027-01-02-r2` (read 2027-01-01). podssh's relay role
  serves [`2026-10-03-r2`](../crates/podssh-probe/tests/spec/relay-spec-2026-10-03-r2.txt);
  the last section of this page says what changed since.

The relay publishes a version, and the version changes. When `/health`
gives a different version, the live document is correct. Read it again, then
update the pinned copy and this page in the same commit.

```sh
curl -sS https://tcp.ssh.relay.ajam.dev/health
curl -sS https://tcp.ssh.relay.ajam.dev/llms-full.txt | sha256sum
```

With the binary alone, `podssh relay spec` reads both, and checks the
document against the facts that podssh was built with
(`crates/podssh-probe/facts/relay-facts.toml`): `ok`, or a `FAIL` line for
each fact that the relay changed, and exit 1. `--document FILE` checks a
copy instead. `scripts/check-relay-spec.py` checks the same facts, and CI
asks both for one verdict (`scripts/relay-spec-agree.py`).

Each fact names its line of the document as a hint, and the heading that it
stands under (T-338). A fact is read at its line first, then on each line of
its section: a line that the relay inserts above a fact moves the fact
within its section, and it holds, with a `note` line that names the old line
and the new one, for the hint to be moved by hand; a fact that left its
section, or changed, fails. The checks exit 0 when each fact holds, 1 when
one changed, and 2 (69 for `podssh relay spec`) when the relay could not be
read; CI tries a relay that cannot be read twice more, 60 s apart, and a
changed fact fails at once.

`.github/workflows/relay-watch.yml` runs the check each day, and by hand,
with no push: a fact that changed opens one issue, titled with the pin and
the facts that failed; a document that could not be read in three runs in a
row, one. The same run reads the expiry of the relay's domain from its RDAP
record (`scripts/check-domain.py`: the registry's server by IANA's
bootstrap, then rdap.org): exit 1, and an issue, when it is less than 90
days ahead; 2, never a pass, when no record was read. A run by hand takes
`dry_run`, which opens no issue, and `plant` (`moved-section`, `unreadable`)
to prove each path.

## podssh's own relay (T-169)

Since the operator's ruling Q63 (2026-11-02, [mesh.md](mesh.md)) the relay
is also a role of podssh itself: `podssh relay serve` serves the forward road
of this contract, so that a user who runs it on a host of their own needs no
other party, and each client of podssh reaches it unchanged.

```sh
podssh relay serve --listen 0.0.0.0:443 --cert fullchain.pem --key key.pem --mint anyone
podssh relay serve --listen 0.0.0.0:443 --acme relay.example.org --mint anyone
podssh ssh --relay-host relay.example.org user@target
```

It serves `/health` (the service `tcp-ssh-relay`, the version `podssh
VERSION`), `/v1/mint`, `/connect/<host>/<port>` with `?dial=lazy`,
`?precheck` and `?family`, `/relays.json`, `/trace` and `/llms-full.txt`
(this deployment's own document, made at each request from its `Host`, its
flags and its roads, with the contract's headings and each line that
`podssh relay spec` checks; T-1125). Its limits are the ones below. A target is dialed only
once each address of its name is public, and port 25 is refused; a `403`
names the target and "not in the ALLOW list", as the client reads a policy
refusal. Between that and `--allow-private`, which dials each address,
`--routes RANGES` lists private ranges (`ADDR/BITS` or one address,
separated by commas, as an exit's `--routes`; T-635): a target is dialed
when each address of its name is public or inside one of them, and another
gets the refusal of a role with no range, in the same words, so a client
reads nothing new; the role's line on stdout adds "nor in a range of
--routes". Port 25 stays refused inside a range. A prefix that sets bits
past it (`10.0.0.5/8`) is refused at the start with the network that it
names, by the role and by an exit, and `--routes` beside `--allow-private`
is refused (64). The first line names the ranges. The list is one for each
token that the role mints, with no ports and no names: a name is admitted
by its addresses, as they resolve on the role's host at each dial. A name that does not resolve, that resolves to an address that is
not public, or that has no address of the family asked for gets one
sentence, `HOST:PORT not in the ALLOW list: this relay dials no address of
it`, which names no address, so that a holder of a token cannot map the
role's own network by names (GitHub #126); the role's line on stdout keeps
the cause. Each write waits for the reader on the other side, so no queue of a
session grows without a bound, and on Linux each socket of the role holds at
most 128 KiB unsent (`TCP_NOTSENT_LOWAT`), so a slow reader ties a few
hundred KiB of the host to its session, not the MiB of a send buffer that
the kernel grew (T-336; measured: a forward client that read 16 KiB/s left at
most 378 KB past its target, 4.9 MB before the bound).
The key is a P-256 key in PEM, signed in pure Rust as podssh's other TLS is;
a token is the contract's form under a secret of the run, so a restart ends
each token. The certificate is read again on SIGHUP, and when its files
change, so that a renewal needs no restart (T-447): the next handshakes take
the new pair, each session that is open goes on, and a pair that does not
load, or whose key is not its leaf's, is said while the old one stays.
`--acme NAME` takes a certificate for NAME from Let's Encrypt (or the CA of
`--acme-directory URL`) by TLS-ALPN-01 on the role's own listener, keeps it
in the cache and renews it in the role 30 days before its end; the client
of ACME is the binary's, on aws-lc-rs, and the role's TLS stays podssh-ws's.
Its reverse road (T-427) is in "The relay role's reverse road", below, the
role behind a quick tunnel, with no listener, after it, and its targets
through the host's `HTTPS_PROXY` in "The relay role's way out" (T-457).
An IPv6 target that its host cannot route out gets a `502` before the
upgrade, which says so ("IPv6 targets", below; T-253). Its listener takes
the cleartext road beside TLS, by the first byte of each connection, with
tokens of one session alone ("The cleartext road", below; T-326). For a
proxy that refuses the upgrade, its HTTP road carries the same sessions over
plain requests ("The relay role's HTTP road", below; T-319). A client whose
TLS chooses `h2` gets HTTP/2 with extended CONNECT, so that the sessions of
one process are streams of one connection ("The relay role's HTTP/2",
below; T-321).
Beside the contract, `/v1/layer/<host>/<port>` carries a forward session in
the resumable layer, so that the role keeps a standard sshd's connection
across a drop of the client's link ("The relay role's resumable layer",
below; T-173).

Each event of the role is one line on stdout (T-1016). Its own words come
first, unchanged, so that an owner greps a line by its first word and a
harness counts them; then its fields, each one `KEY=VALUE` with no space:
`client=ADDR`, the client's address (`-` where the role does not know it),
`pair=NAME` where the event is a reverse pair's, and `target=HOST:PORT`
where the event has one; last, `at=TIME`, the time of the line in UTC
(RFC 3339, to the second), on each line:

```text
h2 client=203.0.113.7 at=2026-11-26T10:00:00Z
upgrade client=203.0.113.7 target=github.com:22 at=2026-11-26T10:00:00Z
end gone: the client went with no Close client=203.0.113.7 target=github.com:22 at=2026-11-26T10:04:12Z
```

A refusal reads `refused STATUS` and the words that the client got, as
`refused 403 forward: 140.82.112.3:25 not in the ALLOW list: port 25 is
refused`. A cause that the client does not get follows in parentheses: a
name that does not resolve, or not to a public address (`refused 403
forward: HOST:22 not in the ALLOW list: this relay dials no address of it
(no address: ...)`), and why a reverse request found no pair (`refused 403
reverse: forbidden (a rotation: no pair of its name is held)`), which names
the kind of request and never the name or the token that the client sent
(T-1125). Each request is one line: one attempt of a client can make two
requests, so two lines, and the role does not join them, as it cannot
tell a retry from a second client at one address. A node's start asks for
its socket once with no token, to learn whether its way takes the upgrade
(Q65); the role answers that `403 reverse: forbidden` as the contract says,
and its line reads `probe 403 reverse: forbidden (...)`, so that a healthy
start shows no refusal.

The lines that name a client and a target are a session's of the forward
road, of the resumable layer and of the HTTP road: `upgrade`, `upgrade
layer`, `layer resumed`, `close CODE`, `end client`, `end gone: ...`, `end
close CODE REASON`, `refused 502 ...`, a refusal of the policy, and the
road's `http open`, `http open layer`, `http close CODE`, `http one open`,
`http one open layer` and `http one close: ...`. A link of the layer that
the road carries names the road's client. The reverse road's lines
(`reverse node`, `reverse open`, `reverse spare taken`, `reverse pair`,
`reverse stop`, `reverse renew`, `reverse rotate`, `reverse halt`, `reverse
leg token` and the others) name the client and the pair, never a target:
a pair's name is no `HOST:PORT`. A node or an operator that comes by a
carrier of the client's own process has `client=-`. `h2`, `quic`, `mint`,
`mint once` and `relays.json` name the client alone. The other lines
(`iroh:`, `derp:`, `sshd from ...`, `publish ...`, `cleartext ...`, `leg
drawn`) keep their words, which name what they name, and end with the
time. A field's value never holds a space: a space or a control character
in a target is shown as `?`. A reader takes the words
as the line before its last fields, and a field by its key
(`podssh_relay::serve::said`); a line of the stand-in relay
(`scripts/fake-relay.py`), which has no fields, reads the same way. A
journal stamps each line itself, and the time stays: the one shape holds
wherever stdout goes. The role behind a node's quick tunnel says the same
lines on the node's stderr, with no time, as the node's other lines.

A port below 1024 needs a privilege for its bind alone: a start as root, or
the file capability `cap_net_bind_service` on the binary. On Linux the role
gives up each capability of its start once its listener is bound, before its
runtime makes a thread (T-629): `PR_SET_NO_NEW_PRIVS`, each capability of
the bounding set where `CAP_SETPCAP` allows it, and `capset` with the
effective, permitted and inheritable sets empty. Linux keeps them for each
thread, so the process's first thread, which waits while another runs the
command, does the same on itself; then each thread of `/proc/self/task` is
read again. A step that fails, or a thread that keeps a capability, stops the
start (78); a start that held none asks for no new privileges alone, and says
nothing. The uid and the gid stay: a start as root stays uid 0, which may
still write each file that root owns, and its first line says so; a user of
its own with the file capability binds the port with none of root's. A file
of another owner that the role reads again (its certificate, the file of
`--pairs`, the cache of ACME) must let it read by its mode, and a reload that
cannot read it says so and keeps the pair that it serves. Other systems have
no such sets.

## A cover site, and the credential of its name (T-764, T-767)

A relay whose name is public has no reason to answer as itself. With
`--cover DIR` the role's own TLS name answers as a static site from DIR,
while a name that the role terminates keeps the same name and the same
certificate on both sides of its cover: a client that proves a cover
credential gets the tunnel, and a visitor who asks with no credential gets a
page. The cover does not add a second certificate and does not answer on
behalf of a name that it forwards.

```sh
podssh relay serve --listen 0.0.0.0:443 --cert fullchain.pem --key key.pem \
  --cover ./site --cover-server "nginx/1.24.0" --control-socket ./relay.sock \
  --mint anyone
```

`--sshd` is refused with `--cover` (64): an SSH client of the covered port
would name the role that the site hides. Serve the sshd on another port, or
without a cover.

A certificate of more than one name is a warning, not a refusal: the role
must terminate only the names that `--cover-name NAME` gives (repeatable,
the first is the role's own name), and every other name of the leaf either
forwards through `--publish NAME=PAIR` or is unknown and gets the site's
404. A `--cover-name` that the leaf does not hold is refused at the start
(78). When `--publish` names a name that `--cover` terminates, the start is
refused (64): one name is served by one of the two, never both.

A name that `--publish NAME=PAIR` forwards is not terminated by the role.
The connection passes to the pair's node, which terminates TLS itself and
presents its own certificate, not the role's leaf. The test
`a_role_owns_a_name_locally_and_forwards_another_on_one_certificate` compares
the two connections on the role's own name, unauthenticated and authenticated,
and gets one chain and one observable surface; it separately asserts that the
forwarded name presents the node's own leaf.

The tree is read once at the start (`pod-cover` reads it): `index.html` for
`/` and a directory, each asset with its type, `robots.txt`, and the site's
own `404.html` when it has one. A request that is no route of the contract
gets the site's own response, and a path that leaves the tree (`..`, an
escaped separator, a link outside DIR) gets the site's 404, never a file
outside it. An unknown `Host`, or a name that is not the certificate's, gets
that same 404. The `Server` header is `--cover-server VALUE` (default
`nginx`), and a value that names this project is refused. No body and no
header of an unauthenticated path names PodUtils, the relay, the version or
the contract: the test scans each body for those words.

Under `--cover` the documents and the probes leave the public listener. The
site answers `/health`, `/trace`, `/llms-full.txt`, `/relays.json` and
`/v1/probe/*` with its own 404, and `--control-socket PATH` serves them on a
Unix socket of mode 0600 instead, for the owner alone:

```sh
curl --unix-socket ./relay.sock http://relay/health
```

A socket's address holds 103 bytes of path on macOS and the BSDs and 107 on
Linux. A longer `PATH` (a scratch directory under macOS's `$TMPDIR` passes it)
is bound at `PATH` through a short way to it (pod-core's `bind_staged`:
`/proc/self/fd` on Linux, else a link under `/tmp` or `/var/tmp`), and the
first line says so: a client then reaches it by a shorter way, a relative path
or a link of its own. A path that no short way serves is refused (78), on one
line.

`/v1/mint` stays public, and under `--cover` it answers a `POST` with a body
alone: another method gets `405` with `Allow: POST`, and an empty body gets
`400`. The token roads of the tunnel (`/connect/`, the layer's links,
`/v1/layer/`, `/v1/mailbox`, `/v1/leg/`, `/v1/http/`, `/derp`, `/v1/pair`)
stay, and each takes the cover credential before its own token. On a TLS
connection the role reads `X-Cover-Credential` and admits it against the
pinned issuer key, the connection's name, the exporter of that handshake and
the signatures it has already spent; a missing, wrongly keyed, wrongly named,
expired or replayed credential gets the site's exact 404, with the site's
`Server` and page. `/v1/delegate` is the one token road that issues a
credential, so it takes `X-Relay-Token` alone and the site's 404 without it.
A new route of the router is in the allow-list of
`crates/podssh-relay/src/serve/surface.rs`; a route that is not in it is not
served, and the test of the list fails when the list changes without review.
`crates/podssh-relay/tests/relay_serve_cover.rs` asks each path on the public
listener and on the socket;
`crates/podssh-relay/tests/relay_serve_cover_credential.rs` sends one
unauthenticated request to every row of the router and requires the site's
exact 404, skipping only a row whose feature or runtime road is off.

The cleartext road beside TLS is the site too. Under `--cover` it serves the
site's pages, with the site's `Server`, and answers each path of the role with
the site's exact 404: this road has no handshake exporter, so no cover
credential can bind to it, and it serves no mint, token or tunnel. A client
that reaches only this road gets the site, never a hint of the role.

`--cover-script FILE` loads a TOML measurement of record sizes, timings and
the split policy, and refuses a missing script or one with no date or no
`cover_version` at the start (78). The role checks it there and keeps its
replay; the tunnel's records are **not** shaped by it (checked 2026-11-23; PodUtils/podnet#491), so
the script is a measured plan, not a live cover.

### The delegated credential (T-765, T-766)

A client that authenticated with a token at `POST /v1/delegate` gets a
temporary credential of the same name, bound to that TLS connection:

```sh
curl --cacert root.pem --resolve relay.example.org:443:203.0.113.7 \
  -X POST -H "X-Relay-Token: $TOKEN" \
  -d '{"subject_key":"<the 32 bytes of the client key, in hexadecimal>"}' \
  https://relay.example.org/v1/delegate
```

The credential is an application-layer record signed with Ed25519, with the
fields `issuer`, `name`, `not_before`, `not_after`, `subject_key` and the
SHA-256 of the connection's TLS exporter, plus its signature and the
issuer's public key. The signing key is the operator's, not a value derived
from the leaf certificate. The relay pins its public half with
`--cover-issuer-public HEX`, or takes it from the secret seed file named by
`--cover-issuer-key FILE` (64 hexadecimal digits of the 32-byte seed); with
neither flag it generates an ephemeral key at the start and prints only its
fingerprint. `--cover-issuer-public` alone configures verification: the relay
cannot sign with it, and `/v1/delegate` answers `503`. A secret and a public
half that do not match are refused at the start (78), without printing either.

The relay checks every credential on the live TLS connection, before any
tunnel opens: the pinned key, the connection's name, the window, the
connection's exporter and the signatures it has already spent. A wrong key, a
wrong name, a lapsed window and a replay are each refused by name and each
gets the site's exact 404. The client also checks the signature against the
issuer key delivered on the authenticated connection (`podssh_ws::delegated`),
so a no-op check on either side is not enough for a tunnel.

**This is not RFC 9345 and it is not a TLS delegated credential.** There is
no CertificateVerify, no certificate extension and no wire format of a TLS
handshake; the TLS stack still authenticates the certificate of the name,
and the credential is signed and checked after the handshake. It proves that
the fields were signed by the operator's key for this name and window, not
that the issuer is honest; the exporter binding is what ties the credential
to one connection, and the relay's spent set is what makes it single use.
The role issues no credential over QUIC, whose connection has no exporter
here: a client that asks there with a token gets `503`, and one without a
token gets the site's 404.

`podssh doctor --quick --cover NAME` asks for that credential with the
relay's token and prints it: the issuer and name, the subject key's prefix,
the validity window and that it is bound to the connection's exporter. It
then checks the three refusals by name: a credential of another issuer
(`another name`), a window past its end (`expired`), and another exporter
(`bound to another exporter`). The token itself is never printed. Without a
token the credential line is `????` and says that there is no relay token.

### One name for each deployment (T-768)

Each deployment serves one name of its own: a public CA's, renewed
automatically, by `--acme NAME`, which refuses a wildcard already, or the
owner's own CA's by `--cert`. A `--cert`/`--key` whose leaf names a wildcard,
or not the name that `--acme` asked for, is refused at the start (78) in both
modes, with or without `--cover`. The line names the flag that gave the leaf
(`--cert FILE: the certificate names the wildcard ...`, T-1125); a warning is not enough for a
name that two deployments would share. A leaf of more than one name is a
warning in both modes, because the test harness and a legitimate deployment
may hold two names for the role; under `--cover` each name that the role
terminates must be named by `--cover-name`, so no second name is served
silently. A name whose node is gone fails closed: a published name with no node of its pair closes the
connection before any TLS of the role answers, and the role never presents
its own certificate for it (T-649, `relay_serve_publish`). Two deployments
present two chains and two names, which the test of
`relay_serve_cover.rs` captures from two certificates of the test's.

## How podssh selects relay hosts

The code is in `crates/podssh-relay/`.

1. If `--relay-host`, `PODSSH_RELAY` or the `RelayHost` of podssh's
   settings file (T-048) is given, in that order of precedence, podssh tries
   those hosts in that order: `HOST[:PORT][,HOST[:PORT]...]`, separated by
   commas only.
2. Else, podssh tries the default host `tcp.ssh.relay.ajam.dev`, then up to
   three hosts of its pool. The pool is the `pool[].host` list of
   `/relays.json`, cached on disk. Six measured hosts seed it until a cached
   pool exists. podssh reads the pool again in the background after a token
   mint, when the cache is older than 7 days. Up to four hosts of other
   deployments follow, from a signed list alone ("A signed list of
   deployments", below; T-346).
3. For each host, podssh gets a token, then opens the WebSocket. Each step
   has a limit of 20 s, and the whole attempt has a limit of 45 s.
4. The hosts overlap, as `--relay-failover MODE`, `PODSSH_RELAY_FAILOVER` or
   the settings file's `RelayFailover` says (the flag wins, then the
   variable; T-220). `staggered`, the default: the next host
   starts when the attempt before it has not opened within 2 s, or at once
   when it failed; the first attempt that opens is kept, and of two that
   opened together, the earlier in the list. `parallel`: each host starts at
   once; an attempt that opens waits at most 2 s for each host before it
   that still runs, and then the earliest that opened is kept. `serial`:
   one host at a time, as before T-220, with a limit of 5 s for each step of
   a host that has a successor. A session that opened and is not kept gets
   a Close at once, so the relay frees its target's socket; the target saw
   one short connection, as the relay dials it before the upgrade. One token
   is minted at a time for each deployment: an attempt waits at most 2 s for
   a mint that another has in flight, and then reads the token that it
   cached, or mints at its own host when the first is the silent one.
5. An error that another host can repair (a host that is down, a time-out, a
   proxy 5xx, a relay 503) goes to the next host. Such a host, and one that
   said nothing while a host after it opened, is tried last for 10 minutes, in each run (T-059);
   so is, for 5 minutes, a host whose last 2 sessions its side cut (the link lost, or the relay's close for
   its link to podssh) within 300 s of their open, as `ssh`, the commands that reach a first hop as it does,
   `proxy` and `pipe`'s relay end tell; and a host that opened in the last 10 minutes, with no failure since
   and its last session not cut, is tried first (T-563). The record is `relay-failures.json` in the cache, for
   each road apart: when each host failed and why in a few words, when it last opened and how often, and its
   sessions cut short in a row; a host that opens keeps its entry, with no failure. It holds for a list that the user
   named too, as its order is a preference: a note says "trying HOST last: it failed N s ago (WHY)", and no host is left out. A record from the future, of a clock that
   moved, is ignored; a 502, which is the target's, records nothing. An error that each host
   gives (a policy refusal, a target that does not resolve, a bad token in the environment, a proxy that wants credentials) stops each attempt at once.
6. `ConnectionAttempts` repeats the whole list, with a backoff of 1 s that
   doubles up to 30 s, scaled by a random factor from 0.5 to 1.5.
7. When no host opened a session, and the user named no relay (step 1),
   `podssh ssh` tries the direct road once (T-363): the dial of `--direct`,
   through `HTTPS_PROXY` when one is set, of the family of `-4` or `-6` when
   one is given (T-253), and the server's version line within 10 s. So it
   does, at once, when a host opened a session to an IPv6 target and closed
   it before any byte came ("IPv6 targets", below). One line says so before
   the dial; when both roads fail, a line names both with their times, and
   the exit is the relay's. A list that the user named is the relay alone,
   and `PODSSH_DIRECT=no` or the settings file's `Direct no` turns the
   fallback off ([cli.md](cli.md), "Options of `podssh ssh`").

The sessions of one process share a gate for each relay host, by its name
in any case and its port (T-637, GitHub #135;
`crates/podssh-relay/src/gate.rs`). While the host gave no failure in this
process, up to 8 attempts run at once. A failure that the record of step 5
would keep closes the gate: no attempt for 1 s, then one probe at a time; a
probe that fails doubles the wait up to 30 s, the backoff of step 6, so a
session alone, as the resumable layer's new link is, waits no longer than
its own backoff made it; and any answer of the host opens the gate again: a
session, a refusal by its policy, its 502 for a target. Each attempt takes
the gate's epoch as it is admitted, so the failures of one wave move the wait
once, and a verdict of an older epoch lengthens the wait from its own time
and never shortens it. A mint's `Retry-After` holds the gate longer, up to
300 s. A session held at a host that has a next host in its list goes on to
it at once, with the line `HOST: waits N s after a failure of this process;
trying the next host`; at its last host it waits, which a line says before
its round, as long as its caller's limit (`ConnectTimeout`) lets it. The wait
sits outside the attempt's 45 s, so it is never read as a host that did not
answer, and it records nothing. The gates live in the process: a new command
starts with them open, and the record of step 5 carries what a run learned to
the next.

`podssh relay rank` (T-606) measures each host of the default list's pool
from this host, on demand, one at a time: rounds of a session to
`github.com:22` (`--target`) each, timed to the upgrade with both legs
(T-1176), kept as `relay-rank.json`, a rank for each target, 4 h for its
egress. The order (pod-relay's): failed probes, both legs (else the time to
open), the p95; a tie within 50 ms or 10 % keeps the order given. It is a measure of
this host's path, which `/relays.json`'s rank is not (see "Relay facts for a
client that selects a relay"), and podssh makes no rank unasked unless
`RelayRank auto` asks (Q89, T-608, below).

The default list takes the rank (T-607). While a rank holds for this egress,
step 2's three hosts of the pool are the best three of the rank, and a run
tries the default host at its place among them; the record of step 5 still
moves a host that failed lately to the end. Each run keeps the time to open
of each host that opened in its race (from its dial to the `101`, the token
left out), the last 8 of each host with when and the egress, in the rank's
file; where no rank holds, they order the pool. They cost no connection. A
list that the user named keeps its order. `PODSSH_RELAY_RANK=no`, or the
settings file's `RelayRank no`, gives the pool's order of `/relays.json`, as
before; a variable that is set, and not empty, wins over the file.
`podssh status` gives `relay_order` (`rank`, `rank of another target`, `samples`, `pool` or `off`),
and `podssh doctor` a line `rank` with the list in that order; so does
`podssh relay info`, after the relay's pool, and its `--json` gives
`relay_order` and `relay_list` beside `pool_order` (T-618).

A rank in a session's background (T-608) comes only when the user asks for
it, with the settings file's `RelayRank auto` or `PODSSH_RELAY_RANK=auto`;
never by default (Q89). Then a session of `podssh ssh` that the default list
carries, when no rank of `github.com:22` holds for this egress, probes the default host and the
hosts of its pool in the relay's order, 8 at most in a day, in its own
process, one at a time: the first after the session ran 60 s, then one each
10 s at most, none while a race of relay hosts runs (`open` counts the races
in progress, and a race that starts drops a probe in flight), none with
`PODSSH_OFFLINE`, and none past the session's end, which aborts the task and
drops a probe in flight. Each probe is a session to `github.com:22` with
`?dial=lazy` and three WebSocket pings that sends no byte, so the relay
dials no target, and its time to open is this host's leg alone, the relay's
dial left out, where a rank of `relay rank` keeps the dial. The rank is kept
after each probe with the source `background`, and the default list takes
it as it takes one of `relay rank`; a session that ended first leaves it
partial, and the next session of the day goes on with the hosts that it
lacks, never one twice. A rank that holds, of either source, makes no new
one, nor a day after the last background probe of the egress: at most once a day for each egress. `podssh proxy`, `pipe`, `cp` and
the other commands make none, nor a list that the user named.
`podssh status` gives `relay_rank_auto` (`asked`, `by`, `last_ms`,
`last_age_s`, `partial`) and the rank's `source`; `podssh doctor`'s line
`rank` names the setting and when the last background rank was made. It is
an exception of rule 2 of `AGENTS.md`, bounded as Q89 rules.

A token is cached for its relay deployment, with the host that minted it.
The hosts of the default deployment share one token: a pool host accepts the
token of the default host (measured 2026-10-08). Any other host has its own
token, under its name and its port when that is not 443, a host of another
deployment of a signed list too (T-346). So podssh never
sends a cached token to a deployment that did not mint it (T-057). A cache
entry that does not name the host that minted it (written before
2026-10-08) is not used.

The cache is the first directory that takes a file (T-243): the one of
`PODSSH_CACHE_DIR`, the user's cache directory, the user's runtime
directory, the temporary directory (`TMPDIR`, `TMP` or `TEMP`; on Unix the
fixed `/tmp` and `/dev/shm` only when none is set), then `.podssh` in the
working directory. Each place comes from the environment, and a directory
that refuses a write is skipped. A named directory that is skipped, or a
relative `PODSSH_CACHE_DIR`, is said once on stderr, with the reason.
`PODSSH_CACHE_DIR=none` keeps no file: a token is minted on each run, and
`podssh doctor` says so. `podssh status` shows the directories in order.

On Unix the user's cache and runtime directories count only in the user's
own tree (T-593, GitHub #118): each of their directories that exists, up to
`HOME` (else up to `/`), belongs to the effective uid or to root, as
OpenSSH's StrictModes walks a key's path. One in another user's tree, as
when root runs with the `HOME` of another account, is passed over:
`XDG_CACHE_HOME`, then `HOME/.cache`, then the `.cache` of the home of the
uid's entry in `/etc/passwd` (read as a file, as T-500 reads the login
name; on macOS `getpwuid_r` first). podssh makes no directory in another
user's tree but the cache's own, so a missing `.cache` there stays its
owner's to make. A key, the pins, a pair or a token that an earlier run kept
in a place passed over is still read there, after the user's own places, so
a node keeps its identity; a run says once where its key is and where to
move it, and podssh moves nothing. A new pin of pins found there goes into a
copy in the user's own cache. `podssh status` (`cache.passed`) and `podssh
doctor` name each place passed over, with why. On Windows,
`LOCALAPPDATA` is used as it is.

## A signed list of deployments (T-346)

A host of `/relays.json` outside the default's parent domain
(`ssh.relay.ajam.dev`) is dropped from the pool, as a token of the default
deployment would go to it. A host of another deployment comes from a signed
list alone, which `/relays.json` may carry beside the pool, as its field
`signed` (the code: `crates/podssh-relay/src/pool/signed.rs` and
`crates/podssh-relay/src/pool/kept.rs`):

```json
"signed": {"doc": "{\"deployments\":[{\"hosts\":[\"relay.example.org\"],\"name\":\"backup\"}],\"issued\":1793577600,\"not_after\":1801353600,\"podssh-relays\":1,\"serial\":1793577600}",
           "key": "64 hex digits of an Ed25519 key",
           "sig": "base64 of 64 bytes"}
```

- **The form.** `doc` is the document's exact text, so that no canonical
  form of JSON is needed: `podssh-relays` (the form, 1; another is
  refused), `serial` (it only grows for its key), `issued` and `not_after`
  (seconds since 1970), and `deployments`, 1 to 16, each a `name` (letters,
  digits, `-` and `_`) and 1 to 8 `hosts` as `--relay-host` takes them;
  8 KiB at most. `sig` is the key's Ed25519 signature of `podssh-relays/1`,
  a zero byte, and the text, so that a signature of the key serves no other
  use of it. OpenSSL's `pkeyutl -sign -rawin` makes one that podssh takes.
- **The keys that a binary trusts.** Those compiled in
  (`podssh_relay::pool::signed::BUILT_IN`, the keys of the default
  deployment's operator; none on 2026-11-04, [relay-operator.md](relay-operator.md),
  item 14), those of `PODSSH_RELAY_KEYS` and of the settings file's
  `RelayKeys` (each `SHA256:...`, as `ssh-keygen -l` shows an Ed25519 key,
  or its 64 hex digits), and the key of each member of the net that this
  host holds with the role `relay`, while the document holds.
  `PODSSH_RELAY_KEYS=none` trusts no key, those compiled in too.
- **The check.** A trusted key, its signature of the exact text, the form,
  a `not_after` still ahead, a life of 400 days at most from `issued`, and
  a serial not below the list kept of its key. A list that fails any of
  them is not used, and the pool keeps the default's domain alone, as
  before.
- **The cache.** A list that holds is kept as `relay-deployments.json`, the
  newest of each key (4 keys at most), with its signature, and checked again
  at each read: a key no longer trusted, a list past its end, or a cache
  file that changed stops counting at once. A list is learned from the
  `/relays.json` that the pool's refresh reads after a mint, with no request
  more, and from `podssh relay info`, which keeps the first host's list
  when it holds; and from the host of a relay member of the net (below).
- **The list of deployments.** With no list named, the default host and
  three hosts of its pool come first, then at most four hosts of the other
  deployments, the first host of each deployment first. Each such host
  mints a token of its own, which goes to no other host, and its TLS is
  checked by its own name. A list that the user named takes none; nor does
  a run with `PODSSH_RELAY_TOKEN`, as that token is the default
  deployment's. Once the default's hosts fail, the record of failures
  (T-059) tries them last, so in an outage of the default's domain the
  other deployments go first.
- **What the binary says.** `podssh relay info` names the first host's
  list: none, the key, why it is trusted, the serial, the end and each
  deployment, or why it is not used; `--json` adds `signed_list`. `podssh
  relay status`, `podssh status` (`deployments`) and `podssh doctor` (a
  line `deployments`) name each deployment of the list, and whether its
  list was signed.
- **podssh's relay role signs its own.** `podssh relay serve --deployment
  NAME=HOST[:PORT][,HOST[:PORT]...]`, repeatable, puts a list of those
  deployments in each `/relays.json`, signed by the key of `--list-key
  FILE` (`relay-list.key` in the cache, made when it is missing), for 90
  days and again each day with a higher serial; its first line names the
  key's fingerprint, which each client trusts by `PODSSH_RELAY_KEYS`,
  `RelayKeys` or the net. Nothing of a request goes into what it signs. A
  member of a net with the role `relay` that signs with the key that the
  net names for it is trusted by each member that holds the net.
- **The net's relay members (T-617).** A member of the net with the role
  `relay` and a host in the net's document (`podssh net add NAME KEY
  --roles relay --relay-host HOST[:PORT]`, the member's field `relay`) is
  asked for its list: a run that opens a session on the default list, and
  `podssh relay status`, ask that host's `/relays.json` first, at most once
  a day for each member whatever it answered (5 s each, 8 s in all), with
  no token, through the proxy of the environment, and take the list there
  only when the member's key signed it, by the check above; its
  deployments then follow the default list in that run. The host joins no
  list by it, as the role's own list names where sessions go. No run asks
  with `PODSSH_RELAY_TOKEN`, with a list that the user named, or with no
  cache; the asks are kept as `relay-members.json`
  (`crates/podssh-relay/src/pool/members.rs`).

## The forward path: what `podssh proxy` and `podssh ssh` use

```
wss://tcp.ssh.relay.ajam.dev/connect/<host>/<port>
X-Relay-Token: <forward token>
```

- After `101 Switching Protocols`, **binary frames carry the raw TCP
  stream** in both directions. There is no session-id prefix, no control
  message and no subprotocol. Frame boundaries mean nothing; the receiver
  joins the bytes into a stream.
- The relay connects to the target **before** the upgrade (time-out 30 s; 10 s
  before its version 2027-01-02).
  Thus a target that cannot be reached gives a plain HTTP `502`, not a
  WebSocket close.
- The relay sends a **zero-length binary frame every 25 s** as a keepalive.
  A client must ignore an empty frame; it is not the end of the stream.
- A WebSocket Close stops the delivery from the client to the target. There
  is no TCP half-close. But the target's bytes still come after the client's
  Close, until the target closes, or until it is idle for 24 h (15 s before
  its version 2027-01-02-r2); then the
  relay's Close is `1000 client half-closed, target idle for 24h`. A client
  that is gone, or that closed before its first byte, is kept for 15 s of the
  target's silence: `1000 client gone, target idle for 15s`. Measured
  2026-10-09 (`python scripts/capture-close.py --client-close`): GitHub's
  answer, 800 bytes, came 0.4 s after the Close.
  podssh's relay role does the same (T-671): the client's
  Close shuts the target's writing side, so a target that reads to the end
  of its input still answers; its bytes go to the client, and the role's
  Close, the answer to the client's, is `1000 target closed` when the
  target closes, or a line above after its silence, which is counted from
  its last byte and is `--idle` where the client waits. A link of the role's resumable layer (`/v1/layer/`) ends
  at its client's Close, as the layer's `END` is its half-close (T-632).
- The maximum frame is 262144 bytes (`/relays.json`,
  `limits.max_frame_bytes`). podssh takes in frames up to that cap, or up to
  a larger `max_frame_bytes` that its cached `/relays.json` gives, never over
  16 MiB; its byte and time budgets go under a smaller `max_session_bytes` or
  `max_session_ms` (T-342). `scripts/check-relay-limits.py` compares the live
  limits with `crates/podssh-probe/facts/relay-limits.toml` on each push and
  each day. podssh sends at most 32 KiB in a frame
  (`FORWARD_SEND_PAYLOAD`, T-323): workerd issue 7074 reports that one write
  of more than 65,536 bytes to a socket of a Worker's `connect()` resolves,
  and that the socket then fails. A question for the relay's operator:
  whether the relay writes each frame in one `write()`, and whether its
  runtime has that limit.
- The relay answers WebSocket pings with pongs (measured 2026-10-08).
  podssh pings every 10 s and declares the link dead after three checks with
  no frame at all.

### IPv6 targets

podssh writes an IPv6 address bare in the path: `/connect/2001:db8::1/22`.
RFC 3986 allows `:` in a path segment, and does not allow a raw `[` or `]`
there.

Measured 2026-10-08 (T-007), with a TLS handshake through each session:

- The relay takes the bare address, and also `%5B` and `%5D`, raw brackets,
  and `%3A` for each colon. `/trace` reports `dialed_literal: true` and
  `address_family: 6` for such a target.
- But no byte reached an IPv6 host. On the VPC road, the upgrade succeeds,
  and the session closes at once with `1011 target closed before sending
  anything`. On the direct road (`?path=direct`), the upgrade fails with
  `502`. `?family=6` with a host name gives the same results. IPv4 to the
  same hosts worked.

Measured again 2026-11-03 (T-253, `cargo test -p podssh-relay --test live
-- --ignored ipv6 --nocapture`): the relay host took the literal, and the
session closed with the same `1011` when the first bytes went.

What podssh does about it (T-253):

- `podssh ssh` reads that `1011`, for an IPv6 target (an address, or `-6`)
  and before any byte of the target, as a relay that reached no IPv6 host:
  where the user named no relay, it tries the direct road at once, with its
  line, of IPv6 alone under `-6` (step 7 above), in place of the try of the
  relay once more. Else, and when the direct road fails too, a note names
  the roads that carry IPv6: a relay of the user's on a host with IPv6, a
  node with IPv6 egress (`-J node://NAME`), or `warp://[ADDR]`. `podssh
  proxy`, which has no direct road, gives the note.
- podssh's own relay role (`podssh relay serve`, below) dials an IPv6
  target where its host routes IPv6 out, and refuses one that its host
  cannot route before the upgrade, also with `?dial=lazy`: `502 relay:
  cannot reach [ADDR]:PORT: this relay's host has no IPv6 route out`. A
  name of both families keeps its IPv4 addresses. The client tries the next
  relay host at once on that `502`, as on each `502` that names no fault of
  the target's name. The role knows its host's routes from the table that
  Linux gives as a file (`/proc/net/ipv6_route`, read again each 30 s),
  which opens no socket; where there is none, from its own dials: one that
  met no route (`ENETUNREACH`, no address of the family) for a minute, and
  one that connected. The loopback is its own. Through the host's proxy
  (T-457) the proxy's way out decides, and the role refuses nothing for it.
  `/relays.json` says what the role knows: `"egress": {"ipv6": true, false
  or null, "known_by": WORDS}`.
- What `tcp.ssh.relay.ajam.dev` lacks here (an IPv6 route, or a `502`
  before the upgrade) is a note of [relay-operator.md](relay-operator.md),
  item 3.
- `podssh doctor`'s line `ipv6`, in its section `relay`, gives what the
  first relay host that answered says in `egress` of its `/relays.json`,
  or for the default relay, which says nothing of it, its egress when last
  measured; beside it the direct road's, by this host's own probes: the
  proxy's way out where a proxy takes the address, else an IPv6 socket and
  the same table of routes ([cli.md](cli.md), "`podssh doctor`").

### Tokens

- A token is minted with no account: `POST https://tcp.ssh.relay.ajam.dev/v1/mint`
  with the body `{}` gives `{token, expires, scope}`. `expires` is in
  milliseconds since the epoch.
- The form is `ephm1.<expiry-ms>.forward.<mac>`. A token is valid for 72 h or
  less. The relay checks it once for each WebSocket upgrade. The MAC is the
  hexadecimal HMAC-SHA256, keyed by the deployment's secret, of
  `ephm-token-v1`, the expiry and the scope, one a line; podssh's relay role
  makes it the same way (T-1133, "The relay role as a deployment's
  middleware", below). podssh's relay
  role also mints a token of one session for `POST /v1/mint?once=1`, which
  one upgrade spends: the token of the cleartext road ("The cleartext road",
  below; T-326).
- podssh sends the token in the `X-Relay-Token` header. The `?token=` and
  `/t/<token>/...` forms are for clients that cannot set headers. podssh
  does not use them, because URLs go into logs. podssh's relay role takes
  `?token=` on each road of a token (the header wins where both come), as
  a browser's and Node's `WebSocket` set no header and the default relay
  takes it; it writes no request's query to a line (T-1136). It takes no
  `/t/<token>/...` form.
- A lease replaces a token for one upgrade (T-722, T-1202). `podssh ssh
  --lease-file FILE`, or `PODSSH_LEASE_FILE` (the flag wins), names a private
  file that holds one lease (`pod-lease/1`, then its base64url text), which an
  issuer's key signed for one relay host, one path and one window. podssh reads
  the file as it reads each secret file (`crate::secret_file`, T-1081), checks
  that it has the form of a lease, and gives its text to the relay client,
  which sends it in `X-Relay-Lease` in the place of `X-Relay-Token`, to the
  lease's own relay host alone: a lease for another host is not sent there, and
  the line says so. With a lease, no pool is asked for more hosts, as with
  `PODSSH_RELAY_TOKEN`. A file that cannot be used is exit 78 and its line
  names the flag or the variable and the file, never a byte of the lease.
  The relay takes each lease once, so a second session needs a second lease;
  `doctor` and `podssh ping` name the token's origin a lease, and `podssh
  status` names its source `lease`; none shows any of it. This is the client's half: the relay role checks a lease at its
  upgrade where T-1080 gives it.
- `403 missing or wrong token`: mint a new token. A `403` that names the
  target (`not in the ALLOW list`) is a policy refusal; a new token does not
  help. `429`: wait (`Retry-After`). `503`: the relay does not issue tokens
  or check them; do not retry.

### Limits that users see

| Limit | Value |
| --- | --- |
| Idle cut | 24 h with no **payload** since its version 2027-01-02; 180 s before it. The relay's keepalives do not reset it |
| Session length | 7 days since its version 2027-01-02; 12 h before it, and for the split HTTP road, which also ends after 10 min with no request |
| Session volume | None by default since its version 2026-12-25 (`max_session_bytes` of `/relays.json` is 9007199254740991); 64 MiB, both directions together, before it and where a relay publishes nothing. podssh's own role has none since `v1.1.0-beta.7`, but with `--quota`: there 64 MiB bound by how much a key's open sessions can pass its budget |
| Attempts with no token | 120 per minute per address (mint, pair, upgrades with no token) |
| Targets | Public TCP only. The relay refuses RFC 1918, CGNAT, link-local, unique-local, multicast and documentation ranges, internal suffixes, and names that resolve to private addresses. podssh's relay role refuses the clouds' metadata addresses too (Azure's `168.63.129.16` beside the link-local `169.254.169.254`, T-721), and a node's exit applies the same check. It refuses Cloudflare ranges on the direct road, and port 25 (the contract says "on the direct road"; `/relays.json` says "on every road", 2026-10-08). podssh's relay role dials the private ranges of its `--routes` too, or each address with `--allow-private` (T-635). |

podssh's own role (`podssh relay serve`) moves each of these with `--idle`,
`--session-hours`, `--max-session-mib` and `--connect` (T-704) and publishes
the values in force in `/relays.json`. A value above the default moves the
server's cut: a client keeps its own lower budgets and its own warning, as
it only lowers them to a published value, except the bytes of a session. A
client that names the role (`--relay-host`, `PODSSH_RELAY`), on a host that
is not of the default relay, takes a `max_session_bytes` above 64 MiB from the
role's `/relays.json`, as it keeps it with the offer of the resumable layer
(read once a day, before a session): its budget is that cap less 4 MiB, so
`podssh cp` opens a new session less often, and `-v` says it. `--max-session-mib unlimited` publishes the
largest whole number, 18446744073709551615, and the client then opens no new
session for the bytes. At the default relay's hosts the client takes the
published cap too, and keeps 64 MiB where it has read none (T-1084).

The role also bounds the connections that its listener holds open (T-748):
`--max-connections-per-address N` (an IPv4 address, or the /64 of an IPv6
one; default 256) and `--max-connections N` (in all; default none), each 0
for no cap, published as `max_connections_per_address` and
`max_connections`. A connection over a cap is closed at once, before TLS,
and said once a minute for its address; a peer on the loopback, a proxy in
front of the role, counts in all alone. After a failed `accept` (most often
the descriptors spent) the listener pauses 100 ms, where it once retried at
once and took a whole core.

Because of the idle cut of an older relay, and of each
proxy on the way, an idle SSH session sends traffic at least every 180 s: `ServerAliveInterval=60` with `podssh proxy`, and the client's
keepalives (on by default) with `podssh ssh`. To a node, the resumable
layer sends a record each way when a side sent nothing for 10 s, which is
payload to the relay, and a link that carries nothing for 30 s is replaced
(T-154); `podssh ssh node://` then sends no SSH keepalive unless
`ServerAliveInterval` is set. The cost is about 34 bytes each way each
10 s, under 0.2 MiB of the session's 64 MiB in 12 h.

Because of the session length and volume, `podssh cp` and `podssh mv` count
the payload bytes of each relay session both ways, and its age. Before 60
MiB or 11 h 30 min they open a new session and go on at the offset of the
copy (T-137; the constants are in `crates/podssh-relay/src/relay.rs`). The
4 MiB under the cap leave room for what the relay holds queued (up to 2 MiB)
and the framing of SSH. `PODSSH_SESSION_BUDGET` lowers the byte budget for a
relay with smaller caps; it never raises it. The relay client takes the same
variable as its own setting (`Settings::session_budget` of `pod-relay`,
T-1202), so that each session that it opens is bounded by it; a size under
1 MiB or text that is no size is ignored, and the relay's budget stays. podssh
adds no flag and no settings key for it: the variable is the one spelling.

To a node, the resumable layer moves the session before these limits
(T-155): at 48 MiB of a link, both ways, or at 11 h, the client opens a new
link through the usual roads and relay hosts, and the node greets on it
while the old link carries the session. Then the old link stops at a record
boundary and says `RETIRE`, and the new one resumes from the offsets of its
own handshake. A move that fails is no fault: at the cap the relay closes
the link with `1009`, and the layer resumes the session. `-v` prints one
line for each move. A pair lives 72 h at most from its start or its
last renewal. The default relay renews a pair by its stop token, with its
tokens (measured 2026-12-29), as podssh's own relay role does (T-592, "The
relay role's reverse road", below): `podssh relay pair --renew NAME` by hand,
a node by itself in the last 24 h, and the next pair that it goes on with too
(T-620). A pair that is not renewed ends: `podssh ssh node://` and `podssh
operator` warn an hour before, and at the expiry the relay ends each session
of the pair (`1001 pair expired`), which the layer does not resume. Where a
relay renews none, the node says the expiry 24 h, 6 h and 1 h before it, with
the command that makes the next pair; `podssh relay pair NAME` makes it in the
last 24 h of the old one, and the node takes it at the expiry with no new
start (T-395).

### Connect options (query string)

`?family=4|6`, `?path=vpc|direct`, `?dial=lazy` (connect on the first byte
of the client), `?precheck=<ms>` (wait for the first bytes of the target
before the upgrade; `0` skips the wait, for protocols where the client
speaks first).

Measured 2026-10-01: the relay limits `?precheck` to about 400 ms (the wait
was the same for each value from 400 ms to one hour, on each target). The
wait ends early when the target speaks first. The relay reads a value that
is not a number as `0`, with no message.

### Errors and close codes

- An error body is plain text that starts with the path. A valid token on a
  WebSocket endpoint with no upgrade gets `426`. Each failed reverse
  authentication gets `403 reverse: forbidden` (measured 2026-10-01).
- `/trace` alone is public. `/trace?target=...&banner=1` and `?egress=1`
  need a forward token (`403 trace: missing or wrong token` without one).
- **The contract does not give the close codes of the forward path.** Its
  published table is for the reverse path only. These are the codes that the
  relay sends in its Close frames (version 2026-10-03-r2, read from its
  source):

  | Code | Reasons |
  | --- | --- |
  | `1000` | `target closed`; `client half-closed, target idle for 24h`; `client gone, target idle for 15s`; `client closed before the target was dialed` |
  | `1001` | `idle timeout` (180 s with no payload; 24 h since 2027-01-02); `session time cap` (12 h; 7 days since 2027-01-02) |
  | `1009` | `session byte cap` (`max_session_bytes`, **both directions together**); `frame larger than 262144 bytes` |
  | `1011` | `connect failed: ...`; `target closed before sending anything`; `wrong target banner ...`; `client send failed: ...`; `write failed: ...`; `client error` |
  | `1013` | `client receive backlog`; `target write backlog` (2 MiB queued) |

  Only `1000` is a normal end. For each other code, `podssh ssh` and
  `podssh proxy` name the part that broke (the relay's link to the target,
  the link between podssh and the relay, or a limit of the relay), keep the
  code and the reason as the relay wrote them, and say what may help in a
  second line (T-024): `podssh: 127.0.0.1:2201: the relay lost its
  connection to 127.0.0.1:2201 (relay close 1011: write failed: ...)`. A
  connection that ends with no Close is the link between podssh and the
  relay. podssh reports a code that is not in this table as it is, with
  control characters removed from the reason.
- By the relay's source, backpressure closes the session (`1013`, at 2 MiB
  queued), and the relay drops no frame; the check reads `bufferedAmount`,
  which Workers may not supply. Measured on 2026-10-31 (T-062), the check
  does not operate: through the relay's own loop, a client that read
  16 KiB/s for 90 s got no Close, from a cloud container and from GitHub's
  network, while 47 MiB more than it read had left the far end; the relay or
  its edge held them (`PodUtils/podcrates:crates/pod-relay/tests/live_backpressure.rs`,
  a live test of `pod-relay` since T-684). podssh's SSH window of a channel on
  this road is 1.5 MiB at most (T-662), shared by the channels that carry
  bulk, each 512 KiB at least, so a server cannot have more than that in
  flight to a slow podssh, and the relay holds no more for an SSH session's
  channel; a raw stream
  (`podssh proxy`, `-W`) has no bound short of the session byte cap. When a
  `1013` comes, podssh names it, says what makes it, and does not try again
  (the stand-in relay's mode `backlog`, `crates/podssh-cli/tests/faults.rs`).
  Measured again on 2026-11-03 from a cloud container: no Close in 90 s,
  and 48878136 bytes past the far end. podssh's own role holds no such
  queue ("podssh's own relay", above).
- The upgrade is HTTP/1.1 only. podssh never offers h2 through ALPN.

### Relay facts for a client that selects a relay

Measured 2026-10-01:

- `/relays.json` ranks relays by the Cloudflare edge that answered, which
  changes between identical calls. Its `score_ms` is a fixed estimate, and
  it did not agree with the measured latency.
- An unknown `?relay=` gets a `200` and is ignored, so the client must
  validate a relay name.
- `/connect/` ignores ranking parameters: the host name dialled decides. The
  `X-Relay-Name` header of the `101` names the relay that served the
  session.

Measured again on 2026-11-03 by a tester (GitHub #125, which GitHub no
longer has), through one proxy: three calls, answered by the edges NRT, SIN
and ARN, and each of the 37 hosts of the pool had another rank and another
score in the first call and the third. The document's `policy.note`, as #125
quotes it, calls `score_ms` a static estimate of the round trip from the
client through the relay to the target. Whether `?prefer=`, `?region=` or
`?spread=` pins the rank to one vantage: the live document (read once on
2026-11-04, version `2026-10-03-r2`, T-619) says nothing of it. Its `policy`
echoes `prefer` (`auto`), `region_pin`, `relay_pin` and `spread`, null where
the call gave none, its note is the one that #125 quotes, and no field names
the vantage of `score_ms`. A run of podssh takes this rank only where it measured
none for its egress (T-606, T-607, above), and `podssh relay info` says
whose rank it shows (T-610, T-618). A rank that two calls can compare is
item 20 of [relay-operator.md](relay-operator.md), the note to the relay's
operator.

### Open questions

- Why does the relay's side drop a socket of the reverse road with no
  WebSocket Close? Measured on 2026-10-09 (T-061, T-255): from this machine
  and from a GitHub Actions runner, in bursts (about 9 an hour of a session
  from 00:27 to 01:28 UTC, then one in 4.6 hours of sessions until 02:05);
  one socket at a time while the relay lives on (it tells the other end),
  or both sockets of one pair at once. Forward sessions had none in 1.2
  hours. The relay's logs can tell why ([relay-operator.md](relay-operator.md),
  item 2). podssh's own relay role sends `1012` before each stop that it
  plans, so a drop with no Close through it is the path's; T-255 measures
  the default deployment again beside the role (`reverse_drops_live.rs`,
  `reverse-drops.yml` with `relay: role`), and what each drop costs
  podssh's node and a session of its layer.
- The short index `/llms.txt` (r2) has facts that the full document does
  not: `/v1/pair` can return `409` (retry with a new pair), and a change of
  the mint secret makes each token invalid at once.

## The reverse path: a host whose only egress is the relay

podssh implements this path in `podssh-relay`, behind the feature `pair`:
the pairs (T-078), the node (T-079) and the operator (T-080); the commands
are `podssh relay`, `podssh node`, `podssh operator` and
`podssh ssh node://NAME` (T-083, T-084). The rules are in
[reverse.md](reverse.md).

- `POST /v1/pair` (body `{}`) gives `{name, node_token, connect_token,
  stop_token, expires}` (72 h or less). Measured 2026-10-09: each token is
  64 characters of `[0-9a-z]`, the name 34 characters of `[-0-9a-z]`, and
  `expires` is in milliseconds, 72 h ahead.
- `GET /v1/status/<name>` accepts `connect_token` only, and answers
  `{"online": false, "sessions": 0}`; `node_token`, `stop_token` and no
  token get `403 reverse: forbidden` (measured 2026-10-09).
- The **node** keeps a WebSocket open to `/v1/node/<name>` with
  `node_token`. It receives JSON **text** frames `hello`, `open {id}` and
  `close {id}`, and answers `ready {id}` or `reject {id, reason}`, also in
  text frames. Measured 2026-10-09 (`python scripts/capture-reverse.py`):
  `hello` comes first, with `maxSessions` 64 and `maxFrameBytes` 65536; the
  operator's `ready` carries the session's id; the relay answers a Ping on
  the node's socket and on the operator's. Each **binary** frame of the node
  is the 32 lowercase hex characters of the session id, then up to 64 KiB of
  payload (65568 bytes on the wire at most). Control frames are limited to
  4 KiB.
- The **operator** connects to `/v1/connect/<name>` with `connect_token`,
  waits for the `ready` text frame, then sends and receives raw binary frames
  with **no framing**. A text frame from the operator closes the socket with
  `1003`. The relay rewrites an id that an operator sends; it never uses it.
  Only the control host serves the reverse road: measured 2026-10-09, an
  operator's `/v1/connect/<name>` on two pool hosts
  (`tcp-eu-central-1` and `tcp-ap-south-1`) got `HTTP 503: reverse:
  unavailable`, while the control host carried the session. So a resumed
  session (T-153) comes back through the control host, by each of its
  addresses (pins, the resolver, DNS over HTTPS), never through the pool.
  podssh does not ask `/health` before it asks for a pair (one connection,
  rule 2 of `AGENTS.md`): the relay's `503 reverse: unavailable` is the
  answer, and `relay pair`, `node` and `serve` turn it into one line, exit 69
  (T-1160). The hosts by road:

  | Host | Forward road | Reverse road (pairs, nodes) | How to know |
  | --- | --- | --- | --- |
  | The default host, `tcp.ssh.relay.ajam.dev` | yes | yes | its `/health` has `reverse.enabled: true` |
  | A host of the pool | yes | no, on the hosts measured 2026-12-07 | `503 reverse: unavailable`; `podssh relay status` says `pairs: no` |
  | A relay role of podssh | yes | yes | its `/health` has `reverse.enabled: true` |
- One node socket for each name; a second one gets `409`.
  `POST /v1/stop/<name>` stops the node and its sessions. It was seen to
  answer `{"stopped": false}` and still destroy the credentials, so treat
  local copies as revoked, whatever the answer. Measured again 2026-10-09:
  `{"stopped": false, "sessions": 0}` with no node online, then `403` for
  each token and for a second stop.
- The full table of reverse close codes (1000 to 1013, with reasons and
  actions) is in the contract, "Reverse close codes".
- No idle cut (T-061, measured 2026-10-09): a session with no payload after
  its first byte kept both sockets open for 240 s and then carried a byte
  each way, with no frame at all, with a Ping from one end every 20 s, and
  with a Ping from each end every 10 s. The relay sent no keepalive, and
  answered each Ping. But in 6 of the 12 runs, the relay's side ended a
  socket's connection with no WebSocket Close, at 24 s to 212 s, also under
  payload. The relay saw it: it sent the operator `1011 node disconnected`,
  or the node a `close` of the session (T-255).

## Diagnostics

- `/health`: the version, the edge colo, egress counters.
- `/relays.json?host=<h>&port=<p>`: the ranked pool and the limits.
- `/trace?target=<host>:<port>&banner=1`: the relay connects to the target
  and gives the first banner line. Use it to tell a relay problem from a
  target problem. `podssh relay status`, `podssh relay info [HOST PORT]` and
  `podssh relay trace HOST PORT` ask these three (T-058); `podssh relay rank`
  times a session through each host from this host (T-606); `podssh relay
  conform --relay-host HOST` checks, by using it, whether one host keeps
  this contract, each check named by the section that it holds to (T-713). Measured
  2026-10-11: a target trace answers `target` with `ok`, `road`, `dialed`,
  `address_family`, `connect_ms`, `first_byte_ms`, `bytes_seen`, `verdict`
  and `banner`, or with `error` alone for a target that the relay will not
  dial; on the VPC road, a closed port gives `ok: true` and the verdict
  `silent-or-unreachable`.

## The relay role's reverse road (T-427)

`podssh relay serve` serves the reverse path of the contract too, so that
`podssh relay pair --relay-host`, `podssh node`, `podssh operator` and
`podssh ssh node://` work through it with no other relay, as they work
through the default one. Each member that the role adds to an answer is a
hint, an offer or a guarantee, read as `docs/reverse.md` says ("A member
that an answer leaves out", T-633), so that a client of the contract that
does not know it reads the answer as before:

- `POST /v1/pair` makes a pair for whom the role mints tokens (`--mint`):
  a name of 34 characters of `[-0-9a-z]`, three tokens of 64 characters of
  `[0-9a-z]`, 72 h of life, as the default relay's (measured 2026-10-09).
  A name in use gets `409`; past 4096 pairs, `429`; a body that is not `{}`
  or nothing, `400`. A role that mints for keys keeps a share of the 4096
  for each key (T-630, "A key's share of the pairs" below). `--pairs FILE`
  keeps the pairs in FILE, of mode 0600, so that they outlive a restart; it
  holds the SHA-256 of each token, never a token, and the role compares a
  token by its digest.
- `/v1/node/<name>`, `/v1/connect/<name>`, `GET /v1/status/<name>` and
  `POST /v1/stop/<name>`, each with its own token, from `X-Relay-Token` or
  `?token=`; a wrong one gets `403 reverse: forbidden`, a second node `409`
  before the upgrade, and a socket's path with no upgrade `426`.
- Beside the contract, the dialect of the road (T-643, GitHub #141;
  [reverse.md](reverse.md), "The dialect of the road"): an upgrade of
  `/v1/node/<name>` or `/v1/connect/<name>` may state its dialect in
  `X-Podssh-Proto`, as podssh's node and operator state theirs, 1; none is
  1, the dialect of the contract. Once the pair's token passed, and before
  the name's `409`, a halt and a token of `once` or of one leg are spent, a
  dialect that the role does not read gets `426` with one sentence that
  names both and the side to update, as `reverse: the node speaks the
  reverse road's dialect 2, and the relay reads dialect 1 alone: update the
  relay`, and the role's own in `X-Podssh-Proto`; a wrong token gets the
  `403` of each failed authentication, which says nothing of a dialect.
  The role reads 1 alone.
- The node gets `hello` (`version` 1, the role's dialect, `maxSessions` 64,
  `maxFrameBytes` 65536), `open {id}` and `close {id}`; the operator gets
  `ready` before the session's first byte, and a `reject` with its whole
  reason before a Close whose reason is cut to 123 bytes. Each fault of a node's bytes closes its socket
  with its row of the close table, and each of its operators hears that
  cause; else a node that leaves gives them `1011 node disconnected`.
- What the default deployment does not do. At most 1 MiB waits for a slow
  operator: past it, the frame is dropped, the session ends with `1011
  relay backpressure`, and the node's other sessions go on (T-336). The
  role reads an operator only while the node's queue has room, so a slow
  node slows its operators and loses nothing. The frames to a node wait in
  a line for each session, a turn each (T-648): one session may hold the
  1 MiB, another's empty line still takes a frame, and so an operator's
  keystroke waits for one frame of each other session, not for an upload's
  backlog; the text frames (`open`, `spent`) go before the sessions' bytes,
  and a session's `close` after its own. A frame of the node for a
  session that ended in the last 2 s was on its way, and is dropped; one for
  an id never given, or closed long before, closes the node's socket with
  `1003 unknown session id` (T-421). A planned stop (Ctrl-C, SIGTERM)
  closes each reverse socket with `1012 relay restarting` first, which a
  client tells apart from a lost link (T-255): after the frames that wait
  for it, the sessions' last bytes, for 1 s at most, then before them; the
  role then waits for each peer's answer to its Close, 3 s at most in all,
  so that its end is no reset that can lose the Close on the peer's side.
  A node or an operator that comes during the stop gets `503 reverse:
  relay restarting` with `Retry-After: 1`. podssh's node says that the
  relay is restarting and connects again at once, and each session of the
  layer resumes once the role is back with the pairs of `--pairs FILE`.
- The role drops a node's socket at once when it resets or a write fails,
  or when it is silent for 30 s after a ping (an operator's, 60 s; T-801).
- Beside the contract, a renewal (T-592): `POST /v1/renew/<name>` with the
  pair's stop token, which its owner alone holds, answers `{"expires": MS}`,
  72 h from then and never earlier than the pair's end, and the pair keeps
  its three tokens, so that each operator's file keeps working; the file of
  `--pairs` keeps the new end, and the timers of the node's socket and of
  each operator's leg wait for it. Another token, and a pair that does not
  exist or ended, get the `403 reverse: forbidden` of each failed
  authentication; a method other than POST, `405`. `GET /v1/status/<name>`
  names `expires` beside `online` and `sessions`. A relay of the contract
  has no such path (the stand-in answers `404`), which a client reads as
  no renewal. There is no cap on renewals: the owner ends the pair with its
  stop token at any time.
- Beside the contract, a pair whose connect token takes one upgrade alone
  (T-226): `POST /v1/pair?once=1` (`podssh relay pair NAME --once`) answers
  the contract's fields and `"once": true`. The first operator's upgrade
  that the role takes spends the token: a second upgrade, and the status,
  get the `403 reverse: forbidden` of each failed authentication, also
  after a restart, as the file of `--pairs` keeps the use; so the pair
  carries one session, with no resume, and a token that leaks from a log
  after its use is worth nothing. The node's token and the stop token stay
  as they are. `/relays.json` offers it as `"reverse": {"pair_once": true}`.
  The query holds no credential, and the proof of a key (T-448) signs the
  path alone. A relay of the contract makes a pair of before, with no
  `once`, which `relay pair --once` stops and refuses (69). A grant used
  once (T-226, [reverse.md](reverse.md), "Grants used once") is checked at
  the node, on each road, and needs nothing of a relay.
- Beside the contract, tokens of one leg and a stop token that the node
  rotates (T-615, [reverse.md](reverse.md), "Tokens of one leg"). The
  node's `hello` adds `"legTokens": true` and `"stopRotation": true`, and
  `/relays.json` `"reverse": {"leg_tokens": true, "rotate": true}`; a
  carrier's role offers neither. The node's text frame
  `{"type":"token","digest":HEX,"expires":MS}` registers the SHA-256 of a
  token until MS, held to a day, or withdraws it with an end that passed;
  a frame that is not of this form closes the node's socket with `1003
  invalid token frame`. Such a token takes one upgrade of
  `/v1/connect/<name>`, never the status, while the node is joined with
  room for a session; with no node, `503 reverse: node unavailable` with
  `Retry-After: 1`, and nothing is taken. The node hears
  `{"type":"spent","digest":HEX}` before that session's `open`, and a
  spent token gets the `403` of each failed authentication after, also
  once the node registers it again. A pair keeps 256 live tokens and 256
  spent ones, those that end first making room, in memory alone: a node
  registers its own again at its next socket. `POST /v1/rotate/<name>` with
  the stop token and `{"digest": HEX}` answers `{"rotated": true}`: HEX is
  the SHA-256 of the next stop token, which the node drew, and the first
  request that the new token authenticates makes it the stop token and
  ends each one before it; the file of `--pairs` keeps both. Another
  token, and a pair that ended, get `403`; a body with no digest of 64 hex
  digits, `400`; a method other than POST, `405`. A relay of the contract
  answers the path as one it does not have, which the node reads as no
  rotation.
- Beside the contract, a halt by the pair's owner (T-647, GitHub #145):
  `POST /v1/halt/<name>` with the stop token and `{}` or `{"reason":
  TEXT}` (one line of 200 bytes at most, else `400`) answers `{"halted":
  true, "sessions": N, "since": MS}`. Each session of the pair ends once:
  its operator hears `1011 the pair's owner halted it` after what waits
  for it, and the node `close {id}` with those words, each id in flight
  for the frames that cross it. Then each operator's upgrade, by the
  connect token or a token of one leg, gets `503 reverse: the pair's owner
  halted it: TEXT` with no `Retry-After`, before a token of `once` or of
  one leg is spent; the node keeps its socket, so a second node still gets
  `409`, and hears `{"type":"halted","since":MS,"reason":TEXT}`, which a
  node of before skips as a type that it does not know; a node that joins
  a halted pair hears it after its `hello`, which offers `"halt": true`.
  A second halt changes nothing and says `"already": true`.
  `POST /v1/resume/<name>` answers `{"resumed": true}` (`false` for a pair
  that was not halted), the node hears `{"type":"resumed"}`, and the next
  operator joins on the same socket. `GET /v1/status/<name>` says
  `"halted"`, and while it holds `halted_since` and `halt_reason`;
  `/relays.json` offers it as `"reverse": {"halt": true}`. The halt lives
  in memory alone: a restart serves the pair again. Another token, and a
  pair that ended, get `403`; a method other than POST, `405`. A relay of
  the contract answers the paths as ones it does not have, which `podssh
  relay halt` and `resume` say (69).
- Beside the contract, sessions readied ahead for a node that asks (T-650,
  GitHub #148; [reverse.md](reverse.md), "Sessions readied ahead"). The
  node's `hello` adds `"spares": true`; the node's text frame
  `{"type":"spares","want":N}` asks for N, 16 at most, 0 for none, and one
  with no whole number closes its socket with `1003 invalid spares frame`.
  A node that says nothing gets none. The role sends
  `{"type":"open","id":ID,"spare":true}` for each, inside `maxSessions`
  with the operators' sessions counted, and never hands out one that the
  node has not readied. An operator's leg takes the youngest readied spare
  before it opens a session of its own: `ready` at once, then the node's
  bytes on it (64 KiB at most, past which it closes with `close`), and the
  leg's first byte goes to the node with no `open`; a token of one leg's
  `spent` goes before that byte. A leg that finds none goes as before and
  asks for one more, up to N; a minute with no take leaves one; a spare
  that waited 15 s closes and another is drawn; one that the node rejected
  stops them until the next minute; a leg that finds no room closes one; a
  halt closes them and a resume draws them again. Each `close` of a spare
  has its reason, and its id is in flight for 2 s, as a session's. The
  status counts no spare among `sessions`; a take is the line `reverse
  spare taken` in the place of `reverse open`, and an ask `reverse spares
  N`. A carrier's role offers none, and a relay of the contract none.

## Tokens for the keys of a list (T-448)

`podssh relay serve --mint keys:FILE` mints tokens, and makes pairs, for
the keys of FILE alone, a list in the format of `podssh node --allow`,
read again for each request (a list of a URL is fetched again at its TTL:
"A list of keys at a URL", below). The contract's request, `{}`, gets `401` with
a challenge of the role's (`c1.<end-ms>.<nonce>.<mac>`, a minute of life,
under the role's secret). podssh then sends the request once more, with
the key of this client (`client.key` in the cache, the key that a node's
allowlist lets in), the challenge, and the key's Ed25519 signature of
`podssh relay key, version 1`, the `Host` that the request sends, the path
and the challenge (`crates/podssh-relay/src/keyed.rs`). The role answers
`403` for a key that is not on the list, a signature that does not verify,
a challenge that is not its own, that ended or that was answered before,
and a request whose `Host` is not the name that its TLS asked for; the
`403` names the key's fingerprint, for the owner's list. A relay of the
contract never answers `401`, so a client asks nothing more of it.

## A list of keys at a URL (T-646)

`--mint keys:https://HOST[:PORT]/PATH` (and `net,keys:https://...`) takes
the list from a URL in place of a file, for a role run from an image with
no writable volume, whose owner changes whom it mints for with no rebuild
(GitHub #144). Each other rest of `keys:` is a file, as before; an
`http://` URL is refused (64), as its list would come in cleartext and a hop
could add a key.

- **Fetched, not read for each request.** The role fetches the list through
  the host's proxy, with the trust of `--ca-file`, 1 MiB at most, within
  20 s and through three redirects to `https://` alone, as a subscription
  of Shadowsocks is fetched: once after its listener is bound and its start
  gave up its privileges, before it takes a connection, and a fetch that
  fails stops the start (69); then again each `--list-ttl SECS` (300, from
  1 to 86400). A request reads the copy in memory, with no wait
  (`crates/podssh-relay/src/serve/keys/list.rs`), so a key taken off the
  list mints until the next fetch, where a file's mints until its next
  request.
- **A server that fails.** A fetch that fails leaves the copy to age, and
  is a line on stderr. A copy older than its TTL and `--list-stale SECS`
  (3600, from 0 to 604800) lets no key mint, `403 ... this relay cannot
  read its list of keys`, as a file that cannot be read does, until a fetch
  works. An answer `200` is the list, whatever it holds: a page that is no
  list lets no key mint, and the line says so.
- **Its trust is TLS alone.** Whoever controls the URL's server, or a CA
  that `--ca-file` (or the system's roots) trusts, decides whom the role
  mints for. `--mint net`, whose document its owner signs
  ("Tokens for the members of the net", below), is the stronger way.
- Each line names the URL by its host alone, `https://HOST/...`, as its
  path or query may hold a secret of its server. The first line says the
  keys of the first copy, and how it is fetched. `--list-ttl` and
  `--list-stale` with no list of a URL are usage errors (64); `--ca-file`
  beside `--cert` and `--key` is the list's trust, and beside `--acme` the
  trust of both. The host of the URL takes `--relay-addr` and
  `PODSSH_RELAY_ADDR`, as each host that podssh reaches. The relay behind a
  node's quick tunnel takes the same words, at 300 s and 3600 s.

## Tokens for the members of the net (T-455)

`podssh relay serve --mint net` mints, and makes pairs, for the members of
the net that the host holds ([mesh.md](mesh.md), section 3), each by the
same signature of the role's challenge with the key that the net names for
it; `--mint net,keys:FILE` for those and the keys of FILE. The role reads
the document, and checks its owner's signature, for each request
(`crates/podssh-cli/src/net/mint.rs`), so that a member that a newer
document removed is refused from that serial on. A token that it minted
before lives until its end or the role's stop, as a token of a list's key
does: the contract's token names no key.

- With no policy in the document, each member mints, as each member
  reaches each. With a policy, a member mints where a rule lets it reach
  `relay:*`; behind a node's quick tunnel (`podssh node NAME --quick-tunnel
  --relay --mint net`), `relay:NAME` reaches it too, NAME the node's name
  in the net, as `exit:NAME` names a node's egress. `podssh relay serve`
  has no key of its own, so only `relay:*` and `*` name it.
- The signature is checked before whom the key is, so a refusal by the net
  goes only to the key's holder. A key that is no member gets `403` that
  names the key and the document's serial, never the net or its members; a
  member that the policy refuses gets the policy's words.
- A host with no net, with one that fails its check or that ended, or with
  `PODSSH_NET=no`, does not start (78); once the net goes bad, each request
  gets a `403` that names no file, and `podssh net ls` on the host says
  why.

## A leg for a member of the net (T-434)

Two members of a net that reach no common road meet at a third member with
the relay role ([mesh.md](mesh.md), section 4). The node makes a pair at
each relay member that the net's document names with a host, at most three,
by its own key, the one that the document names for it (the pair's maker,
T-630). A member that reaches the node by no other road asks such a role
for a leg:

- `POST /v1/leg/<KEY>`, KEY the node's key in 64 hex digits, with the proof
  of a key as for a mint (the `401` with a challenge, then the signature,
  T-448), answers `{"name", "token", "expires"}`: the name of the live pair
  that KEY made there and whose node is joined, and a token of one leg of
  it that the role draws and registers as a node registers its own (T-615).
  One upgrade of `/v1/connect/<name>` takes it; the node hears which token
  was spent, holds none such, and keeps its own window as it was.
- Only a role that mints for keys (`--mint keys:FILE`, `--mint net`) gives a
  leg, and only to a key that it mints for: `403` in the role's words else.
  A key with no pair here, and a pair whose node is not joined, get the same
  `404` ("no node of that key is joined here"), so that the asker learns
  nothing of the pairs that no node serves now. Each ask counts in the
  role's brake, as a mint does.
- The end-to-end channel and the resumable layer run above the leg: the
  role sees bytes that it cannot read, and the node's allowlist, or the net
  that is its door, still decides who gets in.

## A key's share of the pairs (T-630)

A role that mints for keys (`--mint keys:FILE`, `--mint net`, or both)
lends each of them a part of its reverse road, and a pair lives 72 h: one
key that pairs in a loop must not take each of the 4096 places and leave
the others `429` for days. So the role keeps half of its table as a
reserve, in equal parts for the keys that it mints for at that moment (the
list's and the net's members, each read again for the request), one place
at least; the other half goes to whoever asks first.

- A key makes a pair within its reserve while the table has a place, and
  past it while the places left after this one still hold each other key's
  unused reserve. So a busy key among idle ones borrows past its own (with
  4 keys, 2560 of 4096), and each other key still finds its reserve (512
  each); a key alone takes the whole table.
- Past that, `429` with `Retry-After: 60` and the key's own count and
  reserve: `/v1/pair: this key holds N pairs, past its share of M while
  others wait`, which names no other key and no other count. A full table
  is still `/v1/pair: this relay keeps 4096 pairs already`. podssh's client
  says the role's words after its own (`the relay is limiting new pairs;
  try again in 60 s: ...`). The role says `/v1/pair: a key past its share
  of M pairs` on its own lines, after the line that names the key.
- A pair keeps the fingerprint of the key that made it, in memory and in
  the file of `--pairs` (`"maker"`), so that the share holds across a
  restart; a renewal keeps it, and a pair that is stopped or expires gives
  its place back to its key. A file of before has no maker: its pairs, and
  each pair of a role that mints for anyone, count against no key.
- It is a share, not a defence: a holder of several keys of the list has a
  reserve for each, and the reserve moves when the list or the net does. A
  count of the net's members includes those that its policy refuses, which
  makes each reserve smaller, never one key's larger than its part.

## What each key carried, and its budget for a day (T-636)

A role that mints for keys (`--mint keys:FILE`, `--mint net`, or both)
counts what each of them carried through its forward road, as an owner who
lends the relay to their keys needs to know, and to bound
(`crates/podssh-relay/src/serve/usage.rs`, GitHub #134).

- **By the key, never by the token.** The contract's token names no key,
  and a restart ends each one ("Tokens", above), so at each mint for a key
  the role keeps the token's SHA-256, never the token, with the key's
  fingerprint, in memory until the token ends: 64 live tokens a key at
  most, the oldest forgotten first. Two mints in one millisecond make one
  token, so the second key's is made a millisecond shorter. A token minted
  for anyone counts against no key.
- **Each session, once, at its end.** A session of `/connect/`, each link of
  `/v1/layer/` (the layer's own frames among its payload, as for its cap of
  64 MiB) and a session of the HTTP road count their payload each way
  apart, and charge their token's key once, as they end; an empty
  keepalive frame, either way, is no byte, and a request that the role
  refused, or whose target it could not reach, is no session.
- **`--quota MIB`**, a key's budget for a day (UTC), both ways together:
  once a key spent it, each road of the forward path refuses its next
  session before the dial, `403 forward: this key's quota of MIB for today
  is spent` (`layer:` and `http:` on theirs), until the next day. A session
  that began under the budget runs to its own end, so a key may pass its
  budget by the sessions that it holds open, 64 MiB each at most. The
  session that spent it is a line on stdout. Under a budget, a token that
  the role holds no more (past a key's 64) gets `403 forward: this relay
  counts each token for its key, and holds this one no more; mint
  another`, as it would else count against no key; podssh's client forgets
  a cached token that a relay refuses, and mints once more.
- **`--usage FILE`** keeps each key's totals of today and the day before,
  by its fingerprint, in a file of mode 0600, written through a private
  file beside it and a rename, as the file of `--pairs` is, each 2 s while
  a count moved and at a planned stop. A file that does not read, or that
  others may read, stops the start (78), so that no start forgets what a
  key spent; a write that fails is a line, and the next write takes each
  count. A session open at a stop, or the last 2 s before a crash, is not
  kept.
- SIGHUP says each key's totals on stderr, beside the certificate's reload,
  the most of today first, 50 keys at most. The first line names the
  budget and the file. `--quota` and `--usage` with `--mint anyone` or
  `nobody`, which count no key, are refused (64). The relay behind a quick
  tunnel counts in memory alone, with no budget.

## The relay role behind a quick tunnel (T-428)

Where nothing may listen, the node of a quick tunnel serves the role:

```sh
podssh node relay --quick-tunnel --relay --allow owners.txt
podssh ssh --relay-host https://NAME.trycloudflare.com user@target
```

The node dials Cloudflare's edge as for any quick tunnel, and gives each
request of a path of the relay (`/health`, `/v1/mint`, `/connect/HOST/PORT`,
`/relays.json`, `/trace`, `/llms-full.txt`, and each path under `/v1/`) to
the role in place of its 404, on a pipe in the process: the request as
cloudflared's proxy sends one to an origin of HTTP/1.1 (the visitor's
headers but those of one hop, and for a WebSocket the upgrade's three, as
cloudflared sets them), and the role's answer back as cloudflared's writer
sends an origin's, over HTTP/2 (a 101 as 200, the headers serialized) and
over QUIC (a 101 as it is, each header in the metadata). A WebSocket's
frames pass the edge unchanged, so after the upgrade each byte goes as it
came, both ways. With a TARGET too, a visitor's WebSocket at another path
still reaches TARGET; with none, each path is the role's.

The tunnel's name, the one line on stdout, is the relay host. The role
mints, and makes pairs, for the keys of the node's `--allow` by default,
and a key's signed request must name the tunnel as its `Host`, as behind a
listener it must name its TLS's name: the edge took the visitor's TLS for
that name. `--mint`, `--pairs`, `--allow-private` and `--routes` are those
of `podssh relay serve`. The name is new at each run, and a pair names its relay
host, so a pair of the role's serves its node's run; `--pairs FILE` keeps
the pairs all the same, as `relay serve`'s does. A planned stop closes each
socket of the reverse road with `1012` first. The role dials its targets
from the node's host as on a listener: through the host's `HTTPS_PROXY`
when one is set ("The relay role's way out", below), the proxy that the
node's own dial of the edge takes too.

## The relay role's way out (T-457)

The role dials each target of its forward road, and of `/trace`, as
podssh's client reaches its relay (rule 2 of `AGENTS.md`): through the
proxy that the host's `https_proxy`, `HTTPS_PROXY`, `all_proxy` or
`ALL_PROXY` names, the first that is set, by HTTP CONNECT or SOCKS5, read
once as the role starts; the loopback, and what `no_proxy` or `NO_PROXY`
names, go directly (`crates/podssh-relay/src/serve/egress.rs`). A proxy
that cannot be read stops the start (78), and the first line names the
proxy by its host and port, never by its credentials.

- **What the proxy is asked for.** The role's policy checks each address of
  a name as it resolves on the role's host, before any CONNECT, and the
  proxy is then asked for each checked address in turn, never for the
  name: a proxy whose resolver answers otherwise (its own DNS, a split
  horizon, a name that rebinds) reaches nothing that the policy did not
  check, as the exit of T-431 dials its addresses. With `--allow-private`,
  which checks no address, and no `?family`, the name goes to the proxy as
  it came, for the proxy to resolve, so a host with no DNS (the target
  environment's, [target-environment.md](target-environment.md)) reaches
  each target that its proxy reaches; a name that the role cannot resolve
  is else its `502`. The ranges of `--routes` (T-635) keep each check: a
  name is resolved on the role's host, and the proxy is asked for each
  address that is public or inside a range.
- **A refusal.** The proxy's refusal is the role's `502`, `relay: cannot
  reach HOST:PORT: the proxy of the relay's host refused CONNECT ADDR:PORT:
  403 Forbidden`, which a client reads as an answer about the target (Q69).
  The client's words never say where the host's proxy is; the role's line
  (`proxy: the proxy HOST:PORT refused ...`, on stdout for `relay serve`,
  on stderr for a node) does, never its credentials. The proxy's own answer
  is the last word: a CONNECT that it allows is the role's session.
- **`/trace`** gives `"road": "proxy"` and `"proxy": "http"` (or `socks5`)
  for a target reached through the proxy, the address asked of it in
  `dialed` (or the name, with no `address_family`), and the proxy's
  refusal in `error`.

## The relay role's brake (T-454)

`podssh relay serve` counts the requests to `/v1/mint` and to `/v1/pair` of
each address over a sliding minute, with each connection to its mailbox
(T-086, below), the paths together, as the default
relay counts its attempts with no token ("Limits that users see"): the
121st within a minute gets `429` with `Retry-After`, the seconds until the
oldest of the 120 is a minute old, which podssh's client says ("retry in N
s"). Only the requests let through count, so a client that asks again too
soon is told the same end. A keyed mint (T-448) is two requests, its `401`
and the signed one.

- The address is the TCP peer that the listener accepted, never a header,
  which a client could change at each request to count apart. An IPv6
  address counts by its first 64 bits, an IPv4 address in IPv6's form as
  the IPv4 one. Behind the quick tunnel (T-428), the peer is Cloudflare's
  edge, so the node is to give the role the visitor that the edge names in
  `CF-Connecting-IP` ("the client IP address connecting to Cloudflare",
  Cloudflare's page of HTTP headers, read 2026-11-02), which `edge_visitor`
  of `crates/podssh-relay/src/serve/brake.rs` reads as one address, and
  `serve_from` takes. A request whose address the caller does not give
  shares one count with each other such request.
- The counts take 4096 addresses at most, each with the times of up to 120
  requests: an address whose minute is over is forgotten first, then the
  one heard from least lately.
- `/health`, `/relays.json`, `/trace` and `/llms-full.txt` are not
  counted. An upgrade or an open whose token is missing or wrong is
  (T-806): `/connect/`, the layer's links, and a session of the HTTP road,
  over TLS, HTTP/2 and the cleartext road. Each such refusal (`403`) counts
  in the minute of its address, beside the mints and pairs. An address
  whose minute is full gets `429` before its next upgrade's token is read.
  A good token that a later check refuses (the policy, the road) counts
  nothing.
- Behind a TCP balancer of the owner's, `--proxy-protocol RANGES` names it
  (T-807). A connection from RANGES must begin with a PROXY header of
  version 1 or 2 (haproxy's `send-proxy` and `send-proxy-v2`), whose source
  is then the address of the brake, of the slots (T-748) and of the log. A
  connection from RANGES without the header is closed. So is one from any
  other address that begins with a header, as anyone can write one. A
  header of `LOCAL` or `UNKNOWN` (the balancer's own check) leaves the
  balancer's address.
- The first refusal of an address is a line on stdout,
  `/v1/mint: braked, an address past 120 requests in a minute`, which does
  not name the address; the next ones until it is let through again say
  nothing.

## The rate of the relay role (T-726)

`python scripts/relay-measure.py --role --podssh target/release/podssh --out FILE` measures `podssh relay serve`
on the host's loopback, as podssh's client gets it: an OpenSSH sshd behind the role, each measure one `podssh ping`
through it (`scripts/relay_measure_role.py`). The client, the role and the sshd share the host's cores, so the rates
are a floor of the role's own. A release build, on a cloud host of 4 cores and 15 GiB, 2026-11-17:

| Measure | Rate |
| --- | --- |
| One session, 30 MiB each way | 49.1 MiB/s down, 43.2 MiB/s up |
| 16 sessions at once, 30 MiB each way each | 85.4 MiB/s in all (960 MiB in 11.3 s) |
| Cold connects (token, TLS, upgrade, SSH login, `true`) | 191 ms p50, 235 ms p95, one at a time |
| 16 runs of 20 cold connects at once | 40.9 connects/s |
| The role's peak resident memory over the run | 65 MiB |

GitHub's Ubuntu runner of 4 cores, the same release build of `7ae319e`, 2026-11-17 (`relay-measure.yml` with
`role: yes`, run 44092969731):

| Measure | Rate |
| --- | --- |
| One session, 30 MiB each way | 58.4 MiB/s down, 48.8 MiB/s up |
| 16 sessions at once, 30 MiB each way each | 68.0 MiB/s in all (960 MiB in 14.1 s, 16 of 16 passed) |
| Cold connects, one at a time | 177 ms p50, 217 ms p95 |
| 16 runs of 20 cold connects at once | 40.4 connects/s |
| The role's peak resident memory over the run | 63 MiB |

The rate of one session is SSH's, through the client's and the sshd's ciphers; the relay role copies frames. The
measured two speeds of the role's bridge (T-803) are above each of these.

## The relay role's mailbox (T-086)

`podssh relay serve` is a meeting point of the pairing by a short code
([reverse.md](reverse.md), "Pairing by a short code") at `/v1/mailbox`: a
WebSocket of magic-wormhole's mailbox protocol, version 1
(magic-wormhole/magic-wormhole-protocols:server-protocol.md), so that a
user's own relay serves the two ends of `podssh relay pair --code` and
`podssh relay join` (`--pair-mailbox wss://HOST/v1/mailbox`) with no third
party, and a client of magic-wormhole's Python library with podssh's AppID
meets them there (`crates/podssh-relay/src/serve/mailbox/`). So do the two
ends of the net's invitation, `podssh net invite NAME` and `podssh net
join` (T-616), whose exchange has the same AppID and another name in its
sealed version phase; its document goes in parts within the bound of a
body below.

- It serves podssh's AppID alone (`github.com/PodUtils/podssh/pair`):
  a `bind` of another is an `error`, so the role is no public mailbox of
  other applications.
- Each command is answered as magic-wormhole-mailbox-server's
  `server_websocket.py` answers it: an `ack`, then `welcome`, `nameplates`,
  `allocated`, `claimed`, `released`, `closed`, `pong`, each `message` of
  the open mailbox to each side, or `error` with the command in `orig`
  (`crowded`, `reclaimed`, `must bind first`, and the rest of that file's
  words). `allocate` gives the smallest free nameplate from 1 to 999, and
  claims it; a mailbox's id is 16 random bytes in hex, so that none is
  opened past its nameplate.
- Two sides of a nameplate and of a mailbox at most: a third gets
  `crowded`, which is the mailbox's part of a code's single use. A side that
  released a nameplate cannot claim it again. A nameplate goes once each
  side released it, a mailbox, with its messages, once each side closed it.
- Its bounds: 4096 nameplates and 4096 mailboxes held at once, 32 messages
  of a mailbox, a body of 16384 hex digits, a phase of 32 bytes, and 20
  minutes of life for each nameplate, mailbox and connection, as a code
  lives 10; a client that says nothing for 5 minutes is ended, and the role
  pings each one each 30 s. One table for each role, in memory: a restart
  of the role spends each code in flight.
- Each connection counts in the brake as a request of `/v1/pair` does
  ("The relay role's brake", above), as each is an attempt.
- It learns no code: the ends run SPAKE2 over it and seal each later
  message. It sees the nameplate, the sides, the sizes and the times.

## The relay role's probes (T-325)

`podssh relay serve`, and the role behind a node's quick tunnel, serve two
endpoints with which `podssh doctor --stream` measures what a path does to
a stream ([cli.md](cli.md), `podssh doctor`): go-httpbin's `/drip` and
`/anything`, with their queries, under `/v1/probe`, so that doctor asks
go-httpbin (`-prefix /v1/probe`) and the role alike
(`crates/podssh-relay/src/serve/probe.rs`). They need no token, dial
nothing and keep nothing of a body; at most 16 run together, and the next
gets `503` with `Retry-After`. The brake does not count them.

- `GET /v1/probe/drip?duration=S&numbytes=N` (`delay=S` and `code=C` too,
  each as go-httpbin reads it: seconds, or Go's `2s` and `500ms`, with its
  defaults, 2 s of delay among them, so `podssh doctor` asks `delay=0`): after
  the delay, the head with `Content-Length: N`, then N bytes of `*`, the
  first at once and each next one a pause later, the pause the duration over
  the gaps rounded up, as go-httpbin's, so the last goes at the duration;
  each byte is flushed at its own moment, from the start. 600 s and 64 KiB
  at most; a value that does not read is `400`.
- `POST /v1/probe/anything` (or PUT): a body of its `Content-Length`, 8 MiB
  at most, read as it comes and dropped, answered with
  `{"bytes": N, "parts": [{"from_ms", "to_ms", "bytes"}, ...]}`: the reads
  less than 50 ms apart are one part, 64 parts at most, each time from the
  end of the head. A larger body gets `413` before it is read, and one with
  no length or with `Transfer-Encoding`, `411`; the rest of a refused body
  is read and dropped for 5 s, so that the refusal is not lost to a reset.
  A body that waits 60 s for its next bytes gets `408`.
- `/relays.json` names their limits beside the contract's, in
  `limits.probe`: `paths`, `drip_max_ms`, `drip_max_bytes`,
  `body_max_bytes`, `body` (`streamed`), `quiet_max_ms` and `at_once`.
  Behind a quick tunnel's node, which takes a request's body whole, 32 KiB
  at most, before the role reads it, and ends an answer whose bytes stop for
  60 s (`crates/podssh-relay/src/quick/origin.rs`), the role's document
  says so: `behind` (`the node of a quick tunnel`), `body` `whole`,
  `body_max_bytes` 32768 and `quiet_max_ms` 60000, so that a client names
  them as the node's, not the path's.

A relay of the contract alone serves neither, and the default relay
answers no probe; there `doctor --full` measures the quiet limit alone, on
a socket of the reverse road, which that relay ends for no idleness
([relay-operator.md](relay-operator.md), item 6).

## The cleartext road (T-326)

For a proxy that tunnels `CONNECT` but cuts TLS that it does not know, by
its SNI or its certificate (GitHub #56), podssh has a road with no TLS on
the relay's own port, by the operator's ruling Q45: tried last, after the
TLS road failed, with a token minted for that one session and never cached,
as each hop can read the header. SSH inside stays end to end, its host key
checked as on each road; each hop sees the target, the time and the volume,
and that token.

- **The client** (`crates/podssh-relay/src/cleartext.rs`). Once each relay
  host failed, `podssh_relay::open` takes the hosts whose TLS failed in TLS
  itself (a certificate that is not the relay's, a reset or a close in the
  handshake, or its bound: `podssh_ws::cleartext::tls_failed`), the first
  of each deployment alone, one at a time, each within 45 s. For each: the
  same `CONNECT`, through `HTTPS_PROXY`, then `POST /v1/mint?once=1` with
  `{}` and no TLS, signed by the client's key when the relay answers `401`
  with a challenge (T-448); an answer that does not say `"once": true`, or
  whose `expires` is more than 10 minutes away, gets no upgrade, as podssh
  sends no other token in cleartext; then the upgrade of the forward path
  with that token in `X-Relay-Token`. No token of `PODSSH_RELAY_TOKEN` or
  of the cache goes there. Its lines are notes; when the road fails, the
  run's failure, its exit code and the forwarders' fallback stay the TLS
  road's. `PODSSH_CLEARTEXT=no` turns it off, and so does `PODSSH_ECH=strict` (T-1275).
- **The role** (`crates/podssh-relay/src/serve/listener.rs` and
  `cleartext.rs`). `podssh relay serve` peeks at the first byte of each
  connection: `0x16`, a record of TLS's handshake, goes to TLS as before;
  another goes to the cleartext road, unless `--cleartext no`. There it
  serves `GET /health`; `POST /v1/mint?once=1`, for whom `--mint` names and
  under the brake, which answers `{token, expires, scope, "once": true}`
  with a token of the form `once1.<expiry-ms>.<nonce>.<mac>` under the
  role's secret, which ends 5 minutes later; and `GET /connect/<host>/<port>`
  with such a token, which the upgrade spends, whatever its end, so that a
  second use gets `403`. The role keeps the spent tokens until their end,
  65536 at most, and refuses one more past them. A token of 72 h, the mint
  of one, the reverse road, `/relays.json`, `/trace` and the probes get
  `403` in cleartext, and go over TLS. Over TLS, `POST /v1/mint?once=1`
  mints the same token of one session, and the role's forward road takes it
  once.
- **The probe of #56** (`podssh_ws::cleartext::probe`, `podssh doctor`'s
  line `cleartext`, [cli.md](cli.md)): a `CONNECT` to a host's port, then
  `GET /health` with no TLS, no token and no target, and what came back,
  named: a reset or a close with no answer, a record of TLS, the edge's
  refusal (`400`, in nginx's words "The plain HTTP request was sent to
  HTTPS port"), a refusal by policy (`403`), a redirect, or an answer.
- **The default relay** serves TLS alone on 443 (Cloudflare's edge), so its
  mint in cleartext is refused there. Measured on 2026-10-30 through a
  cloud container's proxy: the cleartext `GET /` was reset with no answer.
  Again on 2026-11-04 (T-326, `podssh doctor --quick`): 443 reset with no
  answer, and port 80 answered with the relay's own `/health`. What its
  edge answers to cleartext from a path with no such proxy waits for the
  live run of T-326 on a runner, and its want is item 7 of
  [relay-operator.md](relay-operator.md).
## The relay role's HTTP road (T-319)

For a proxy that ends TLS for the relay's name, refuses the WebSocket
upgrade and still carries plain requests and their answers (GitHub #55; the
proxy of a Claude Code cloud container documents such a refusal, T-311),
`podssh relay serve`, and the role behind a node's quick tunnel, carry a
session of the forward road over requests of HTTP/1.1
(`crates/podssh-relay/src/serve/http_road/`); podssh's client speaks it
once each relay host failed and the way to one refused the upgrade
([cli.md](cli.md), "The HTTP road after the relay hosts";
`crates/podssh-relay/src/http_road/`). Its split form keeps two connections
to the host, which the operator's ruling Q44 allows on this road alone; the
serial form, one, is its fallback. The default relay serves none of it
([relay-operator.md](relay-operator.md), item 5).

- `POST /v1/http/open/HOST/PORT[?family=4|6]` with the forward token in
  `X-Relay-Token`, as `/connect/` takes it: the role checks the target by
  the same policy, dials it the same way (through its host's proxy when one
  is set), and answers its refusals as `/connect/` does (`403 forward: ...
  not in the ALLOW list`, `502 relay: cannot reach ...`); else `200` with
  `{"session", "key", "batch_max", "wait_max_ms", "down_max", "forms"}`.
  The id is 32 hex digits, the key 43 characters of base64url; 256
  sessions of a process at once at most, then `503` with `Retry-After`.
- Each later request names the session by its id in the path, and proves
  it by its key in `X-Session-Key`, never in a URL. A wrong key and an
  unknown id get the same `404 http: no such session`, with `X-Refuse:
  unknown session`.
- `POST /v1/http/s/ID/up?seq=N[&fin=1&total=BYTES]`: one batch,
  `batch_max` bytes at most (256 KiB; 32 KiB behind a quick tunnel's node,
  which takes a body whole), numbered from 0. `204` with `X-Seq: N` once
  the role stored it, never before; a number taken before is the same
  batch, answered alike (`204`, `X-Seq: N`) and stored once; another number
  than the next, or a batch after the last, is `409`. The role holds 8
  batches that the target has not taken (`pod-relay`'s `window::Up`), and a
  batch past them waits 10 s for room, then gets `503` with `X-Refuse:
  full` and `Retry-After: 1`, and the window does not move. `X-Ack` in each
  answer is the batches that the target took. The batch of `fin=1` carries
  `total`, the bytes up of the whole session (`400` without it); a total
  that differs from the bytes stored ends the session `1002 count
  mismatch`. After the last batch the target gets TCP's half-close.
- `GET /v1/http/s/ID/down?at=OFFSET&wait=MS`: the target's bytes from
  OFFSET, which says that each byte before it came, so the role forgets
  them; it holds 2 MiB that no request acknowledged, and reads the target
  no further until one does. With bytes there, `200` with `X-Offset:
  OFFSET`, which streams them in chunks on a kept connection, or to the end
  of the connection, and ends 20 ms after nothing more came, or at
  `down_max` (1 MiB), so that a hop that holds an answer to its end holds a
  short one; with none within the wait (25 s at most), a whole `204`. A
  newer request down ends an older one. An offset before what came, or past
  what the role sent, is `409`.
- `POST /v1/http/s/ID/x?[seq=N&]at=OFFSET&wait=MS[&fin=1&total=BYTES]`,
  the serial form: the batch, as `up` takes it, when `seq` is given, then
  the bytes down from OFFSET in a whole answer of their length, with
  `X-Seq: N`; an exchange that carried a batch waits for no byte down.
  While its caller has not read the bytes down, the client sends its
  batches by `up` on the same connection.
- `POST /v1/http/s/ID/close` ends the session (`1000 client closed`).
- `POST /v1/http/one/HOST/PORT[?family=4|6]`, the one-POST form (T-622),
  for a way whose hops pass a request's body as it comes: a request of
  HTTP/1.1 with `Transfer-Encoding: chunked` (`411` else), with the open's
  checks, refusals and bound on sessions at once (the two forms count
  together). `200` at once, its answer in chunks, whose first bytes are the
  mark `podssh-http-one 1` and a newline; then each chunk up goes to the
  target as it comes, and the target's bytes come down in chunks as they
  come, on that one connection, with no session id. The body's last chunk
  is TCP's half-close to the target; the target's end is the answer's last
  chunk. The limits are a session's, and one that is met ends the
  connection with no last chunk, which the client reads as a cut. A hop
  that holds the body to its end holds the mark too: a client that waits
  for the mark with a bound, then takes the split form, needs no probe of
  the way. Behind a quick tunnel's node, which takes a body whole, the
  mark does not come. podssh's client of the form is `pod-relay`'s
  (PodUtils/podcrates); until a tag of it speaks the form, curl does
  (`crates/podssh-relay/tests/http_road_one.rs`).
- `POST /v1/http/open-layer/HOST/PORT[?family=4|6]` and `POST
  /v1/http/one-layer/HOST/PORT[?family=4|6]` (T-798) open a session of the
  split or serial form, or of the one-POST form, whose bytes are one link of
  the role's resumable layer ("The relay role's resumable layer", below),
  not a connection to the target: for a way that refuses the upgrade of
  `/v1/layer/`. The token, its budget, the policy and the bound on sessions
  at once are checked as for `open`, and a refusal of the token says
  `layer: missing or wrong token`; the layer dials the target after its
  handshake, as on `/v1/layer/`. Each link of a session is a new session of
  the road, so a session of the layer resumes on a new one after the old one
  is lost. The role's lines say `http open layer` and `http one open layer`.
  podssh's client is `pod-relay`'s `Dialer::link_or_road` (PodUtils/podcrates
  `v0.65.0`).
- Once the session ended, each request gets `410` with `X-Close: CODE
  REASON`, the close codes and reasons of the forward road ("Errors and
  close codes"), for 60 s, then `404`. The target's end is `1000 target
  closed`, once a request down acknowledged each of its bytes; a `1000`
  carries `X-Total`, the bytes down of the whole session, which the client
  fails when they are not the bytes that came.
- A refusal of the role names its reason in `X-Refuse` (GitHub #221, the
  invariants 6 to 10): `full` (`503`), `unknown session` (`404`), `not
  allowed` (`403`: the token, its budget, the policy). The limits are
  the forward road's: 24 h with no payload, 7 days, `--max-session-mib`; and a
  session with no request for 60 s ends with `1001 client gone`.
- A connection carries one request after another while its client keeps
  it, and a request of another path that comes on it goes to the role's
  routes. Behind a quick tunnel's node, which passes an answer to the end of
  its connection, each answer closes its connection.
- `/relays.json` names the road's own limits in `limits.http`, beside the
  contract's five, a field that a client which does not know it ignores:
  `paths`, `forms` (`split`, `serial` and `one`), `layer_paths` (the two
  opens of a link of the layer), `batch_max_bytes` (32768 behind a quick tunnel's node),
  `window_batches` (8), `hold_ms` (10000, a batch's wait for room before
  `full`), `down_window_bytes` (2 MiB), `down_max_bytes` (1 MiB),
  `wait_max_ms` (25000), `absent_ms` (60000, before `1001 client gone`),
  `kept_ended_ms` (60000, while an ended session still answers `410`) and
  `sessions_max` (256).

The role's lines say `http open` and `http close CODE` for each session.
Measured on 2026-11-04 (`crates/podssh-relay/tests/http_road.rs`, 8 passed, and
`crates/podssh-relay/tests/http_road_quick.rs`, 2 passed): 20 MiB each way in each form, each
byte once through lost and cut answers.

## The relay role's HTTP/2 (T-321)

The contract's upgrade is HTTP/1.1, one TLS connection for each session.
RFC 8441 carries a WebSocket as one stream of an HTTP/2 connection
(GitHub #51), so that a process's sessions to one host (`podssh each`, a
fan-out of `job`) share one TLS connection. The default relay's edge
chooses `h2` and offers no extended CONNECT (measured 2026-10-30,
[relay-operator.md](relay-operator.md), item 8); `podssh relay serve`
offers it (`crates/podssh-relay/src/serve/http2/`):

- **ALPN.** The listener offers `h2`, then `http/1.1` (and `acme-tls/1`
  with `--acme`); `--http2 no` offers `http/1.1` alone, as before. A client
  that offers no ALPN, as each road of podssh but this one, gets HTTP/1.1.
- **SETTINGS.** `SETTINGS_ENABLE_CONNECT_PROTOCOL` 1, 16 streams at once
  (`MAX_CONCURRENT_STREAMS`), a window of 1 MiB for each stream
  (`INITIAL_WINDOW_SIZE`) and 16 MiB for the connection, so that a stream
  that a slow target holds full takes no other stream's window, and a
  connection holds 16 MiB of a client's bytes at most.
- **A session.** `CONNECT` with `:protocol websocket`, `:scheme https`,
  `:authority` and the `:path` of the upgrade (`/connect/<host>/<port>`
  with its knobs, the layer's or the reverse road's), `sec-websocket-version:
  13` and the token in `x-relay-token`, with no `Sec-WebSocket-Key` (RFC
  8441, section 5). The role makes it the upgrade of HTTP/1.1 of that path,
  with a key of its own, on a pipe in memory to its routes, so that each
  road keeps its token, its checks, its brake and its limits; the `101`
  is answered `200`, and the frames of RFC 6455 then cross the stream as
  they cross TCP, the client's masked. A refusal is the upgrade's, with its
  status and its body (`403 forward: missing or wrong token`, `502 relay:
  cannot reach ...`). A `CONNECT` with another `:protocol` gets `501`, one
  with none `405`.
- **Other requests.** Each request that is no extended CONNECT (the
  documents, the mint, the reverse road's calls) answers as over HTTP/1.1,
  whole (T-1137: a client that does not ask again over HTTP/1.1, as Node's
  `fetch`, gets them here). The HTTP road's requests and the probes' are
  reset with `HTTP_1_1_REQUIRED` (RFC 9113, section 7), as each keeps a
  connection as HTTP/1.1 gives it; a client of HTTP/2 that follows asks
  again over HTTP/1.1. A WebSocket of the reverse road or of the
  mailbox is the upgrade of its path, as a session is.
- **An end.** A connection with no stream for 120 s ends with a `GOAWAY`.
  The end of a session's stream is the WebSocket's; a stream reset by the
  client ends its session alone; a lost connection ends each session on it.

The role's lines say `h2` for each connection of HTTP/2, beside `upgrade`
for each session. podssh's client takes the road to a relay host that the
user named, and to the default relay with `PODSSH_H2=yes` alone
([cli.md](cli.md), "The WebSocket over HTTP/2"; `crates/podssh-ws/src/h2_road/`).
Measured on 2026-11-04: `cargo test -p podssh-relay --features serve,plain-ws --test
relay_serve_h2`, 6 passed (`crates/podssh-relay/tests/relay_serve_h2.rs`).

## The relay role's resumable layer (T-173)

A forward session to a standard sshd ends at each drop of the client's
link: the contract's `/connect/` ends the target's connection with its
WebSocket. `podssh relay serve`, and the role behind a node's quick tunnel,
serve `/v1/layer/<host>/<port>` beside the contract, where the role is the
far end of podssh's resumable layer ([design.md](design.md), section 5) for
a target that speaks none, as a node is for its TARGET
(`crates/podssh-relay/src/serve/layer.rs`):

- each WebSocket to the path is one link of a session; the role greets,
  and the layer's handshake tells a new session from a resume; where a way
  refuses the upgrade, a session of the HTTP road at
  `/v1/http/open-layer/HOST/PORT` or `/v1/http/one-layer/HOST/PORT` is a
  link instead, with the same checks (T-798), and a session may resume on
  either kind of link;
- the target is dialed once, after a new session's handshake, so a link
  that never completes one costs no dial; it waits while the client's link
  is lost, until a resume on a new link carries the session on, or the
  layer's 10 minutes pass and the target is shut;
- the token (`X-Relay-Token`), the upgrade and the policy are checked
  before the upgrade, for each link, with the refusals of `/connect/`
  (`403 forward: ... not in the ALLOW list`, `502 relay: ...`); a
  `?family` holds, and the dial of a new session waits for its handshake
  whatever `?dial` and `?precheck` say;
- the layer's secret never crosses the role: each resume proves it with
  the nonces of its own link, and the path names the target alone;
- each link keeps the limits of a session (24 h with no payload, 7 days,
  `--max-session-mib`); the layer's heartbeat is payload, and the client moves the
  session to a new link at 48 MiB or 11 h (T-155);
- the sessions hold 256 MiB of replay buffers at most, 4 MiB each
  (`--resume-budget MIB`, from 4 to 16384, or 0 for none, which offers no
  road), and one whose link is lost is kept 10 minutes
  (`--resume-deadline TIME`, from 1 minute to 72 h, which the layer's
  `GREETING` names to the client); a new session past the budget is
  refused in its handshake, with the layer's `REFUSE` (busy, code 6) and
  words that name what holds the budget, before its client sent a byte of
  it, and the role's stdout says it once a minute at most; the budget
  counts each new session from its admission, before its target is dialed,
  so that new sessions at once do not pass it together;
- a restart forgets each session: a resume then gets the layer's refusal
  of an unknown session, once its client minted a new token where the role
  mints for it, and else `403` for the old one; either ends the session;
- the role names `end.v1` in its `GREETING` (T-632): a client that names it
  too ends its bytes with the layer's `END`, and the role shuts the
  target's writing side (TCP's half-close) once it wrote each byte before
  the end, and reads on, so a target that reads to the end of its input
  still answers; the target's own end goes back as `END`, or as `CLOSE`
  where the client's `END` came first, and the session ends when that
  `CLOSE` is answered. A client that does not name it gets `CLOSE` at
  either end, as before, and the end of its bytes ends the session.
  `podssh proxy` names it, and `podssh ssh`, whose SSH ends both ways at
  once, does not.

`/relays.json` offers it in `forward`: `layer`, `true` where a new session
can have room, and `host`, the name of this process for each link of a
session, `HOST` or `HOST:PORT`, which `--resume-host` gives, else `null`. A
client asks for the layer only where `layer` is `true`
(`PodUtils/podcrates:crates/pod-relay/src/forward_layer/offer.rs`). The client of the
library (`PodUtils/podcrates:crates/pod-relay/src/forward_layer/client.rs`) sends each link
of a session, the first too, to the host that `host` names, else to the
host whose document it read, never another of a list, as only that process
holds the session; it takes a `host` that is the host it asked, with any
port, or a host of its deployment by the pool's rule (another host under
its parent domain), and for an address the same address alone; another
name is said in a line and not taken. A refusal that a new link would get
again (`401`, `403`, `404`, `410`) ends the session, and each other failure
is tried again with the layer's backoff until the deadline; a `REFUSE`
(busy) of the first link's handshake sends the session to the contract's
`/connect/`, with no resume. `podssh proxy` and `podssh ssh`, and each
command that reaches its server as `podssh ssh` does, take it where the
first host offers it: its offer kept for a day, read at each run with
`PODSSH_RELAY_LAYER=yes`; a kept offer whose host answers `404` for the
layer's path is forgotten and the session takes `/connect/`
([cli.md](cli.md)). The default relay offers none
([relay-operator.md](relay-operator.md), item 16): a Durable Object of that
deployment would be its far end.

Where several processes of the role serve one name, behind a balancer or
the addresses of one DNS name, each gives `--resume-host`, a name that
reaches it alone and that its certificate holds, so that each resume
reaches the process that holds its session; each link, the first too, gets
its token at that name, as the forward opener mints at the host that it
dials. The test of it (`crates/podssh-relay/tests/session_relay_resume.rs`)
puts two processes behind one name that a balancer sends to each in turn.
The live run of the road, on a GitHub runner to its own sshd with the
client's link cut by `scripts/fake-proxy.py`, is
`.github/workflows/relay-layer-live.yml`, started by hand alone, which runs
`scripts/relay-serve-live.sh` with `layer`.

## The relay role's QUIC (T-667)

Over TCP a session costs a TCP handshake, TLS and the upgrade before its
first byte, and one lost packet holds each byte behind it. QUIC on UDP has
a handshake of one round trip, connection ids that outlive a rebinding of
the NAT, and a stream that waits for no other. osewa races QUIC against its
TCP WebSocket ([research/osewa.md](research/osewa.md), Q99). `podssh relay
serve --quic yes` serves QUIC beside its listener
(`crates/podssh-relay/src/serve/quic.rs`), and podssh's client races it
before its TCP roads (`crates/podssh-relay/src/quic_road/`):

- **The socket.** UDP at the address and port of `--listen`, bound with the
  listener before the role gives up its capabilities (T-629), a second
  socket that the user asks for (Q1, rule 2 of `AGENTS.md`):
  `PODSSH_LISTEN=no` refuses it, and a port that another process holds
  stops the start. QUIC is off unless asked.
- **TLS and ALPN.** TLS 1.3 with the certificate that the listener presents
  at that moment (read again on SIGHUP, renewed by ACME), and the ALPN
  `podssh-relay/1` alone, which no client of HTTP/3 and no CA's TLS-ALPN-01
  offers. Tokens of address validation are tagged with HMAC-SHA-256 of a
  key of the process, in pure Rust.
- **A stream is a connection.** Each bidirectional stream that a client
  opens is one connection of HTTP/1.1 to the role's routes, read as a TCP
  connection is: the upgrade of `/connect/`, of `/v1/layer/` or of the
  reverse road, the mint, the documents, with the same token, checks, brake
  (by the client's address) and limits. The role opens no stream; a
  connection holds 64 at most, and ends after 30 s with no packet. Each
  connection is a line `quic` on stdout, beside `upgrade` for each session.
- **The offer.** `/relays.json` names the port in `forward.quic`, beside
  `layer` and `host`. A client keeps it with the offer of the layer, for a
  day (`PodUtils/podcrates:crates/pod-relay/src/forward_layer/kept.rs`), from the read that
  the layer's offer makes before a session to a host that the user named
  (Q96): no request more.

The client's race (`PODSSH_QUIC`, the manual's THE RELAY): by default to a relay
host that the user named and that offered QUIC, `yes` to each relay host,
`no` to none, and so does `PODSSH_ECH=strict` (T-1259); never where a proxy is set for the host, as no HTTP proxy
carries UDP. QUIC goes first: the quick tunnel's probe of UDP (T-400), one
packet of a reserved version to the first address of each family, which a
server of QUIC answers with a Version Negotiation within 300 ms (Q82); then
QUIC's handshake, one stream, and the contract's upgrade on it. The TCP road
starts 300 ms after QUIC, or at once where QUIC failed; the first session is
kept and the other road is dropped where it stands, which closes its
connection: two connections to one host for a short time, as the race
between relay hosts makes (Q86, T-667's Decision). The relay's refusal of a
token or a target on either road ends the race. A host whose UDP failed is
not tried over QUIC again by that process for 10 minutes, and one whose QUIC
answered is not probed again for as long. The resumable layer stays above
each road: a session that QUIC loses resumes on QUIC or on TCP. The test of
it (`crates/podssh-relay/tests/relay_serve_quic.rs`) carries sessions over
QUIC to the role on the loopback, and takes TCP where UDP is refused or
dropped. Measured on 2026-11-05: those 3 tests passed, on the loopback.

## SSH on the relay role's port (T-644)

An owner whose host lets one port in, 443, served the relay or a shell on
it, not both: an SSH client on the role's listener met the cleartext road,
which waits 30 s for the head of an HTTP request that never comes (GitHub
#142). `podssh relay serve --sshd ADDR:PORT` names an sshd of the owner's,
and the listener sends an SSH client to it
(`crates/podssh-relay/src/serve/sshd.rs`):

- **The decision.** The listener peeks at the first byte, as before: a
  record of TLS's handshake goes to TLS. With `--sshd`, another first byte
  is followed by a peek of up to four bytes, within the same 30 s; `SSH-`,
  the start of each SSH client's version line (RFC 4253, section 4.2),
  goes to the sshd, and each other start goes to the cleartext road, or to
  TLS with `--cleartext no`, as before. The bytes are peeked, never taken,
  so the sshd reads the client's line whole. With no `--sshd`, nothing
  changes. QUIC (T-667) and the role behind a quick tunnel (T-428) have no
  SSH.
- **A client that waits.** A client that waits for the server's line before
  it sends its own is never routed, as the role never speaks for an sshd:
  its connection ends after the 30 s, as before. OpenSSH's client sends its
  line first. So a port scanner's silence dials nothing.
- **The dial.** The sshd is the owner's own service, not a target of the
  role's policy, which refuses the loopback: it is dialed as named, by the
  role's way out ("The relay role's way out", T-457), so the loopback, and
  what `NO_PROXY` names, go directly, and another address goes through the
  host's proxy where one is set, as rule 2 of `AGENTS.md` has each dial of
  the role go. ADDR is an address, not a name (64). Each byte is then copied
  both ways, with `TCP_NODELAY` on both sockets so that the role adds no
  wait to a keystroke, until each side ended; no token, brake or limit of
  the contract applies.
- **What it publishes.** A shell for each client that reaches the port,
  behind the sshd's own authentication alone. The first line says so. The
  sshd sees each client as the address that the role dials it from: its log
  names that address and a port, and the role's line on stdout, `sshd from
  PEER, at the sshd as ADDR:PORT`, maps it to the client; another, `sshd
  from PEER ended after N s, U bytes up and D down`, ends it. OpenSSH 9.8
  and later shut out a source of failed logins (`PerSourcePenalties`): the
  role's address is one source for each client, so one client's failures
  would shut out each other, and the owner's sshd needs
  `PerSourcePenaltyExemptList` with that address.
- **An sshd that does not answer.** The client gets one line before any
  version line, `podssh relay serve: the sshd of this port does not
  answer`, which RFC 4253 lets a server send and which names no address of
  the host; the role's line names the sshd and why. The role then reads
  what the client sent, 5 s and 64 KiB at most, so that its close is no
  reset that loses the line.

The tests (`crates/podssh-relay/tests/relay_serve_sshd.rs`, and
`serve_sshd` of `crates/podssh-cli/tests/relay_serve.rs`) run a stand-in
sshd that keeps each byte, OpenSSH's sshd, and OpenSSH's client logging in
through the role's port with a key; measured on 2026-11-05: 8 and 27 passed.

## A name published on the relay role's port (T-649)

An owner with one public port, 443, and the role on it published SSH through
a pair, not a node's own HTTPS site with its own certificate: the role
answered each ClientHello with its own certificate before it knew the name
(GitHub #147). `podssh relay serve --publish NAME=PAIR` publishes NAME, a DNS
name, to the node of PAIR, a pair of the role's
(`crates/podssh-relay/src/serve/published.rs`):

- **The decision.** Before its own TLS, the listener peeks at the
  connection's ClientHello, within 10 s and its one record of 16 KiB at
  most, TLS's own bound of a record, and takes none of its bytes
  (`crates/podssh-relay/src/serve/sni.rs`). A server name of the table, in
  any case and with or without a trailing dot, as DNS matches names, goes to
  the pair's node; each other start goes on as before: a client by address,
  which sends no name; another name; a record cut short, which goes to the
  role's TLS after the 10 s with what came; a record longer than 16 KiB, a
  hello in two records, a second name, or lengths that contradict each
  other, at once; and what is no TLS (the cleartext road, `--sshd`). With no
  `--publish`, nothing changes. The role's QUIC (T-667) and the role behind a
  quick tunnel (T-428) publish no name.
- **The session.** The connection, each byte untouched from its first, is
  one session of the pair's reverse road: the role is its operator in its
  own process, a pipe that the operator's leg carries as it carries a
  socket, so that the node hears `open`, its `ready` comes before any byte,
  and each byte keeps the order and the bounds of an operator's leg
  (`crates/podssh-relay/src/serve/reverse/publish.rs`). After the visitor's
  end of its input, the node's bytes still go to it until the node ends the
  session or is silent for 15 s, as the forward road keeps a target's
  (T-671). The contract's bounds hold: no cap of a session, and 1 MiB for a
  visitor that reads more slowly than its node sends (`1011 relay
  backpressure`), as for an operator of a node with `--plain`; a site that
  serves large files to slow visitors is better published by the quick
  tunnel (`podssh funnel`, T-180).
- **What the role sees.** The name, which routed the connection, and never a
  byte of the session, as the node's TLS ends it: the role holds no key of
  the name. A line on stdout names the name, the visitor's address and the
  pair at the start, and the bytes each way at the end; the first line
  names each published name and its pair.
- **The node.** `podssh node NAME --publish-tls TARGET` serves the pair's
  sessions as the site: each is one connection to TARGET, a TLS service of
  its host that answers with its own certificate, the bytes as they came,
  with no resumable layer and no end-to-end channel, which a visitor speaks
  neither of. With `--acme SITE`, the node ends TLS itself with a
  certificate for SITE from an ACME CA, and TARGET gets the cleartext. Its
  first line names the pair's name, for `--publish`.
- **ACME.** A CA's validation of a published name, which offers
  `acme-tls/1` alone (RFC 8737), goes to the node too, so that the node
  proves the name for a certificate of its own on the role's port and needs
  none of its own. The role's `--acme` name is never published (64), so its
  own validations stay the role's.
- **A name with no node.** A name whose pair is not one of the role's, has
  ended, or has no node joined, or a node that refuses the session, closes
  the connection, as no TLS of the role's answers for a name that it
  publishes; the line says why.
- **The table.** Pairs are made after the role starts, and `--publish` is
  read at the start: the owner keeps the pairs with `--pairs FILE`, makes
  the pair, and starts the role again with `--publish NAME=PAIR`, its nodes
  coming back after its `1012`. A node renews its pair at the role in its
  last day (T-592), so the name that `--publish` names holds.

The tests (`crates/podssh-relay/tests/relay_serve_publish.rs`, with the
reader's own on the ClientHellos of RFC 8448 and RFC 9001 and on those that
rustls writes, and `serve_publish` of
`crates/podssh-cli/tests/relay_serve_node.rs`, through the binary with an
HTTPS server and a client of Python's `ssl`) passed on 2026-11-05
(T-649).

## The relay role as a meeting point (T-720)

`podssh relay serve --relay-roads iroh,derp` makes the role the meeting
point of its own net, on its one listener (rule 2: no listener of its own).
A net whose hosts let only port 443 in then meets at a host of its owner's,
where its members used n0's iroh relays and Tailscale's DERP fleet.

- **iroh** (`crates/podssh-relay/src/serve/meet_iroh.rs`, the feature
  `iroh-serve`, which `iroh` of podssh-cli turns on): iroh's relay protocol
  at `/relay`, with iroh-relay's own server code (the vendored 1.6.0 of
  PodUtils/podcrates, its feature `server`): its handshake, its hook of
  access and its registry of clients, which forwards each datagram to the
  key that it names. iroh-relay serves its route with hyper on a listener
  of its own; here the role's listener already read TLS and the head, so
  the role answers the upgrade (`Sec-WebSocket-Protocol` of `iroh-relay-v3`,
  `-v2` or `-v1`, the newest offered; none is 400) and hands the session's
  binary messages to iroh-relay, as its own embedding test with axum does.
  The role's TLS exporter is not reachable there, so a client proves its key
  by the challenge, one round trip more. From v3 on, the client signs the
  challenge with the URL that it dialed, and the role checks it against its
  own URLs (`meet_iroh_urls.rs`, T-1122), so that a signature that another
  relay saw is refused here (`signature invalid`). The URLs are `https://`
  and `http://` of each name that the role holds, at the default port and at
  the listener's: the DNS names of its certificate, the name of `--acme`, the
  host of `--resume-host`, never a name of `--publish`; and the request's SNI
  or `Host` only where it is one of those or one label under a wildcard of
  the certificate. With no name (a certificate of an address alone), the
  role offers v2 and v1 alone, as iroh-relay's own server does with no
  relay URL, and its first line says so. The names are read again at each
  change of the certificate (SIGHUP, a changed file, ACME's first or renewed
  certificate, seen within a minute), with a line, and bind the next
  handshake with no restart. Whom it
  admits follows `--mint`: anyone, the keys of its list, the members of its
  net (an endpoint's key is a key of podssh's identity); `--mint nobody`
  stops the start (64). A refused endpoint gets iroh's denial, `not
  authorized`, and the role's line names its fingerprint. `/ping` answers
  an empty 200 with `Access-Control-Allow-Origin: *`, as iroh's relays do.
  A build with no iroh road refuses `--relay-roads iroh` (70).
- **derp**: DERP at `/derp` (T-106) for the keys of `--derp-keys FILE`;
  with no file, for each node key, and only where the role mints for
  anyone, as derper with no `--verify-clients`. `--derp-keys FILE` alone
  turns DERP on, as before.
- **Probes.** Each road serves `/generate_204` with a 204 and the answer
  to Tailscale's (`X-Tailscale-Challenge`) and iroh's (`X-Iroh-Challenge`)
  challenges, as derper and iroh-relay answer them, so that a client tells
  a captive portal apart.
- **`/relays.json`** names the roads as `meet`: `{"iroh":
  "https://HOST:PORT/", "derp": "HOST:PORT", "probe": "/generate_204"}`,
  each `null` when off. A member of the net that holds a relay member reads
  that member's `meet` from the day's ask of its list (`pod-relay` keeps it,
  each value on the member's own host or dropped), and with no
  `--iroh-relay` and no `PODSSH_IROH_RELAY` lists its iroh relay before
  n0's (`crates/podssh-cli/src/iroh_way.rs`), so the net's peers take it as
  their home relay where it answers. The DERP home stays `--ts-relay`'s:
  `podssh ts` takes one relay, which a member's DERP of `--derp-keys` may
  refuse (T-720).

What it does not do: rate limits of each client, which iroh-relay's own
server has; the role's slots and its log bound and name each connection.
iroh's QUIC address discovery is a socket of its own, `--iroh-qad` (T-1133,
below).

## The relay role as a deployment's middleware (T-1133)

The operator's ruling of 2026-12-08: VPS middlewares are the default route of
the three public relays (the ssh relay, the ts relay's DERP, the iroh relay),
each Worker the fallback. A middleware runs one `podssh relay serve` on its own
DNS-only names (`mw-NAME.ssh.`, `.ts.` and `.iroh.` of the relay's zone),
which ends its own TLS. The flags of that role:

- **Several names** (`--acme NAME`, repeatable): one certificate from ACME for
  each name, each with its own order and its own `Served`, and a resolver
  (`podssh_ws::tls_server::ByName`) that gives a handshake the pair of the name
  that it asks for, a CA's validation of a name that name's challenge, and
  another name the first's. The contract asks for one certificate of the three
  names; `pod-acme` at the pinned tag orders one identifier, and podssh takes
  an order of several identifiers at the next take of PodUtils/podcrates
  (T-1135). A client cannot tell the two apart.
- **The Worker's tokens** (`--token-secret SCOPE=FILE`, repeatable, scopes
  `forward` and `iroh`): `ephm1.<expMs>.<scope>.<mac>`, `mac` the hexadecimal
  HMAC-SHA256, keyed by the bytes of the deployment's `MINT_SECRET`, of
  `ephm-token-v1\n<expMs>\n<scope>`, compared in constant time, ending at most
  72 h (and 5 minutes for another host's clock) after it is checked. A token
  of the Worker works at the middleware and one of the middleware at the
  Worker. With no secret for a scope, the role keys it with a secret of its
  run, as before. `POST /v1/mint` mints `iroh` at a name with the label `iroh`
  where the role holds an `iroh` secret, else `forward`.
- **iroh's relay with a token**: with an `iroh` secret, `/relay` takes a
  client with a live `iroh` token as `Authorization: Bearer TOKEN` (iroh 1.6's
  `ClientBuilder::auth_token`) or `?token=TOKEN` (a client in Wasm), and
  answers any other upgrade 401 before it. Anyone mints one: the relay is
  public.
- **DERP's allowlist** (`--derp-keys-url URL`, `--derp-keys-token FILE`): the
  ts Worker's list of node keys, asked each 60 s through the host's proxy with
  the bearer token (read again for each ask), 1 MiB at most, no redirect.
  Each 200 that parses is written whole over the file of `--derp-keys`,
  which DERP reads at each login and a restart reads first. A 200 is the
  list also with no key (the Worker's allowlist missing or malformed: DERP
  refuses every node, as the Worker does), said as a warning; its
  `X-Allowlist-State` and keys are `/health`'s `derp_list`. A 304 to the
  ETag of the last 200 keeps the copy fresh. Any other answer (503 when the
  Worker cannot read its list, 401, 403, 429) or a failed fetch keeps the
  copy, with one line at the first failure of a run, and a `Retry-After`
  delays the next ask. DERP admits nobody until the first answer is
  written, nor once the copy's last good answer is older than 30 days.
- **STUN** (`--stun ADDR:PORT`, DERP's `STUNPort` 3478): each Binding request
  gets its source in XOR-MAPPED-ADDRESS (pod-turn's codec); any other datagram
  gets nothing.
- **QUIC address discovery** (`--iroh-qad ADDR:PORT`, iroh's 7842):
  iroh-relay's own QUIC server, its QUIC part alone, with the role's resolver
  of each handshake.
- **Port 80** (`--http-listen ADDR:PORT`): `/generate_204` with the answer to
  its challenge (DERP's `CanPort80`), and a 308 to the same name and path over
  HTTPS for each other request.
- **`/health`** has `roads`: `forward` and `reverse` true, `derp` while its
  list admits, `iroh`, `stun` and `qad` once on. A discovery of the Workers
  leaves out a middleware whose needed road is false. Its `iroh` object counts
  what iroh's relay carried since the start, as iroh-relay's server keeps the
  counts: datagrams received, sent and dropped (a peer gone, or the queue of
  a client full), the other frames dropped, bytes each way, and clients that
  came and went; `null` before the first client (T-1143). Its `derp` object
  counts DERP's links, packets forwarded and their bytes, and packets dropped
  by reason: no peer, a full queue (512 packets or 256 KiB a client), a
  failed write (T-1151).
- **`/llms.txt`** beside `/llms-full.txt`: the short index of the same facts,
  at the name asked for. The name decides the subject (T-1145): a name with
  the label `ts`, where DERP is on, gets a document of a DERP relay first
  (`/derp`, its probes, `/generate_204` on port 80, STUN, self-service
  admission at the deployment's `/v1/admit` with its one curl, the DERP map,
  the fallback); one with the label `iroh`, where iroh's relay is on, a
  document of an iroh relay first (the relay URL, the `iroh` token and where
  it is minted, QAD, `/ping`, the fallback); each with the host's other roads
  after it. Each other name gets the relay's document, whose headings
  `podssh relay spec` checks. The deployment's host of each road is
  `--fallback ROAD=URL` (its origin alone), DERP's by default the origin of
  `--derp-keys-url`; the role names no other host.
- **`--print-unit`**: the system unit of the command line, rendered by
  `pod-unit`: `DynamicUser=yes`, `StateDirectory=podssh-relay` as podssh's
  cache, the bind of a port under 1024 alone (given up after the bind,
  T-629), `MemoryHigh=384M` and `MemoryMax=640M` for a host of 1 GB, and each
  file of `--token-secret` and `--derp-keys-token` a credential of systemd
  (`LoadCredential=`), whose path the role reads in `PODSSH_TOKEN_SECRET_*`
  and `PODSSH_DERP_KEYS_TOKEN`, else as the credential of its name in
  `$CREDENTIALS_DIRECTORY` (`token-forward`, `token-iroh`,
  `derp-keys-token`), as a systemd older than 250 drops an `Environment=`
  with `%d`: the unit names no secret. `--resume-budget`
  low (32 MiB, 8 sessions) keeps the resumable layer within that memory.

The contract of the default relay, as its live suite reads a middleware
(T-1137): a token in `?token=` and in the path form `/t/<token>/connect/...`
(T-1136); a GET of `/connect/...` with no upgrade checks the target, the
token, the policy and the route before its `426` (`127.1`, digits and dots
that are no IPv4 address of four parts, is a bad target, `400`; a GET with
no upgrade asks no resolver, so a name that does not resolve gets its `426`,
T-1140); a bad target by its form is `400` before any resolver, as the
default relay answers it: an address that is not public and in no range of
`--routes`, a name of an internal suffix (`.internal`, `.local`,
`.localhost`, `.lan`, `.home.arpa`, `.intranet`, `.corp`, `.private`, where
the owner lists no range), port 25; what a resolver found for a name keeps
GitHub #126's one answer, `403`; `[v6]:PORT` and `HOST:PORT` in one segment;
`GET /v1/mint` is `405`; `POST /v1/pair` takes `{}` or nothing where anyone
mints; a node's `close {id}` comes back to it (T-1140); an IPv4
address with `?family=6` on a host of no IPv6 route is the `502` of an IPv6
target; a client frame past `max_frame_bytes` (262144) gets `1009 frame
larger than 262144 bytes` up to four times that size, and past it `pod-ws`'s
`1002` until that crate says `1009` (COORD-169); `/relays.json` has the
default relay's `auth` object. A refused node key of DERP is said once in ten
minutes, with the count of the refusals between.

Its third list (T-1143): in brackets, or with a colon, a target is an IPv6
literal with no zone, else a bad target (`[not-an-ip]`, `[fe80::1%eth0]`,
`1::2::3`); a name is of letters, digits, dots and hyphens; a host that
starts `0x` is an IPv4 address of four parts in its plain form, as one of
digits and dots is (`0x7f.0.0.1`, `2130706433`, `0177.0.0.1` are `400`);
`POST /v1/pair` past 1 KiB where anyone mints (4 KiB where a key's proof
comes in it) is `413` before it is read. Over HTTP/2 a refusal of an
extended CONNECT whose client sent `Sec-WebSocket-Key`, as undici does, is
`RST_STREAM(CANCEL)` before any header: undici before 8.12.0 (Node 26.7)
drops a status other than 200 there and settles nothing after it, so its
socket waited until its own timeout; a client of RFC 8441 sends no key and
keeps the status and its words.

The client's side: `podssh ts --ts-relay` takes several relays and tries the
middlewares of the default relay first (T-1134); the pool's order of a
preferred middleware and the iroh road's tokens wait for PodUtils/podcrates
(T-1135).

## A relay that sleeps between frames (T-712)

A relay that runs as a Durable Object with WebSocket hibernation sleeps
while its sockets are quiet; its runtime answers a WebSocket Ping without
waking it. podssh pings each 10 s on each road, which keeps such a relay
from its sleep. Beside the contract, a relay offers a slower pace, as
podssh's extension:

```json
"liveness": {"pingMs": 60000, "frame": "ws-ping"}
```

- **Where.** A member of the node's `hello`, a member of the operator's
  `ready`, and `forward.liveness` of `/relays.json` for the forward road,
  read where the client reads the offer of the resumable layer (T-173),
  never by a read of its own.
- **What a client does.** It sends WebSocket Ping frames at that pace, and
  no text or data frame of its own while its socket is idle; it allows 3
  silent checks in a row, as at its own pace. A relay of the contract
  states nothing, and the client keeps 10 s.
- **A hint, read by one rule** (T-633, [reverse.md](reverse.md), "A member
  that an answer leaves out"): `frame` must be `"ws-ping"`, the one kind;
  `pingMs` a whole number of milliseconds from 30000 to 60000. Above
  60000, the client takes 60000, as its forward road's idle read limit is
  90 s; under 30000, or a member of a wrong type, and it keeps 10 s. A
  member that it did not take as it stood is said once for the process.
- **Who reads it.** `crates/podssh-relay/src/liveness.rs` reads the member;
  the forward road of `podssh ssh` takes a pace by
  `relay_stream::spawn_paced`. The node's and the operator's sockets are
  `pod-relay`'s of PodUtils/podcrates, which reads the offer in its port
  (its T-111); until then they ping each 10 s. The relay role of podssh
  offers none: it pings each reverse socket each 20 s itself, so no
  socket of it sleeps.

The test vectors, a member as a relay writes it and the pace that a client
takes (`liveness::VECTORS`):

| Member | Pace |
| --- | --- |
| `{"pingMs":60000,"frame":"ws-ping"}` | 60 s |
| `{"pingMs":30000,"frame":"ws-ping"}` | 30 s |
| `{"pingMs":45000,"frame":"ws-ping","later":1}` | 45 s |
| `{"pingMs":120000,"frame":"ws-ping"}` | 60 s, said |
| `{"pingMs":29999,"frame":"ws-ping"}` | 10 s, said |
| `{"pingMs":"60000","frame":"ws-ping"}` | 10 s, said |
| `{"pingMs":60000.5,"frame":"ws-ping"}` | 10 s, said |
| `{"pingMs":-60000,"frame":"ws-ping"}` | 10 s, said |
| `{"pingMs":60000,"frame":"text"}` | 10 s, said |
| `{"pingMs":60000}` | 10 s, said |
| `60000` | 10 s, said |
| `null`, or no member | 10 s |

The tests: the unit tests of `liveness.rs`, the forward road's
(`relay_stream_pace_tests.rs` of `podssh-ssh`: an idle session pings a
relay that offered 60 s once in a minute, and else six times, with no frame
else), and `crates/podssh-relay/tests/liveness_offer.rs` for an idle node
and an idle operator's leg, whose tests of an offer wait for the port.

## The relay since `2026-10-03-r2`

Read on 2026-12-25 from the documents of the relay at `2026-12-25-r1`; no
session was made, so each limit here is what the relay says, not a measure.

- **No cap of a session's bytes.** `/relays.json` gives 9007199254740991
  (2^53 - 1) as `max_session_bytes`, and as `max_reverse_session_bytes`, which
  is new. podssh keeps its own budget of 60 MiB at the default relay until a
  session past 64 MiB is measured there.
- **Larger queues.** The reverse road closes the slowest operator's session
  past `reverse_queue_bytes` (8 MiB), not the node, where the limit was 1 MiB.
  The forward road stops its reads of the target above 4 MiB queued for the
  client.
- **Frames of a session that closed** within the last 30 s are dropped, where
  each closed the node with `1003 unknown session id`.
- **Relay middlewares.** A VPS that runs podssh's relay role stands in the
  pool: before the Worker's hosts when it is near, after them when it is slow.
  One secret signs the tokens of both.
- **Refusals before the upgrade.** An IPv6 target gets `502`, where the relay
  took it and stayed silent. Port 25 is refused on every road. `/v1/pair` can
  answer `409` for a name that is taken: ask again.
- The document holds the last probe of each middleware, so two reads of one
  version differ in that line. The pin's SHA-256 is that of the copy.

Read on 2027-01-01 from the same documents at `2027-01-02-r2`, which the main relay
serves since 2027-01-01 21:00Z and its regional hosts from 2027-01-02 on:

- **Longer times.** A session may last 7 days and be quiet for 24 h; the relay
  waits 30 s for a target, and 60 s for a node's `ready`. After a client's Close
  it reads the target until that one closes or is silent for 24 h, where the
  client sent a byte. podssh keeps its own times, which are shorter: its
  keepalives find a line that died, and it takes a published limit only where
  it is the smaller one.
- **The split HTTP road** ends a session after 10 min with no request and after
  12 h in all, and holds 512 sessions, 128 for one address; the next gets `429`.
- **A node takes its name back** with `?replace=1`, once in 5 s. A `409` names
  the age of the socket that holds the name in `X-Relay-Node-Age`.
- **A pair's node renews it** with its own token at `POST /v1/renew/<name>`.
- **A pair's place**: `location_hint` in the body of `/v1/pair`, one of nine.
- **`?taken=frame`** gives a client the bytes that the target took, in text
  frames; a client that does not ask gets none.
- **New closes**: `1001 node replaced`, `1008 not a member of the net`, `1000
  client gone, target idle for 15s`, `1013 target write stalled`.
