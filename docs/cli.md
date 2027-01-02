# Command line

`podssh man` is the reference for each command, argument, flag, `-o`
keyword, variable, file and exit code. The binary makes it from its own
tables, so it describes that binary and no other version. This page gives
the rules behind those tables, for people and agents who change them.

`podssh ssh` takes the command line of OpenSSH, so it can replace `ssh` in
scripts. The facts about OpenSSH on this page were measured with OpenSSH
10.3p1 and `ssh -G`, unless a line gives another source.

## The manual

- **The tables.** The flags of each command are in
  `crates/podssh-cli/src/flags.rs`, their arguments in `src/positionals.rs`,
  the `-o` keywords in `src/ssh/keywords.rs`, and the variables, files, relay
  facts, exit codes, notes and examples in `src/man/`. `--help` and
  `podssh man` read the same tables.
- **Change the table with the code, in the same commit.** The tests fail
  when the manual and the code disagree: a variable that the code reads and
  the manual does not name (or the reverse), a default that `resolve` does
  not use, an `-o` keyword that the parser handles differently, an example
  that the parser refuses, or a note that names a flag that is gone.
- **One model, the writers of `pod-manual`.** podssh fills the model of
  `pod-manual` (PodUtils/podcrates) from these tables
  (`crates/podssh-cli/src/man/pod_model.rs`), and each form is the crate's
  writer over it: the text, the man page, the JSON and `--help`. So no two
  forms can differ, and the tests run the crate's checks on the model.
- **Text first.** `podssh man` writes plain text, so it needs no `man`,
  groff or pager. On a terminal it pages: `PAGER`, else `less` when `PATH`
  has it and `TERM` names a terminal (not on Windows), else its own pager.
  A `PAGER` that cannot start gets one line on stderr, and the text follows with no pager.
  `--no-pager` writes to stdout; with no terminal there is no pager. The
  page is SYNOPSIS (with the commands by purpose and the options before a
  command), DESCRIPTION, COMMANDS (a section `podssh COMMAND` each), the
  topics, ENVIRONMENT, FILES, EXIT STATUS, EXAMPLES and SEE ALSO.
- **`--help` is the section.** `podssh COMMAND --help` prints the section of
  the command in the manual: its notes, usage, arguments, options (a term on
  a line of its own, then its sentence), the `-o` keywords for `ssh`, and
  its examples. A flag's sentence ends with what its kind adds: "Accepted
  and ignored.", "Refused. Use X.", or "Not in this release.".
- **Roff second.** `podssh man --roff` writes a man(7) page with standard
  macros only. A macro defined in the page is read differently by different
  renderers: an `Fl` macro with `\$*` printed blank flag names under groff
  and mandoc. The gate renders the page with both
  (`scripts/interop-man.sh`).
- **Data third.** `podssh man --json` writes the model as one JSON object
  for a program (GitHub #10), `schema` 1, which `pod_manual::json::read`
  reads back: `commands` (each with its `path`, `aliases`, `usage`, `args`,
  `flags` and `availability` when a build may lack it; each flag with its
  `kind`: `wired`, `ignored`, `refused` with `instead`, or
  `not-in-release` with its `code`), `topics` (the `-o` keywords are the
  topic `keywords`, which `ssh`'s `topics` names), and `facts`
  (`variables`, `exits`, `files`). It keeps what the text drops.
  `--json SECTION` gives one command (with its topics), the table of
  `environment`, `files` or `exit-status`, or a topic's blocks;
  `--json --roff` is refused (exit 64).
- **No setting of the host.** The manual is the same bytes in each
  environment. It never shows a token or a credential.
- **A command that does not work says so.** The list of commands marks a
  command that is not implemented, or not in this build. A command behind
  a cargo feature (`ts`) says so in each build, with the code that a build
  without it gives (70). In a build without it, its section and its
  `--help` show no option but `--help`: the options of a command that does
  nothing cannot be used.

## Options of `podssh ssh`

- **`-P` has a different meaning for each command.** For `ssh`, `-P` is a
  tag: `ssh -G -P mytag x` prints `tag mytag`, and `-P2222` keeps port 22
  and sets the tag 2222. For `scp` and `sftp`, `-P` is the port. Thus
  `podssh ssh -P TAG` sets the tag that `Match tagged` reads (T-045), and a
  tag that is a number gets a note on stderr that `-p` is the port. For
  `cp`, `mv`, `scp` and `sftp`, `-P` is the port.
- **No option is dropped silently.** An unknown flag is an error that names
  the nearest real flag, when one is within three edits, else the command's
  `--help` (exit 64, T-868). Its last line speaks of `-o` only when the
  command line gave one. A known flag with no value names the flag,
  in both spellings, and the value that it needs (exit 64). A dropped option
  can disable a security check without a message. OpenSSH exits 255 with
  `Bad configuration option` for an unknown `-o` keyword, before it connects.
  `podssh --help COMMAND` and `podssh help COMMAND` print the help of
  COMMAND; each other word after `--help`, `help` or `--version` is refused
  (exit 64).
- **The keywords of a restriction apply** (T-505, Q71). `Ciphers`, `MACs`,
  `KexAlgorithms`, `HostKeyAlgorithms`, `PubkeyAcceptedAlgorithms` (and its
  old name `PubkeyAcceptedKeyTypes`) and `CASignatureAlgorithms` filter what
  podssh offers, read as OpenSSH 10.3p1's `kex_assemble_names`
  (`kex-names.c`) reads them: a list replaces podssh's own, one that starts
  with `+` adds to it, with `-` takes from it (a pattern of `*` and `?`
  too, and `!` there), and with `^` puts its names first. A name that
  podssh does not speak (`3des-cbc`, `umac-64@openssh.com`,
  `mlkem1024nistp384-sha384`) is left out, and `-v` says so, as
  OpenSSH filters a list by what it speaks; a list that leaves nothing is
  refused before anything connects, with what podssh speaks: 64 for `-o`,
  78 for a line of a file, whose refusal names `-o KEYWORD=LIST`, which goes
  past it. The first value of each keyword holds, on the command line or in
  a file, and a later one is not read. The lists of the command line hold
  for each hop of `-J` too. The host key algorithms that `known_hosts`
  records for the host go first within the list, also for a list that
  replaces podssh's own or one with `^`, where OpenSSH keeps the list's
  order: a key that podssh knows is never passed over for one that it does
  not (Decision of T-505). A certificate's name is asked for only of a host
  that a `@cert-authority` line names (T-027). `RequiredRSASize` is the
  least RSA key: a smaller key of the user (a file's, or an agent's) is not
  offered, and `-v` says why, and a smaller host key, or RSA key of the CA
  of a host certificate, ends the connection with 255 before any question;
  under 1024 it changes nothing, as in OpenSSH. `CASignatureAlgorithms`
  holds for a certificate of a CA that a `@cert-authority` line names for
  the host: another is checked as its plain key, as OpenSSH falls back.
  `-G` prints each list as podssh will offer it (`ciphers`, `macs`,
  `kexalgorithms`, `hostkeyalgorithms`, `pubkeyacceptedalgorithms`,
  `casignaturealgorithms`) and `requiredrsasize`, in OpenSSH's places;
  podssh's own lists are russh's, and differ from OpenSSH's on purpose.
  `-c` and `-m` are refused, and name `-o Ciphers=LIST` and `-o MACs=LIST`.
- **The other keywords of a restriction are said** (T-505). `BindAddress`,
  `BindInterface`, `ChannelTimeout`, `IPQoS`, `RekeyLimit`, `SecurityKeyProvider`, `TCPKeepAlive`, `Tunnel`,
  `TunnelDevice`, `UpdateHostKeys`, `VerifyHostKeyDNS` and `WarnWeakCrypto`
  are accepted and not applied; a value that the user gave, with `-o` or in
  a file of the user's (`-F`, `PODSSH_SSH_CONFIG`, `~/.ssh/config` and what
  they include), gets one line at the default level, once for each keyword
  and run: `VerifyHostKeyDNS yes (/home/u/.ssh/config:4) is not applied:
  podssh checks host keys against known_hosts alone`. A line of the
  system's file gets it at `-v` alone, as a distribution writes that file
  for each program, and `-q` shows none. The keywords that change nothing
  that podssh does (`HashKnownHosts`, the GSSAPI ones and the others of the
  manual) get a note at `-v` that names their place:
  `/etc/ssh/ssh_config:22: HashKnownHosts has no effect in podssh`, or `-o
  HashKnownHosts has no effect in podssh`. The manual's section of `ssh`
  lists the three kinds apart.
- **Destinations.** `node://[user@]NAME` is the node of the pair under the
  label NAME (T-084), reached through the relay, with its host key recorded
  under `node://NAME`, which no DNS name can be; `node:22` is still the host
  `node` on port 22. A node has no port, and `-J`, `-W` and `--direct` do
  not go with it as the destination (exit 64). `-J node://[user@]NAME` makes
  the node the first hop of a chain (T-724): its roads reach its TARGET, an
  sshd, whose key is checked under `node://NAME`; each later hop is inside
  that connection, and a node as a later hop is refused (64). `podssh mcp`
  takes a node as a destination, which only an `--allow-host` pattern that
  starts with `node://` lets in. To a node, podssh sends nothing until the
  node's first bytes, 30 s at most: a node that offers the resumable layer
  greets with its first record, and `-v` says whether it did (T-151,
  `docs/design.md` section 5). With the layer, a lost link to the relay is
  replaced by a new one for as long as the node keeps the session (10
  minutes, or the node's `--resume-deadline`), and the SSH session goes on
  where it was, with one line on stderr for each loss and each resume
  (T-153). A resume tries the session's own roads first, and the last
  fallbacks of the pair once none answered for 12 s; one line says that the
  session goes on over such a fallback, and one that it is back
  ([reverse.md](reverse.md), "The transit road", T-1378). `--resume-deadline TIME` waits at most TIME, never longer than
  the node keeps the session; when the node forgot the session, as after a
  sleep of this host longer than its deadline, the line says so, with how
  long this side was away by the wall clock (T-306). `--no-resume` asks the
  node, in the layer's handshake (`once.v1`), to end the session with its
  link (T-612): a lost link ends the session, with a line, no spare link
  or move goes beside it, and the node forgets the session and its
  connection to TARGET as the link ends; `-v` says that the node took the
  ask, and a line that a node of an earlier podssh does not know it and
  keeps the session as before. A link that goes silent gets a spare link
  beside it once the node has not answered for three round trips of the
  link, 1 s to 3 s (T-663; a host that wakes from a sleep asks at once),
  and the spare resumes the session when it greets first: a new address
  costs seconds, not the 30 s after which a silent link is dead (T-305);
  `-v` says each spare link, `PODSSH_SPARE_LINKS=no` turns them off, and
  the iroh road opens none, as its QUIC moves the session by itself.
  `-J a,b` makes a chain of hops; `-J a -J b` is an error. Each hop checks
  its own host key, filed under its own name: `host`, or `[host]:port` off
  port 22 (T-030). `HostKeyAlias` names the destination's key alone, as it
  is and with no port, as OpenSSH files it. Each hop reads the blocks of
  `ssh_config` for its own name, as OpenSSH's jump host does, and logs in as
  its own `user@`, its `User`, else the local user (T-290; see
  `ssh_config`). The settings of host keys, authentication, keys and time
  of `-o` and `-i` hold for each hop too; OpenSSH applies its command line
  to the destination only (its jump process gets `-l`, `-p`, `-J`, `-F` and
  `-v`).
  Each later hop is reached on a `direct-tcpip` channel of the hop before
  it, whose open has that hop's `ConnectTimeout` (T-462, GitHub #86): a hop
  that never answers it gives "the hop HOP did not answer the open of a
  channel to DEST:PORT within N s". A channel that opened, and on which no
  byte of an SSH server came, names the hop, never a handshake of the
  destination: "the hop HOP opened its channel to DEST:PORT, and no byte
  came on it within N s: no SSH server answered behind the hop", or "and it
  closed before any byte came". `-v` says the open, and each 10 s while
  nothing came; a refusal keeps the hop's words.
  `ssh host:2222` connects to a host named `host:2222` on port 22. The port
  form of OpenSSH is `ssh://user@host:2222`. podssh also accepts `host:PORT`,
  because its own "did you mean" message gives that form. A host name cannot
  contain `:`. An IPv6 address needs brackets only before a port:
  `user@2001:db8::1` is port 22, and podssh reads the port of
  `user@[2001:db8::1]:2222` as it reads `host:PORT` (OpenSSH reads a port
  there only in the `ssh://` form). `-4` or `-6` with an address of the
  other family is refused. `podssh proxy` takes the bare address that
  OpenSSH gives for `%h`. A host that starts with `-` is refused (exit 64),
  also as `-o HostName=`, as OpenSSH refuses it. podssh reads options before
  and after the destination, as OpenSSH does, so a script that passes a host
  that it did not write puts `--` before it: `podssh ssh -- "$HOST" COMMAND`,
  `podssh proxy -- "$HOST" PORT`.
  Each host that is dialed (the destination after `HostName`, each hop of
  `-J`) is checked before anything connects, on each road, by the relay's
  rule (T-503): letters, digits, `.`, `-` and `_`, not first a `-` or a
  `.`, at most 253 characters, or an IPv4 or IPv6 address; else exit 64,
  with `--direct` too, so that no `$`, `!`, blank or `/` reaches a proxy or
  a resolver. A name beyond ASCII goes in its ASCII form (`xn--...`): a
  proxy takes a `CONNECT` in ASCII, and podssh has no IDNA of its own. An
  IPv6 address with a zone (`fe80::1%eth0`) is taken where this host dials
  it (`--direct`) or a jump host does, and refused through the relay.
  OpenSSH's own list is shorter (it takes `!`, `/` and each byte above
  127).
- `-N` alone is valid. `-W HOST:PORT` is a stdio forward: no session, and
  exit when the forward fails. `-W` takes `HOST:PORT`, `[ADDR]:PORT`, or
  `/PATH`, a Unix socket on the server (T-040), which the server opens as
  `direct-streamlocal@openssh.com`, as OpenSSH's `-W /PATH` does; through a
  control master too. A value with no port is refused, as OpenSSH refuses
  it, and so is a relative path (exit 64); a server that refuses the socket
  (`AllowStreamLocalForwarding no`) gives its reason, and 255. In Git Bash,
  `MSYS_NO_PATHCONV=1` keeps a path as it is typed. A `-J` hop keeps its own
  reading, where a host alone is port 22. `-V` prints the version and does
  not connect.
- **`cf://[user@]HOST` is a service that `cloudflared` publishes (T-264).**
  HOST is the DNS name of a tunnel's `ssh://` or `tcp://` rule. podssh opens
  the WebSocket to `wss://HOST/` that `cloudflared access tcp` opens, with
  its upgrade, through `HTTPS_PROXY` when one is set: no relay, and no
  program of Cloudflare's. A name behind Cloudflare Access needs a service
  token, `PODSSH_CF_ACCESS_CLIENT_ID` and `PODSSH_CF_ACCESS_CLIENT_SECRET`
  (both or neither; each also from the file of its `_FILE` variable or of
  the settings keywords `AccessClientIdFile` and `AccessClientSecretFile`,
  T-718), or a token that `cloudflared access token
  -app=https://HOST` made where its login runs, in `PODSSH_CF_ACCESS_TOKEN`
  or the file of `PODSSH_CF_ACCESS_TOKEN_FILE`; each goes in its header,
  never in a URL, and a bad one exits 78 (255 for `ssh`) naming the
  variable, never the value. A refusal of Access (a redirect to its login
  page, 401 or 403) names those variables and exits 77, another refusal 69.
  The host key is recorded under HOST. A tunnel has no port here; `-J`,
  `-4`, `-6`, `HostName` and `--direct` are refused (64). `-J cf://HOST`
  makes a tunnel the first hop of a chain (T-347): the run's road reaches the
  tunnel, and the hops after it, and the destination with its own port, run
  in its `direct-tcpip` channels, so a jump host whose sshd a tunnel publishes
  (`cloudflared` or `podssh node --quick-tunnel`) reaches the rest. A
  tunnel after the first hop is refused (64): a hop inside an SSH channel has
  no road to Cloudflare's edge. `podssh proxy
  cf://HOST` is the same pipe, with no PORT and no relay flag. Each message
  up is at most 16 KiB, as the origin cuts a longer one; podssh sends no
  Ping, as the origin answers one outside the lock of its writes; and the
  end of the stream, with no Close, is the end of the session.
  A podssh node behind HOST (`podssh node --quick-tunnel`, T-300) sends the
  resumable layer's `GREETING` first, where cloudflared's SSH service
  speaks SSH first: the session then runs in the layer, with the
  end-to-end channel above it, and a new WebSocket to HOST carries it after
  each lost one, as on `node://`. The node's key is the one of
  `--node-key` (the key that the node prints as it starts), else it is
  pinned under `cf://HOST` at its first sight: a quick tunnel's name lives
  one run of its node, so the pin guards that run's later sessions, and
  `--node-key` the first. `--client-key` applies as on `node://`, and no
  key of this client is made before the far end greets as a node;
  `--node-key` with a far end that greets with no layer is refused (255;
  77 for a copy), and `--no-e2e` with `cf://` (64), as a quick tunnel's
  node always runs the channel. SSH's keepalives are off there unless
  `ServerAliveInterval` is given, as the layer's heartbeat finds a dead
  link, and the run waits up to 5 s after SSH for the layer's `CLOSE`.
  `podssh proxy cf://HOST` carries the bytes as they are, so OpenSSH's
  `ProxyCommand` reaches cloudflared's services only.
- **`iap://[user@]PROJECT/ZONE/INSTANCE[:PORT]` is a port of a VM of GCP,
  through its Identity-Aware Proxy for TCP (T-351).** podssh opens the
  WebSocket that `gcloud compute start-iap-tunnel` opens, to
  `wss://tunnel.cloudproxy.app/v4/connect` through `HTTPS_PROXY` when one is
  set, with the upgrade that gcloud 570.0.0's own client sent to a stand-in
  on the loopback: the target in the query, `Origin: bot:iap-tunneler`, the
  subprotocol `relay.tunnel.cloudproxy.app`, and the token in
  `Authorization`, never in the URL. The token comes from the file of
  `PODSSH_IAP_TOKEN_FILE`, else of `GOOGLE_APPLICATION_CREDENTIALS`, refused
  when another user may read it, as a pair file is: a token of `gcloud auth
  print-access-token`, read again for each link; the JSON key of a service
  account, whose token podssh asks `oauth2.googleapis.com` for, through the
  same proxy, with a JWT that it signs RS256 through aws-lc-rs; or the
  credentials of `gcloud auth application-default login`. IAP's messages
  carry the stream: data of 16 KiB at most, acknowledged as gcloud and IAP
  Desktop acknowledge it. A lost link is taken up on a new one at the bytes
  that each side had (`/v4/reconnect` with the session's id), with a new
  token, three times at most, and what IAP had not taken goes again; a line
  tells of each. podssh waits 20 s for IAP's connect success, and a failure
  names its step: the token (78), the upgrade (401 or 403: 77, naming the
  role `roles/iap.tunnelResourceAccessor`), the account (close 4033: 77),
  the VM's port (close 4003: 69, naming the firewall's range
  35.235.240.0/20), or the VM (close 4047: 69). The host key is recorded
  under `iap://PROJECT/ZONE/INSTANCE`; the blocks of `ssh_config` are those
  of INSTANCE. `-p` and `Port` give the port; `--direct`, `-4`, `-6`,
  `HostName` and a `-J` hop before it are refused (64). `-J iap://...` makes
  the VM the first hop of a chain, as `-J cf://HOST` does. `podssh proxy
  iap://PROJECT/ZONE/INSTANCE:PORT` is the same pipe, with no PORT word, no
  user and no relay flag; the end of its input ends the session once its
  bytes went, as gcloud ends it, as IAP has no half-close. IAP "isn't
  intended for bulk transfer of data", and ends a session after an hour
  with no traffic (Google's documents).
- **`eice://[user@]ENDPOINT/ADDRESS[:PORT]` is a port of an EC2 instance,
  through an EC2 Instance Connect Endpoint (T-351).** ENDPOINT is the
  endpoint's DNS name, as `aws ec2 describe-instance-connect-endpoints`
  gives it, and ADDRESS the instance's private address, an IPv6 one in
  brackets: podssh makes no call to EC2's API. It opens the WebSocket that
  `aws ec2-instance-connect open-tunnel` opens, to `wss://ENDPOINT/openTunnel`
  through `HTTPS_PROXY` when one is set, its URL presigned with SigV4 for
  60 s as aws-cli's own signer presigns it, once TLS is up, for that one
  connection. The URL carries the credential (the key's id, the signature,
  and a temporary key's token): the one exception to "credentials never in
  URLs", by the operator's ruling Q51. podssh keeps it in memory that is
  wiped, never prints or logs it, and takes each part of it, and of the
  credential, out of an answer that quotes it. The credential comes from
  the file of `PODSSH_EICE_CREDENTIALS_FILE`, else of
  `AWS_SHARED_CREDENTIALS_FILE`, else `~/.aws/credentials`, each refused when
  another user may read it: the JSON that `aws configure export-credentials`
  writes in its process format, or a shared credentials file, its profile
  that of `AWS_PROFILE`, else `default`. The stream goes in binary messages
  as they are. A tunnel lasts an hour at most, or
  `PODSSH_EICE_MAX_TUNNEL_DURATION` (1 to 3600 s, sent as
  `maxTunnelDuration`, which an IAM policy may require), and an endpoint
  takes 20 at once; `podssh cp` goes on in a new tunnel a twelfth of the
  duration before its end, 30 s at least, as it does before the relay's
  limits. A refusal (401 or 403) exits 77, naming
  `ec2-instance-connect:OpenTunnel` and this host's clock, as a presigned URL
  is checked against AWS's. The host key is recorded under
  `eice://ID/ADDRESS`, ID the endpoint's; the flags, `-J` and `podssh proxy`
  go as with `iap://`.
- **`warp://[user@]HOST[:PORT]` is a port of any host inside WARP's tunnel
  (T-352), in a build with the feature `warp`.** Cloudflare's own network
  reaches HOST, with no relay and no account: the road that usque speaks
  over HTTP/2, `pod-warp` of podcrates (`crates/podssh-warp/src/lib.rs`). podssh dials Cloudflare's endpoint
  162.159.198.2:443, else the other door of the device's record, or `PODSSH_WARP_ENDPOINT`,
  through `HTTPS_PROXY` when
  one is set, by its address, as the names of MASQUE have no A record; TLS
  1.3 with ALPN `h2`, the name `consumer-masque.cloudflareclient.com`, the
  device's self-signed certificate, and the endpoint's key pinned, as no
  public root signs it; one CONNECT of HTTP/2 with `cf-connect-proto:
  cf-connect-ip`, whose bodies carry IP packets in capsules of type 0; and
  TCP inside on smoltcp, in this process, with no TUN device. HOST's name is
  asked of 1.1.1.1 inside the tunnel, over TCP, else of podssh's own
  resolver. The first run registers a device with WARP's API
  (`api.cloudflareclient.com`, else `api.devices.cloudflare.com`, through the
  proxy, with the headers of "WARP for Android" that the open clients send;
  T-562) once `PODSSH_WARP_ACCEPT_TERMS=yes`
  accepts Cloudflare's Terms, and keeps its record, its token and its key in
  the cache (`warp-device.json`, mode 0600); with no record and no
  acceptance, the run refuses (78), naming the Terms. A team's token of a
  Cloudflare One organization, in the private file of
  `PODSSH_WARP_TEAM_TOKEN_FILE`, enrols the device there. Each request to
  the API goes by its routes in turn: `PODSSH_WARP_API=https://HOST[:PORT]`
  first when it is set, then the route that answered for the device before
  (its record keeps it), then the API's two names; a route that is not
  reached gives way to the next, an answer, a refusal too, is the API's, and
  the enrolment goes by the route that registered the device. The failure
  names each route and why. A proxy that
  refuses the CONNECT to the address, or cuts the TLS after it, is named,
  with `podssh doctor`'s line `egress takes` for the case (69). A certificate
  of another key than the pinned one sends podssh to WARP's API for the
  device's record again (`GET /reg/ID` with its token, through the proxy,
  T-399): a new key that the API gives is kept in the record and tried, and
  once more a second later, as WARP's front door showed a new device another
  key than its record's (cfrs #32); a key that the API never gave is never
  taken. Else the certificate is a proxy's that re-terminates TLS: it is
  named by its issuer (69), and the road is not tried again with it in the
  run. Once the tunnel opens, the probe proves that it carries a packet
  (T-560): one TCP connection inside it to `1.1.1.1:443` (IPv6's resolver
  for a device of IPv6 alone), within 3 s, tried twice 700 ms apart; a
  SYN-ACK or a reset that comes back through the tunnel is its answer. A
  front door that took TLS and HTTP/2 and relays nothing is said in one line
  of the road, "the tunnel opened and carried nothing" (69), not left to each
  stream's timeout, and it is not remembered for the run as a proxy is.
  `PODSSH_WARP_PROBE=no` skips the probe, for a host where that target is
  filtered inside WARP, and `-v` says that the tunnel is taken unproven.
  Each endpoint of the device goes in turn (T-561), one at a time and never
  in a race: the one that last opened, the record's endpoint of HTTP/2
  (162.159.198.2:443), then the peers that WARP's API gave at the
  registration (each `endpoint.v4`, then `.v6`, on port 443), each once; the
  dial of each but the last within 3 s. An endpoint that the way out does
  not reach, whose TLS or HTTP/2 fails, or whose tunnel carries nothing
  gives way to the next; a device that the edge refuses, a proxy that
  re-terminates TLS and this host's part end the road, as each endpoint
  would give the same. The record keeps the endpoint that opened, tried
  first the next time, and forgets it when none opens; the failure of each
  names each endpoint and why. `PODSSH_WARP_ENDPOINT` is the run's one
  endpoint, tried alone, and changes no record. A
  key that the edge does not know exits 77. The host key is recorded
  under `warp://HOST`; `-p` and `Port` give the port; `--direct`, `-4`, `-6`,
  `HostName` and a `-J` hop before it are refused (64), and `-J warp://HOST`
  makes HOST the first hop of a chain. `podssh proxy warp://HOST:PORT` is
  the same pipe. In a build without the feature, a `warp://` destination
  exits 70 before anything connects.
- **`tor://[user@]HOST[:PORT]` is a port of any host through the Tor
  network (T-353), in a build with the feature `tor`.** Arti runs in this
  process (`crates/podssh-tor/src/client.rs`), with no relay, no account and
  no program besides. Each of its connections to a Tor relay is podssh's own
  dial (`crates/podssh-tor/src/runtime.rs`): through `HTTPS_PROXY` when one
  is set, to the relay's address and port, and Arti listens on nothing.
  Through a proxy, Arti takes as first hops only the relays on port 443, or
  on the ports of `PODSSH_TOR_PORTS` (a list, or `any`; any port with no
  proxy), as a cage allows only a few. An exit resolves HOST and connects to
  it; an exit's policy, or the host, may refuse Tor. The first run fetches
  Tor's directory, which can take a minute; Arti keeps it and its guards in
  the cache's `tor/` (mode 0700), and later runs start sooner. Arti's TLS is
  podssh-ws's own rustls provider, installed as the process's, and its only
  C is SQLite, of its state. The host key is recorded under `tor://HOST`;
  `-p` and `Port` give the port; `--direct`, `-4`, `-6` and `HostName` are
  refused (64), and `-J tor://HOST` makes HOST the first hop of a chain.
  `podssh proxy tor://HOST:PORT` is the same pipe. In a build without the
  feature, a `tor://` destination exits 70 before anything connects. Tor's
  own TLS fails through a proxy that re-terminates TLS, or that allows few
  ports; bridges pass both (T-385). `PODSSH_TOR_BRIDGES` names a file of
  bridge lines, as Tor gives them out (with or without `Bridge `); Arti's
  first hops are then those bridges alone, and `PODSSH_TOR_PORTS` does not
  hold. A line is a plain bridge, or one of meek_lite or WebTunnel, which
  podssh speaks itself, in this process (`crates/podssh-ws/src/meek.rs`,
  `crates/podssh-ws/src/webtunnel.rs`): Arti dials each transport as a
  SOCKS5 proxy at a sentinel address, which podssh's TCP provider answers
  with a pipe in memory (`crates/podssh-tor/src/transport.rs`), so nothing
  listens and no program starts. meek_lite sends Tor's bytes in POSTs to
  its `url=`, its TLS to `front=` with the front's name and `Host` the
  URL's host; WebTunnel upgrades at its secret path, then carries raw
  bytes. Each connects through the proxy, its TLS checked with podssh's
  trust; WebTunnel's `cert=` is a second check after that one, never in its
  place. Arti asks each line for the bridge's fingerprint, so a line with
  none is refused, Tor Browser's meek_lite line among them, and so is
  another transport (obfs4, snowflake), which would be another program.
- **`upterm://SESSION@HOST[:PORT]` is a session of upterm's host, as its
  guests reach it (T-495).** A WebSocket to the uptermd at HOST, port 443
  by default, through `HTTPS_PROXY` when one is set, its TLS checked with
  podssh's trust (`crates/podssh-ws/src/upterm.rs`): the upgrade of `/`
  with `Authorization: Basic` of `SESSION` (a bare ID gets a colon and no
  node; `ID:NODE`, the user that upterm 0.41 prints, goes as it is) and `Upterm-Client-Version:
  SSH-2.0-upterm-client-client`, as `upterm proxy wss://SESSION@HOST`
  sends them; then SSH inside it as the user SESSION, with the user's keys,
  which uptermd checks against the host's list. uptermd's host key is a
  certificate: `known_hosts` checks it under the `@cert-authority` line that
  upterm's README gives for its server, for `[HOST]:443`, as upterm's client
  keys it (the hop keeps that name, `crates/podssh-cli/src/ssh/jump.rs`). As
  the destination it is the session, the host's shared terminal; as the
  first hop of `-J` it carries the next hop in a `direct-tcpip` channel to
  the host's loopback, where `upterm host --allow-forwarding=loopback`
  lets it, so the host's own sshd checks the user end to end: `podssh ssh
  -J upterm://SESSION@HOST user@127.0.0.1`. A session that uptermd knows
  not: its Close 1011 after the upgrade, said with its reason (77); a
  missing header, its `400` and words. podssh names no uptermd: the
  community server is another party's service, which the user names
  (`docs/decisions.md`, pod-services). `upterm+ws://SESSION@127.0.0.1:PORT`
  is the same over `ws://`, to this host alone. `podssh proxy
  upterm://SESSION@HOST` is uptermd's SSH for OpenSSH's `ProxyCommand`, as
  `upterm proxy` gives it. No `podssh node` is an upterm host: it would need
  an SSH server in the node, and podssh's own nodes have roads on 443.
- **The direct road after the relay hosts** (T-363), as the road table of
  [design.md](design.md) gives it. When no relay host opened a session, and
  the user named no relay (`--relay-host`, `PODSSH_RELAY` or the settings
  file's `RelayHost`), podssh tries the direct road once: the dial of
  `--direct`, through `HTTPS_PROXY` when one is set, then the server's
  version line within 10 s, after any lines before it, by the roost's rule
  (T-702), whose bytes go to the SSH client first, of the
  family of `-4` or `-6` when one is given (below). One line says that the
  relay hosts failed, after how long, and that
  podssh tries HOST:PORT directly, and through which proxy, whose CONNECT
  then names the target, which the relay's does not. A proxy that takes the
  CONNECT and sends nothing is no road (T-317): the line names it. When both
  fail, the relay's lines come first, then one that names both roads with
  their times, and the exit is the relay's. With `-v`, the relay's lines
  come before the dial, and a line says that the direct road carried the
  session. `--direct` is the direct road alone, and a named relay is the
  relay alone: neither falls back. `PODSSH_DIRECT=no`, or `Direct no` in the
  settings file, turns the fallback off; another word is refused (78). The
  first hop of `-J`, and each command that reaches its server as `ssh` does
  (`cp`, `each`, `job`, `health`, `containers`, `ping`, `pipe ssh:`), do the
  same; `podssh proxy`, which has no direct road, does not. The direct road
  comes after the relay, never before it or beside it: where podssh is
  built for, a direct dial is dropped with no answer
  ([target-environment.md](target-environment.md)).
- **The direct road after a relay that reached no IPv6 host** (T-253). With
  `-4` or `-6` the direct road keeps the family: a name is resolved on this
  host, and its addresses of that family alone are dialed in turn, each
  through the proxy that the name takes, as an address; an address is of its
  own family. `--direct` with `-4`, `-6` or `AddressFamily` dials the same
  way (T-955). `podssh ssh` takes the direct road at once, in place of the try
  of the relay once more (T-025), when a relay host opened a session to an
  IPv6 target (an address, or `-6`) and closed it before any byte came: with
  `1011 target closed before sending anything`, as the default relay did for
  each IPv6 target ([relay.md](relay.md), "IPv6 targets"), or with the words
  of podssh's own relay role, `this relay's host has no IPv6 route out`. Its
  line says that the relay reached no IPv6 host, and when the direct road
  fails too, a note names the roads that carry IPv6: a relay of the user's
  on a host with IPv6 (`podssh relay serve`, then `--relay-host`), a node
  with IPv6 egress (`-J node://NAME`), or `warp://[ADDR]`, which podssh
  never tries unasked. With a relay named, or `PODSSH_DIRECT=no`, the run
  ends with that note, as before.
- **The cleartext road, the relay's last** (T-326, the operator's ruling
  Q45, GitHub #56). When each relay host failed, and the TLS of one failed
  on the way (a certificate that is not the relay's, as a proxy that
  intercepts TLS by its SNI or its certificate presents its own; a reset or
  a close in the handshake; or its bound), podssh tries that host once more
  with no TLS, on its own port, through `HTTPS_PROXY` as each road dials:
  the first host of each deployment alone, one at a time, 45 s each, before
  the direct road and the forwarders. It asks for a token of one session,
  `POST /v1/mint?once=1`, signed by the client's key where the relay asks
  (T-448), then upgrades with it, in cleartext. Each hop reads the target
  and that token, which lives minutes and which one upgrade spends; SSH
  inside stays end to end. No other token goes there (not
  `PODSSH_RELAY_TOKEN`, not the cache's), the token is never cached, and a
  relay whose answer does not say `"once": true`, with an end within 10
  minutes, gets no upgrade. One line says what goes, and one which host
  carries the session; `-v` says that the session runs in cleartext, and
  `doctor`'s line `forward` names it. Its failures are lines alone: the
  run's failure, its code and the forwarders' fallback stay the TLS road's.
  `podssh relay serve` serves the road ([relay.md](relay.md), "The
  cleartext road"); the default relay's edge serves TLS alone on 443 and
  refuses it. `ssh`, `proxy`, `pipe` and each command that reaches its
  server as `ssh` does take it, a named relay too. `PODSSH_CLEARTEXT=no`
  turns it off; another word is said in a line, and the road is not tried.
  `PODSSH_ECH=strict` turns it off too, whatever the variable says (T-1275).
- **The HTTP road after the relay hosts** (T-319, the operator's ruling
  Q44; [relay.md](relay.md), "The relay role's HTTP road"). When no relay
  host opened a session and the way to one of them refused the WebSocket
  upgrade (a page of the proxy's, or a `426` of a relay that got the request
  with its `Upgrade` taken off, as the probe of the Piping Server road tells
  the way's refusal from the relay's own word; a proxy's page is said as the
  way's, never as the relay's policy, with no HTML of it, T-1258; `ping`
  and `relay rank`'s probes say it alike, and a proxy's refusal of CONNECT
  keeps its status and its words in plain text, its page of markup said as
  a page of the proxy's, `podssh_ws::text::pages_said`, T-1274), `ssh`, each command that
  reaches its server as `ssh` does, and `proxy` carry the session to that
  host over plain HTTPS requests of HTTP/1.1, which `podssh relay serve`
  serves: the same token (minted once more when the role no longer takes a
  cached one), the target's checks and the limits of the WebSocket road. The
  split form comes first: the bytes up in numbered batches, one POST after
  another, and the bytes down from their offset on a second connection; when
  that connection gives no answer within 20 s, the serial form on the first
  connection, one POST after another, each answered with the bytes down.
  Each request goes again until an answer comes, so a proxy that loses an
  answer, or cuts one, loses no byte and doubles none. One line names the
  host and the road before it; `-v` names the form. It comes before the
  direct road and the forwarders, which a proxy that refuses the upgrade
  refuses too, or which send the target to another; when it fails, its line
  says why, the lines of the refused upgrade are said too, and they follow;
  where it carries the session, those lines are not said (T-1258). A relay with no such road (the default relay's
  deployment) is named as one. `PODSSH_HTTP_ROAD=no` turns it off, `split` or
  `serial` names one form, and another word is refused (78). A close of the
  road other than `1000` (a limit of the role, a target that failed) is said
  by `ssh` as by `proxy`, before SSH's own line: the leg that ended the
  session with its code and reason, then what may help. Its batches and its
  wait are sized by what `doctor --stream` last measured of the path to that
  host over TLS, a week at most (half the first body that did not pass, two
  thirds of a quiet end that the path made; `pod-relay`'s
  `Tuning::measured`), kept in the cache's `http-road-paths.json`
  (`crates/podssh-cli/src/http_road_path.rs`); `ssh -v` says so, and with no
  measurement the road's own sizes hold. `doctor`'s line `forward` names the
  road that carried its check: over a WebSocket, or over the HTTP road and
  its form, which `--json` gives in that line's `samples`
  (`crates/podssh-cli/src/doctor/road.rs`).
- **The WebSocket over HTTP/2, to a relay of the user's** (T-321, GitHub
  #51; RFC 8441; [relay.md](relay.md), "The relay role's HTTP/2"). To a
  relay host that the user named (`--relay-host`, `PODSSH_RELAY`,
  `RelayHost`), the sessions of one process are streams of one HTTP/2
  connection where the host offers extended CONNECT, as `podssh relay
  serve` does, so the hosts of `podssh each`, and each other session of the
  run to that host, pay no TCP and TLS past the first. podssh offers `h2`,
  then `http/1.1`, by ALPN, on a TLS configuration of this road alone (each
  other road offers none), sends a PING after HTTP/2's handshake and reads
  the server's SETTINGS before it, and only where they offer
  `SETTINGS_ENABLE_CONNECT_PROTOCOL` sends a `CONNECT` with `:protocol
  websocket`, the path, the name and the token of the upgrade, the token in a
  field that HPACK never indexes; a `200` opens the session, another status
  is the relay's refusal, as for the upgrade. A connection carries 16
  sessions at most, each with a window of 1 MiB in one of 16 MiB for the
  connection; another session opens another connection, and one with no
  session closes after 30 s. A lost connection is a lost link for each of
  its sessions at once. Where TLS chose `http/1.1`, the upgrade goes on that
  connection; where HTTP/2's SETTINGS offer no extended CONNECT, or HTTP/2
  did not carry the `CONNECT`, that connection closes first, the upgrade
  goes on a new one, and the run takes HTTP/1.1 to that host for 10
  minutes. `-v` names the road of each session ("the relay host H opened
  the session, over HTTP/2 (RFC 8441), on a connection that it shares").
  The default relay's edge chooses `h2` with no extended CONNECT (measured
  2026-10-30), so no session to it takes the road unless
  `PODSSH_H2=yes`; `PODSSH_H2=no` keeps each session on its own connection,
  and another word offers the road to none, which `doctor`'s line `http2`
  fails with. A caller's own TLS configuration (`Trust::caller`) is used as
  it is, with no ALPN, so it takes the upgrade alone.
- **QUIC to a relay role of the user's, raced with TCP** (T-667;
  [relay.md](relay.md), "The relay role's QUIC"). To a relay host that the
  user named whose `/relays.json` offered `forward.quic` (`podssh relay
  serve --quic yes`), kept with the offer of the resumable layer for a day,
  and with no proxy set for it, a session goes over QUIC first: the quick
  tunnel's probe of UDP to the host's first address of each family (300 ms
  at most), QUIC's handshake with the ALPN `podssh-relay/1` and the host's
  name checked as over TLS, then the upgrade on one stream, with the
  relay's refusals as over TCP. The TCP road starts 300 ms later, or at once
  where QUIC failed; the first session is kept and the other road closed,
  and the relay's refusal on either ends the race. A host whose UDP failed
  is not tried over QUIC again by the run for 10 minutes. `-v` names the
  road ("the relay host H opened the session, over QUIC").
  `PODSSH_QUIC=yes` races it to each relay host, at its offered port or its
  own; `no` to none; another word to none. A caller's own TLS configuration
  takes no QUIC, nor does `PODSSH_ECH=strict`: QUIC's hello is never sealed (T-1259).
- **Encrypted Client Hello, `auto` by default** (T-642, GitHub #140; the
  default since T-1173, GitHub #400). With `PODSSH_ECH` unset, `auto`, `yes`,
  or `ECH auto` or `ECH yes` in the settings file, each TLS
  connection that podssh opens by a name (the relay hosts, the mint, the
  HTTP/2 road, and each other HTTPS request of a run) seals the name inside
  the hello where the name's `HTTPS` record (RFC 9460) publishes a list in
  its `ech` parameter; the hello in the clear names the list's public name
  (`cloudflare-ech.com` in Cloudflare's lists). The record is read before
  the connection, from the resolvers of DNS over HTTPS in their order, by
  their JSON API or RFC 8484's wire form, through `HTTPS_PROXY` as each
  road dials (by the resolver's name first), 4 s at most (1.5 s under
  `auto`, whose bound holds even where a resolver does not keep to its
  deadline), and kept for its
  TTL (30 s at least, 300 s with none, a day at most); a name with no list,
  or whose read failed, goes plain and is asked again 30 s later; one read
  of a name goes at a time. The lists and the misses are kept across runs
  in `ech-lists.txt` of the cache (T-1266): private (0600, a lock file
  `ech-lists.lock` beside it), at most 64 names and 64 KiB, written whole
  under a random name and renamed, and not read when it is a link, another
  user's, open to others, torn or too large (the lists then stay in
  memory). A failed read is never kept. Each road reads the file before
  the resolvers: the relay's roads, the mint and each GET as podssh's own
  TLS road (T-1273). A list that a server refused leaves the file at once
  on podssh's own road; on the others it stays until its TTL ends, as a
  resolver's cache keeps it, and each run tries it first. Remove the file
  to clear the
  cache; `PODSSH_ECH=no` and `PODSSH_CACHE_DIR=none` read and write none.
  HPKE is podssh's own (X25519 and HKDF-SHA256,
  with AES-128-GCM or ChaCha20-Poly1305), and a sealed hello offers TLS 1.3
  alone. A server that refuses it with retry configs gets one more hello
  with them, which then replace the list; any other failure (a refusal with
  none, a reset, no answer within 10 s) goes on with a plain hello, which
  names the host, and the name is left alone for 5 minutes. `strict` sends
  no plain hello to a name that was to be sealed: the connection fails, with
  why; a server of `--hysteria` or `--tuic` whose `sni` is such a name is not
  tried, and nothing is sent (69), as QUIC's hello is never sealed (T-1262).
  The quick tunnel's node names the edge on each road, QUIC's and HTTP/2's,
  as its TLS takes cloudflared's own roots, and says so once under `strict`.
  A refusal of `strict` is said as such, never as a TLS of the relay that
  failed: `PODSSH_ECH=strict sent no plain hello to relay.example, as the
  read of its HTTPS record failed (WHY)`, 69 (`ssh` 255). No cleartext road
  follows it, and `ping` and `relay rank` refuse alike, a token in hand or
  none (T-1272, T-1275).
  Under `auto` no record is read for a name of a reserved suffix
  (`.test`, `.example`, `.invalid`, `.localhost`, `.local`, `.internal`,
  `.lan`, `.home.arpa`, `.onion`, `.alt`, and `example.com`, `.net`,
  `.org`) or for a name that `--relay-addr` or `PODSSH_RELAY_ADDR` pins, and
  the VLESS road of `--early-data` keeps its own hello, as before; `yes`
  reads each name. No list, a read that failed or took too long, and a
  refusal each give a plain hello under `auto` and `yes`, never an error.
  `no`: nothing is read and nothing sealed. Another word is refused (78).
  A library's caller (podvm's facade) gets `no` until it sets a choice. A proxy is still given the host's
  name in its CONNECT, and the address, the times and the sizes stay as they
  were: what ECH hides is the name in the hello, from what reads hellos on
  the way. A proxy or a box that ends TLS sees each name, and a sealed hello
  to it fails over to a plain one: nothing here is a claim of stealth.
  Never to an address, nor with a caller's own TLS configuration;
  not on a hop of `ssh+tls://`, whose TLS runs over a stream that is open
  already. `doctor`'s line `ech` says what it did.
- **`--forwarder TEMPLATES` reaches the first hop through other products'
  WebSocket forwarders, in place of the relay** (T-369, GitHub #60). A
  forwarder dials the host and the port that a client names and carries the
  bytes in binary frames: the plumbing of Mudlet's web client or of ssheasy's
  SSH client in a browser. A template is a `ws://` or `wss://` URL with
  `{host}` and `{port}` once each, in its path or its query, which podssh
  fills with the target, checked as a target of the relay is and then
  percent-encoded; or a URL with neither, and then the target goes in a first
  text frame, `{"Host":HOST,"Port":PORT}`, which podssh writes itself, and
  the forwarder's answer `{"status":"ok"}` (ssheasy's, in a binary frame)
  comes before the target's bytes and is not passed on. A template with one
  placeholder, either twice, another brace, a placeholder in the authority,
  a fragment, or a user and a password, is refused (64). A list, separated
  by commas (a comma inside a template is `%2C`), is tried in order: a
  forwarder that refuses the upgrade, that closes within 3 s of it (a
  Worker answers the upgrade before it dials, and closes with 1011 when it
  cannot reach the target), or that answers with a failure, gives way to the
  next. The dial is that of `podssh pipe wss://` (T-368): TLS checked for
  the forwarder's name, through `HTTPS_PROXY`, and no relay token, no
  `/v1/mint`, no `/relays.json` and no pool. Binary frames carry the bytes,
  out in frames of 32 KiB at most; a text frame is the forwarder's own word,
  shown with `-v` and never written into the session; a close other than
  1000 names the forwarder, its code and its reason. `PODSSH_FORWARDER`,
  and `Forwarder` in the settings file, give the list below the flag. A run
  has one road: `--relay-host`, `--relay-failover`, `--direct`, `-4`, `-6`,
  and a destination with a road of its own are refused beside the flag
  (64), and `PODSSH_FORWARDER` beside `PODSSH_RELAY` (78); a relay flag on
  the command line beats the variable and the file. The commands that reach
  their server as `ssh` does take it (`cp`, `mv`, `scp`, `sftp`, `edit`,
  `each`, `run`, `job`, `session`, `containers`, `health`), and so does
  `podssh proxy`, whose end of stdin sends no Close, as on the relay's road;
  `podssh pipe` reaches a forwarder by its URL with `wss://`. `podssh doctor
  --forwarder` checks each one: the upgrade, then GitHub's published host key
  on `github.com:22` through it. A forwarder is another product's endpoint,
  which publishes no limit and can stop at any time, so a user names more
  than one. A template may name a forwarder that the user runs.
- **`--forwarder wisp+wss://HOST/PATH/` names a server of the Wisp
  protocol** (T-438, [carriers.md](carriers.md)): Mercury Workshop's
  protocol, which carries TCP streams over one WebSocket, the target in a
  `CONNECT` packet of its own, so the URL has no `{host}` or `{port}` (64)
  and its path ends with `/` (64; without it a Wisp server reads the older
  wsproxy's form). podssh-ws speaks it itself, from its document
  (`pod_egress::wisp` of PodUtils/podcrates): the upgrade offers the protocol
  `wisp-v2`; a server that sends its `INFO` speaks version 2, and podssh
  answers with the version that both take and the extensions that both
  list (the message of the day, shown with `-v`, and stream open
  confirmation); a server that sends its `CONTINUE` first speaks version
  1. Each session is one stream on a WebSocket of its own; no `DATA` goes
  past the credit of the server's last `CONTINUE`; a `CLOSE` before the
  target's first bytes (within 3 s, or before the confirmation) gives way
  to the next forwarder with the server's reason (`0x42` unreachable,
  `0x48` blocked, `0x49` throttled, and the others of the protocol); the
  end of the caller's bytes sends a `CLOSE` with `ssh`, and none with
  `proxy`, as Wisp has no half-close. A server that requires a password
  or a key is refused, as podssh sends neither and no credential goes in
  a URL. The same dial as each forwarder's: one connection, through
  `HTTPS_PROXY`, TLS checked for the server's name, no relay token.
- **Four words name public forwarders, which the binary carries, and they
  follow the relay when each relay host failed** (T-370, the operator's
  ruling Q56; T-438, Q65): `mudlet` (`wss://web-proxy.mudlet.org/`, the
  Worker of Mudlet's web client), `ssheasy` (`wss://ssheasy.com/p`, the
  frame form) and `mudix` (`wss://mudix.delwing.workers.dev/`, an older copy
  of Mudlet's Worker), the three that GitHub #59 measured; then `wisp`
  (`wisp+wss://wisp.mercurywork.shop/`, Mercury Workshop's demo server of
  the Wisp protocol, "primarily for demo and testing", 500 kB/s for each
  address), last and never first, as Q65 rules; `--forwarder
  mudlet,ssheasy` takes them as templates are taken, and an unknown word is
  refused (64) with the list, its text not shown. When each relay host
  failed with a failure that a forwarder may not share (69 or 77 as `proxy` exits: not a bad setting, not
  a target that cannot go) and with no word about the target (a dial, TLS, a time-out, an upgrade, the
  relay's own 5xx, a refused token; T-509, Q69), and the relay was podssh's own choice (no `--relay-host`,
  `PODSSH_RELAY` or `RelayHost`, and no `-4` or `-6`), `ssh`, each command of its road and `proxy` try them
  in that order, 10 s at most each, before the run ends, after the direct road where that one is tried
  (T-363, `PODSSH_DIRECT`), as the direct road sends the target to no one else; `proxy`, which has no
  direct road, tries them at once. The relay's 502 of a target that it could not reach, and its refusal of a
  target by policy (a blocked range, a port), end the run with the relay's words and send the target to no
  forwarder. One line says that `HOST:PORT` goes to them and the bound of the wait; the carrier is named
  after each failure before it; when none carries, one line gives each one's reason, and the run ends with
  the relay's code. The order puts a second provider before a second copy of the first.
  When none carries, their `ws://` form follows, last (T-326, GitHub #56): the host of each is probed with
  no TLS on port 80, one at a time, 5 s each (the probe of `doctor`'s line `cleartext`), and the `ws://`
  form of each that passed (an answer of HTTP that is neither a refusal of cleartext, nor a redirect, nor
  a `403`) is tried in the same order, the line before them naming them and saying that each hop reads the
  target; no relay token goes to a forwarder. `PODSSH_CLEARTEXT=no` turns that form off.
  `PODSSH_FORWARDER_FALLBACK=no` or `ForwarderFallback no` turns it off, and another word is refused (78);
  `doctor`'s line `fallback` says whether it is on, as `????` (it measured nothing), and asks none unless
  `--forwarder` names them. They serve their own products' users and publish no limit: ssheasy's code slows a connection to
  100 KiB/s after 1 GiB and takes one connection a second from each address;
  Mudlet's Worker shares its plan's requests with each user of Mudlet's web
  client. `.github/workflows/forwarder-live.yml` checks each one from GitHub
  Actions each day, as Q56 and Q65 allow: GitHub's version line through it;
  it runs the Wisp client against wisp-server-python on the runner's
  loopback first.
  Last of all, after the `ws://` forms (T-574, the operator's rulings Q78, Q79 and Q90), the public proxy
  nodes of aggregator lists, VLESS, Trojan and VMess: the lists are the services of the kind `proxy-list` of
  `pod-services` (and the short list that the binary falls back to where no list can be fetched, the kind
  `proxy-node`), so that podssh holds no host and no node of another party; a catalog with none leaves the
  fallback as it was. Each list is fetched over HTTPS through `HTTPS_PROXY`, its lines of `vless://` and
  `trojan://` read, and those of `vmess://` in VMess's AEAD form over a WebSocket (T-739; never `aid` above
  0, the MD5 form, nor a body in clear), and a node is kept only on 443 with TLS, at a public address, as
  one name for its host, its SNI and its `Host` (a node that fronts another name is skipped), and under no
  suffix of a school, a church or a government. At most 8 nodes of a list and 16 in all are tried, 12 s
  each; the kept lines of a list are cached, and read again where the list's host fails. One line says that `HOST:PORT`
  goes to a third party that nobody vouches for, which sees its name and the session's bytes (SSH and its
  host key keep them private), and the line of the node that carries names its host. `PODSSH_PROXY_LISTS=no`
  or `PODSSH_LAST_RESORT=no` (the one switch of the last fallbacks of Q78) turns it off. The round is
  `podssh ssh`'s alone: a pipe of `podssh proxy` carries any stream, which a node could read.
- **`PODSSH_MPTCP=yes` asks for Multipath TCP on the direct road** (T-172),
  on Linux, and only on request. With `--direct` and no proxy, each attempt
  asks the kernel for a socket of `IPPROTO_MPTCP`: where the server speaks
  MPTCP too, the connection can go on over another network of this host
  when one goes, where the host's path manager has an endpoint on each.
  Where `/proc/sys/net/mptcp/enabled` is not 1, where the kernel or a
  sandbox refuses the socket, through a proxy (MPTCP would reach the proxy
  only), and on another system, the connection is plain TCP, the same
  stream; `-v` says which, and on Linux 5.16 and later whether the server
  took MPTCP. The relay's road never asks for it. It is a variable, not a
  flag or an `-o` keyword, so that each command that reaches its first hop
  as `ssh --direct` does (`cp`, `mv`, `scp`, `sftp`, `edit`, `ping`, the
  hops of `pipe ssh:`) reads it, and OpenSSH has no keyword for it. Another
  value than yes or no is refused before the connection (78; 255 for
  `ssh`).
- **`--host-key-fingerprint SHA256:B64[,...]` accepts only the keys that it
  names** (T-031), for a script that got the server's fingerprint from its
  operator and has no `known_hosts`: under each `StrictHostKeyChecking`,
  `accept-new` included, another key is refused with exit 255 and both
  fingerprints, and the named key is accepted and recorded nowhere. A
  revoked or a changed key in `known_hosts` is refused first. The
  fingerprint is the one that `ssh-keygen -l` prints; a value that is not
  one, or a second flag, is a usage error (64). It holds for the
  destination only: `-J` hops keep `known_hosts`. OpenSSH has no keyword
  for it, so it is a flag, not an `-o` keyword that would break a file
  that OpenSSH also reads.
- **`--persist` keeps the work through a lost link** (T-178), against a
  standard sshd, where the resumable layer cannot help. After the login,
  podssh looks for tmux (`command -v tmux`, in `sh`) and refuses without it (exit
  255): a new shell after a loss would look like the old one and have lost
  its state. The refusal ends with the command that installs tmux, from the
  probe of `podssh job` (T-481, below); podssh runs none. A login that runs
  no `sh` is asked `command -v tmux` itself, and its refusal has no
  command. The session is `tmux new-session -A -s NAME`, with a pty as
  `-tt` asks; NAME is `podssh`, or the one of `--persist-name` (letters,
  digits, `_` and `-`, 32 at most). A lost link is a session that ended
  with no exit status: with `--direct`, or through the relay when its link
  broke (the ping watcher) or it closed with 1001, 1006, 1009 or 1011. Then
  podssh connects again, 10 times at most within 5 minutes of the loss,
  after the jittered wait of the relay's failover (a connection that lasted
  less than 30 s starts no new count: a link that falls again and again
  gives up, T-042), checks that the session
  is still there (`tmux has-session`), and attaches it. A session that is
  gone ends the run (255), as do an exit status, a detach of tmux (0), `~.`,
  a refused host key or login, and Ctrl-C during the wait. The logins after
  the first ask nothing (as `BatchMode=yes`): the input belongs to the
  session, and a key that a passphrase opened and a password that the
  server took are kept for the run. Keys typed during the wait go to the
  session after the attach, 64 KiB at most. With a command, `-W`, `-s`,
  `-T`, `RemoteCommand`, `node://` or `iroh:`, `--persist` is a usage error
  (64). The first connection's failure is final, as without `--persist`.
- **`--persist -N` keeps the forwards through a lost link** (T-042), as a
  tunnel that must last: no tmux runs. After a loss podssh connects again,
  as above, and asks the server for each `-R` again; `-L` and `-D` keep
  their listeners, which serve on the new connection. The server's own close
  is a loss too, as a forward keeps nothing on the server that its restart
  would lose; a close of the relay that would come again (1008, 1013) ends
  the run. After a loss, a forward that the server refuses is asked again,
  with the same wait, for 2 minutes at most, as the server may hold its
  port until it sees the old connection dead; then it is refused as on the
  first connection: a warning, or with `ExitOnForwardFailure` the end of the
  run (255). A port that the server chose (`-R 0:...`) can change, and
  podssh prints the new one. Each loss is a line on stderr that names the
  hop that broke, and each return a line; each forward's change of state
  is a line too (T-840, `waiting`, `up`, `refused`). The logins after the first ask
  nothing (as `BatchMode=yes`), unless `SSH_ASKPASS_REQUIRE=force` names a
  program of `SSH_ASKPASS` to ask. With `-N` and no forward, or with
  `--persist-name`, it is a usage error (64).
- **`-N` with a forward keeps it through a loss with no flag** (T-1167): the run behaves as `--persist -N` with no limit
  of attempts after a loss, and says each change of a forward's state as one line (`bound`, `waiting`, `up`). A first
  connection that fails is final. A shell, a command, `-f`, a shared connection, `--upgrade`, `--attach` and `node://`
  keep the old behaviour; `--no-persist` gives it to `-N` too, and with `--persist` it is a usage error (64).
- **A kept run connects again at once when the host's default route changes** (T-1184): while it waits, it reads
  `/proc/net/route` and `/proc/net/ipv6_route` every 2 s (Linux; no socket), and a new default route, gateway or
  interface ends the wait after 1 s, with one line. Where the tables cannot be read there is no watch.
- **`--allow-open`** (T-1169) lets a pty session act on `podssh open` of the host, as `## podssh open` says.
- **`--persist-forever` never gives up** (T-391), for a tunnel that a
  server must keep, as a reverse tunnel that is the only way into it: with
  `--persist`, podssh connects again after each loss for as long as it
  takes, after the relay's jittered wait, about 30 s at most, as a node retries
  its relay; a first connection that failed (the relay or the network not
  up, as at a boot) is a loss too, after its lines. It says each of
  the first 10 attempts and then one in 10. A refused host key or login
  still ends the run (255), as does Ctrl-C during the wait. Without
  `--persist`, it is a usage error (64).
- **`--attach NAME DEST` joins a shell that the far end keeps** (T-158),
  from a new podssh process or from another host; `--attach DEST` with no
  other word lists the kept shells, one on each line, and exits 0. Only a
  far end of `node://NAME` that names `keep.v1` in the resumable layer
  keeps shells: another destination is a usage error (64), and a far end
  that keeps none ends the run with 255 before a session opens. In a
  session with a pty there, `~d` asks the far end to keep the shell,
  prints the name that it keeps it as, and exits 0; elsewhere `~d` goes to
  the server as typed ([terminal.md](terminal.md), "Detach and attach
  again"). The far end gives a shell to one client at a time: `--take`
  takes it from the client that has it, whose session ends. A session
  there counts the shell's output that it got, and keeps that offset in
  the cache after a lost link, `~.`, a signal or `~d` (T-895); the next
  `--attach NAME` from this host gives it, and the far end replays what
  this client missed, or gives a reset where its ring no longer holds the
  offset. With none kept, podssh reads the list first. `--reset` asks for
  the last output from a clean boundary in any case, and without
  `--attach NAME` it is a usage error (64). The far end refuses an
  attach from inside the shell itself, which `PODSSH_SHELL_ID` names. Its
  refusal is its words on stderr and its exit status. With a command,
  `-N`, `-W`, `-s`, `-T`, `RemoteCommand` or `--persist`, `--attach` is a
  usage error (64), and a control master does not carry it.
- **`--upgrade` moves the session to a better road** (T-167), when the
  server has a podssh. The login is as each run's, on the forward road or
  with `--direct`; then podssh runs `podssh --version` there (10 s) and,
  when a line `podssh VERSION` comes back, `podssh node --temporary KEY` in
  the same SSH session, KEY being the fingerprint of this client's key
  (`client.key` in the cache, or `--client-key`). That node stands in front
  of the sshd of its session (a roost, T-166), makes a pair that no file
  keeps, and writes one line on its stdout: the pair's relay, name, connect
  token and expiry, and its own key. The SSH channel carries that line,
  encrypted, so the token crosses the relay only inside SSH, and it is on
  no argv. podssh opens the operator's leg to the pair, reads the node's
  greeting (no layer, no move), and logs in again through the node with the
  resumable layer and the end-to-end channel, which must find the node's
  key of the line. The host key is the same, under DEST's own name, so
  `known_hosts` needs no change, and no `-J` hop is used again. The first
  connection closes once the second login is done; until then, a failure
  of the move (no podssh, no line within 60 s, no layer, a failed second
  login) is one note on stderr, and the session runs on the first
  connection. The logins after the first ask nothing. podssh never copies
  itself to the server: a podssh must be on the `PATH` of a command that
  sshd runs. The node ends with its last session, or 10 minutes after its
  start with none, and stops its pair. On Unix it leaves its SSH session
  (SIGHUP ignored, its standard streams to `/dev/null`), so that the end of
  the first connection does not end it; on Windows it cannot, says so in its
  line, and the first connection stays open while the session runs.
  `--upgrade` with `node://`, `iroh:`, `cf://`, `--persist`, `-R` or `-O`
  is a usage error (64); `ControlPath` has no effect with it. The move takes
  the pair's road alone: the iroh road to the node, raced with it as T-164
  races them, is not built: T-167's Decision left it out.
- **Ctrl-C with no remote pty sends `signal INT` to the command** (T-293),
  in a session that runs a command or a shell: podssh waits 2 s for the
  command's end, whose signal or status is the exit code, and a second
  Ctrl-C, or the end of the wait, ends podssh with 130. **`--no-signal`**
  keeps OpenSSH's behaviour: no request, and Ctrl-C ends podssh at once
  ([terminal.md](terminal.md), "Ctrl-C with no remote pty").
- **`--frames` shows the far end's latest screen, not each byte** (T-303),
  in a session with a pty to `podssh serve`: serve keeps a model of its
  screen and sends the difference of screens, at most one frame each half
  round trip (20 to 250 ms), so under a flood over a slow link the link
  holds a frame or two, and Ctrl-C shows its prompt without the bytes of
  the flood before it. Keys go as before. A frame skips output, and the
  terminal's own scrollback gets none of its lines. **`--frames-scroll`**
  is `--frames` whose frames also carry the lines that left the top of the
  screen since their base, one screen at most, which podssh moves into the
  terminal's own scrollback before the draw; the rest of a flood is one
  dim line that counts them.
  ZMODEM and a copy to the clipboard do not cross. `--record` keeps what
  was drawn. Another server refuses the ask (OpenSSH's sshd, a podssh with
  no frames): podssh says so in one line, and the session shows each byte.
  A shell with frames is kept as any shell (`~d`), and `podssh serve`
  keeps the model of its screen with it: `--attach NAME --frames` gets the
  whole screen first, then its changes, and a client without `--frames`
  gets the bytes. A shell that `podssh serve --share` shares by name has
  one model of its screen, and its owner and each seat that asks get frames
  of it, each at its own pace; only the owner's frames answer the program's
  questions on the pty. `--expect`, `--sudo` and `--su` carry each byte,
  with one line that says so. Through a podssh control master (`-S PATH`),
  the master asks for the frames and draws them on the client's terminal; a
  master of OpenSSH's, or an older podssh, carries none, and one line says
  so. `podssh each` refuses `--frames` (64): it writes each host's output
  as lines. With `--predict` too, the
  guesses of local echo are drawn over the frames' screen, as Mosh's
  overlay. The flag has no `-o` keyword and no key of the
  settings file ([terminal.md](terminal.md), "The latest screen: frames").
- **`--result-file FILE` writes the result of the run as JSON** (T-054), at
  its end, also when it failed before it connected, so that a script tells
  the remote command's status from a failure of podssh with no parsing of
  stderr: `schema`, `exit` (the code that podssh exits with), `status` (the
  remote exit status, or null), `signal` (`name` and `core_dumped`, or
  null), `end` (`status`, `signal`, `no-status`, `lost`, `escaped`,
  `terminated`, `detached`, `interrupted`, `failed`, or `shared`; null with no session, as with `-W`),
  `failure` (`connect`, `host-key`, `auth`, `forward`, `policy`, `relay`,
  `session`, `usage`, `config` or `not-built`, or null: `policy` when
  `--policy` ended the run; `connect` also when podssh got
  no session for another cause), `bytes` (`stdin`, `stdout`
  and `stderr`, as they passed), `duration_ms`, and `relay` (`host`,
  `close_code` and `reason`, or null with no relay). A run with forwards
  adds `forwards` (T-840), one object for each (`-L` and `-D`, then `-R`
  and `-W`, then each that `~C` adds), also for a run that failed before its link
  (T-866): `name` as written, `state` (`bound`, `waiting`, `up`, `refused`
  or `closed`, which a forward that `~C` stopped says, as in `~#`),
  `reason` (the server's, or null), `closed` (stopped by `~C`),
  `connections`, `open`, `failed`, `bytes_up` and `bytes_down`; a run with
  none has no such key. `said`, the server's own text of a refusal, is
  there only where it says more than `reason` (T-1115). Only the server's
  policy makes a forward `refused`; `-W` to a target that is down stays
  `bound`, with one failed connection, and the run fails as `forward`. A signal ends with
  128 + its number, as in OpenSSH, and `status` is then null. `-N` ends
  `lost` when the server or the network ends the connection, and at Ctrl-C
  `interrupted` with 130, also with `--persist` and in its wait after a
  loss, with no failure (T-866). A link lost
  after the remote exit status and before the end of the output ends
  `lost` with `exit` 255, and `status` keeps the remote status (T-461). A run through
  a control master (T-039) ends `shared`: the master tells the exit code
  alone, a status or 128 + a signal, and carries the bytes, which are then
  null. stdout and stderr stay byte for byte as they are: the command's
  output never goes into the file. A new file is made for its owner alone
  (mode 0600 on Unix); `-` is refused (64), as stdout is the command's. A
  file that cannot be written is a line on stderr, and the exit code stays
  the run's. No file is written after a flag that podssh does not know,
  which ends it before it reads the others (64), nor when a signal kills
  podssh, as it kills OpenSSH's `ssh`: only a session on a terminal ends at
  SIGTERM or SIGHUP, as `terminated`, and writes it.
- **Two busy directions on a relay WebSocket** (T-1371). When both ends send
  faster than they read, answering a Ping no longer blocks the reader behind
  a full writer. One updated end suffices. A write that makes no progress
  for 60 s fails. Silence with nothing to write does not start that timer.
- **A warning before the relay's idle cut** (T-463, GitHub #98): the relay
  ends a session after 180 s with no payload either way, which keepalives
  prevent and `-o ServerAliveInterval=0` allows. Through the relay, once
  nothing crossed for the cut less the lead, podssh warns once: "the relay
  ends this session in 30 s, as nothing crossed it for 150 s: a key, or -o
  ServerAliveInterval below 180, keeps it", in the window's title where the
  session shows the notice of a silent far end there (T-302, taken back at
  the next payload), else as one line on stderr, also into a pipe; and again
  only after a payload crossed. **`--idle-warn SECONDS`** sets the lead (30
  s, or a sixth of a shorter cut of a relay's limits); 0 turns it off, and
  so does `-q`. The warning sends nothing: a session whose keepalives are
  off stays so. `podssh proxy --idle-warn SECONDS` warns on stderr, which
  its SSH client shows. Not on `node://` and the other roads of the
  resumable layer, whose heartbeat keeps the link busy, nor with
  `--direct`. With `--persist` (T-583) each run that crosses the relay warns
  too, and its line ends "--persist attaches again after it", as the cut is
  then a pause; `--upgrade` warns while its session crosses the relay.
- **`--sudo` and `--su` run the remote command as root** (T-032), with the
  password asked here, on the terminal or through `SSH_ASKPASS`, never on
  the command line. `--sudo` sends `sudo -S -k -p PROMPT -- sh -c '...'`
  with no pty, PROMPT a marker of this run, and the command prints a second
  marker as it starts: podssh answers that prompt once, holds its own input
  until the command starts, and removes both markers from the output. With
  a `NOPASSWD` rule there is no prompt, and podssh asks nothing. A second
  prompt is a refused password: podssh ends the input, and sudo exits with
  its refusal. `--su` sends `su -c '...'` in a pty, as su reads a terminal
  alone; its prompt is its output that ends with no newline before the
  command starts, and that output is shown only when su refuses. The
  remote shell must read POSIX quoting. When neither a prompt nor the
  command's start comes within 30 s, podssh stops with 255. A password
  that cannot be given (a cancelled question, an `SSH_ASKPASS` that exits
  non-zero, `BatchMode` or nothing to ask on) is never sent (T-501):
  podssh names the cause and ends the command's input, and for su also
  its line on the pty, with the pty's kill and end-of-file keys (Ctrl-U
  and Ctrl-D unless the local terminal set others), as OpenSSH's server
  keeps the pty open at the channel's EOF. sudo or su then refuses with
  its own words and status; one that does not end within 30 s ends podssh
  with 255, and podssh closes the channel. Each needs a
  command; `--sudo` with `-t`, `--su` with `-T`, or both at once, are usage
  errors (64). Such a run makes a connection of its own, with no
  `ControlPath`, and with `BatchMode` a prompt ends the input.
- **`--record FILE` keeps what the session showed** (T-033), with its
  timing, in an asciicast v2 file that `podssh play` and asciinema play
  again: the header (version 2, the terminal's size, the time of the start
  and `TERM`), then an `o` event for each output and an `r` event for each
  new size. The file is made as the run starts, closed to others (mode
  0600, or an access list of its own on Windows), and never over a file
  that exists (255); `-G` makes none. Nothing typed is recorded, and the
  header holds no command line, which can hold a secret; the output can
  hold one (a key that was printed, a password that a program echoed). A
  character cut between two reads is written whole. `-N`, `-W` and
  `--persist` cannot go with it (64), and such a run makes a connection of
  its own, with no `ControlPath`.
- **`--expect TEXT --send KEYS` are rules of a session with a pty**
  (T-191), for a host that wants keys after the login: a menu, a banner to
  confirm, a second shell. Each rule waits for TEXT, a literal text as the
  terminal shows it, in the output that came after the match of the rule
  before it (64 KiB at most), then sends KEYS, where `\r`, `\n`, `\t`, `\\`
  and `\xNN` are read; the pairs come in order, each `--expect` with its
  `--send` after it (64 else). Until the last rule sent its keys, podssh
  holds its own input, so that no key typed here comes between them. Each
  rule waits `--expect-timeout` (30 s; a time as `--timeout` takes it);
  when it sees no match, the session ends with 255, and the message names
  the rule and its text. A session with no pty (no `-t` with no terminal
  here, or a server that grants none) runs nothing and ends with 255; `-T`,
  `-N`, `-W`, `-s`, `--sudo`, `--su` and `--persist` cannot go with the
  rules (64), and such a run makes a connection of its own, with no
  `ControlPath`. Each process of this host can read the command line, so
  KEYS are no place for a password, which comes through `SSH_ASKPASS`.
  Tasks before and after a connection are the shell's: `cmd && podssh ssh
  host; cmd`. podssh adds no `--before` or `--after`.
- **`LocalCommand` runs here after the login** (T-191), only with
  `PermitLocalCommand yes`, as OpenSSH runs it: after the login and before
  the session, with `SHELL -c COMMAND`, else `/bin/sh -c COMMAND` when it is
  there, else 78 before anything connects. Its `%` tokens are those of
  `RemoteCommand`, and `%T` is `NONE`, as podssh opens no tunnel; `-G`
  prints it as given, as OpenSSH expands it only as it runs it. podssh
  waits for its end; its exit status is said with `-v` and changes nothing,
  as in OpenSSH. Its input is none, as the session reads stdin next; with
  `-W`, its stdout goes to stderr, as stdout carries the stream. It runs
  once in a run: a try after a drop of the relay (T-025) does not run it
  again, and `--persist` runs it after its first login alone. Only `podssh
  ssh` runs it: `each`, `containers`, `cp` and the other commands that log
  in run none, as OpenSSH's `scp` and `sftp` pass `PermitLocalCommand=no`
  to their `ssh`; a client of a control master runs none, as OpenSSH's.
- **`~#` lists the forwards of the session** (T-041), in a session with a
  pty, as OpenSSH's `~#` lists its connections: for each `-L`, `-D`, `-R`
  and `-W`, as it was written, the connections it carried, those open and
  those that failed, and the bytes toward the server and from it, counted as
  they pass. With `-v` the end of a run prints the same lines. A forward
  asked for again on a new connection (`--persist`) keeps its counts. A
  forward that `~C` stopped stays in the list, with `; closed` at the end
  of its line.
- **Each forward has a state word** (T-840), at the end of its line of `~#`
  and of `-v`, and as `state` in `--result-file`: `bound` (its listener is
  bound, or the remote forward is asked for, and no link carries it),
  `waiting` (the
  link was lost, and `--persist` connects again, or asks the server again
  for a refused `-R`), `up` (it serves on the link), or `refused`, with the
  server's reason in parentheses when it gave one: a channel of `-L`, `-D`
  or `-W` that the server's policy refuses (`AllowTcpForwarding no`:
  `refused (administratively prohibited)`), or a kind of channel that it
  lacks. The server's own text follows the code's words where it sent
  more (`podssh serve --no-forwarding`: `refused (administratively
  prohibited: podssh serve: --no-forwarding: this server opens no
  forward)`); it is made one line of 200 characters at most, with no
  control character (T-1111). A refused `-R` has no reason, as SSH's
  answer carries none. A
  target that is down fails one connection and leaves the word as it was:
  `-W`, one channel, stays `bound`. The lines of `-W` and `-L` say the
  cause in one form (T-1115): `the server's policy refuses a connection
  to HOST:PORT: administratively prohibited`, or `the server could not
  connect to HOST:PORT: connect failed: TEXT`; sshd's text `open failed`
  says nothing more and is left out.
  A forward that `~C` stopped says `closed` instead, in `--result-file`
  too (T-866). With `--persist`, each
  change of a word is one line on stderr, `NAME: WORD`, and `waiting` ends
  with the line of the loss that names the hop that broke:
  `-L 8080:db:5432: waiting: connection to db.example lost: ...`. At the
  end of a run each word is the last one that the forward had. `-N` has no
  `~#`, as it has no pty: its words are in those lines, in the lines of
  `-v`, and in `--result-file`.
- **`~C` adds and stops forwards in a running session** (T-291), in a
  session with a pty, as OpenSSH's `~C` does. It opens OpenSSH's command
  line, `ssh> `, and reads one line from the session's own keys; no key of
  the line reaches the server, and the keys after its Enter go to the
  session. The commands are OpenSSH's, with the `-` optional and a space
  after the letter optional:
  - `-L SPEC`, `-D SPEC` and `-R SPEC` add a forward, with a spec as the
    command line reads it. The listeners of `-L` and `-D` are made as those
    of the command line are: the same probe, the same addresses, `-g`,
    `PODSSH_LISTEN`; one that cannot be made says why, and the session goes
    on. `-R` asks the server, and podssh waits 20 s at most for its answer:
    `Forwarding port.` once the server took the forward, or OpenSSH's
    warning when it refused. OpenSSH says `Forwarding port.` before the
    answer.
  - `-KL [BIND:]PORT`, `-KD [BIND:]PORT` and `-KR [BIND:]PORT` stop a
    forward; `-KL` and `-KD` also take a socket path. A port with no address
    names each listener of that port; `localhost` names those on loopback.
    A closed listener takes no new connection, and the connections that it
    took go on, as in OpenSSH. `-KR` sends `cancel-tcpip-forward` for the
    port that the server listens on (the one it chose, for a port of 0),
    and a channel for that port is refused from then on.
  - `help`, `-h` or `?` lists the commands; an empty line, Ctrl-C and
    Ctrl-D do nothing. Another line is refused with OpenSSH's words
    (`Invalid command.`, `Bad forwarding close specification.`); a line
    that starts with `!` runs no local command (OpenSSH's
    `PermitLocalCommand`).

  The forwards that `~C` adds last as long as the connection, and those
  that it stops stay stopped: a new connection of `--persist` asks only for
  the forwards of the command line that `~C` did not stop, and keeps a
  listener that `~C` closed closed. A session through a control master has
  no `~C`, as a client of OpenSSH's master has none: the key goes to the
  server as typed.
- **`-G` prints the settings in effect** (T-046), as OpenSSH's `ssh -G`
  does: a line of `keyword value` for each keyword of OpenSSH that podssh
  applies, with the defaults, in OpenSSH's order and spelling (`true` and
  `false` where OpenSSH writes them), then exit 0 with nothing opened: no
  relay, no token. A script can compare the two line by line. The defaults
  that differ do on purpose: `serveraliveinterval 60` (the relay's idle
  cut), `connecttimeout 60`, `xauthlocation xauth` (found in PATH), and the
  lists of algorithms, which are what podssh will offer (T-505). Each
  keyword that podssh accepts with a note (`TCPKeepAlive`, `RekeyLimit` and
  the others of T-505) has its line too, in OpenSSH's place: the value
  given, else OpenSSH's default, else none. podssh tries the `_sk` identity files too,
  as OpenSSH does: a key of a security key signs in its device (T-229).
  For an exec proxy, `proxycommand exec:PROGRAM ...` shows the command
  as given, including arguments and unexpanded tokens, without running it.
  Use `podssh status` for podssh's own settings (relay hosts, `--ca-file`).
- **A repeated value follows OpenSSH** (measured with `ssh -G`): the first
  `-p` and `-l`, the last `-e`, `-E` and `-F`, and the first value of each
  `-o` keyword. A second `-J` or `-W` is an error, as in OpenSSH. podssh's
  own `--relay-host`, `--relay-addr` and `--ca-file` may be given once: a
  comma list gives several hosts or addresses, and no relay or trust store
  is chosen by its place on the command line.
- **A value in double quotes loses them**, for each keyword of `-o` and of
  a file, as OpenSSH splits a line: `Port "2201"` is port 2201 and
  `User "a b"` is the user `a b`. A list (`UserKnownHostsFile`, `SendEnv`),
  a command and a forward keep their words apart as before.
- **`-N`, or `SessionType none`, with a command is refused** (64): the
  command would not run, and the run would wait with no sign of why.
  OpenSSH refuses it too ("Cannot execute command-line and remote
  command.", 255); podssh's code is that of each refusal of the command
  line.
- Each flag in the usage of OpenSSH 10.3p1 has a row: supported, accepted
  with no effect (such as `scp -3`), or refused by name with what to use
  instead.
  `tests/flag_table.rs` holds the reviewed set. A refusal with nothing to use
  instead says "Leave it out."
- **`%` tokens are OpenSSH's** (ssh_config(5); the values of
  `DEFAULT_CLIENT_PERCENT_EXPAND_ARGS` in OpenSSH 10.3p1). In `-i`,
  `IdentityFile`, `CertificateFile`, `UserKnownHostsFile`, `GlobalKnownHostsFile`,
  `IdentityAgent` and `ForwardAgent`: `%%`, `%C` (the SHA-1 of `%l%h%p%r%j`), `%d`, `%h` (the
  host, lowercased unless it is an address), `%i` (the user id), `%j` (the
  host of the last jump), `%k` (`HostKeyAlias`, else `%n`), `%L`, `%l`
  (the local host name, and its first label for `%L`), `%n` (the host as
  typed), `%p`, `%r` (the remote user) and `%u` (the local user, from
  `PODSSH_USER`, `USER`, `LOGNAME` or `USERNAME`, else the effective uid's
  entry in the user database, T-500). An unknown token, or one whose value
  podssh does not know, is refused (exit 64); OpenSSH refuses an unknown one
  too. `RemoteCommand` takes the same tokens, and `User` from `-o` or from a
  file takes them but `%C` and `%r`; `-l` and `user@host` take none, as in
  OpenSSH (T-273). `HostKeyAlias` is lowercased, as OpenSSH lowercases it.
  `-E FILE` is opened with the name as typed, as OpenSSH opens it. The gate
  compares the tokens with `ssh -G`.
- **`${NAME}` in those paths is a variable**, in the same pass as the
  tokens, so a variable's value takes no token; a variable that is not set
  is refused (exit 64), as OpenSSH 10.3p1 refuses it (T-036). A whole
  `$NAME` as the value of `IdentityAgent` or `ForwardAgent` is OpenSSH's
  older form: the variable that holds the path, and no agent when it is not
  set; `-G` prints it as given. Elsewhere `$NAME` is part of a file name.
- **A user certificate goes before its key** (T-1100,
  `crates/podssh-ssh/src/keys_cert.rs`), as OpenSSH's client offers it, so
  that a server that lets in its CA's certificates (`podssh serve
  --trusted-user-ca-keys`, sshd's `TrustedUserCAKeys`) takes it. The
  certificates are those of `CertificateFile` (repeatable, with the tokens
  and `~` of `IdentityFile`), each with the key file or agent key whose key
  it holds; with no `CertificateFile`, `KEY-cert.pub` beside each key file
  `KEY`, which OpenSSH reads only then too. Each goes in its own algorithm
  (`ssh-ed25519-cert-v01@openssh.com`, `rsa-sha2-512-cert-v01@openssh.com`
  and the others), signed by the key: a key file signs it here (RSA through
  aws-lc-rs, never with SHA-1, T-257), and an agent that holds the plain key
  signs it with that key. Then the plain key goes. The agent's own
  certificates go before its plain keys, in the agent's order; with
  `IdentitiesOnly`, only those whose key a key file holds, where OpenSSH
  asks for the same certificate on disk. Each certificate goes once. One
  that is not valid now is said in one line with its ID, serial and times,
  and not offered: its start may be 60 s ahead of this host's clock, as
  `podssh serve` takes it, and its end is strict. So is a host's
  certificate, and a file that is no certificate (a public key, another
  text, more than 64 KiB). A certificate of `CertificateFile` whose key no
  key here holds is said when the keys run out; a `CertificateFile` that is
  not there is said at `-v` alone, as a `Host *` block may name a file that
  most hosts lack. `PubkeyAcceptedAlgorithms` holds a certificate by its
  own name (`ssh-ed25519-cert-v01@openssh.com`), as OpenSSH's
  `key_type_allowed_by_config` does: a list that names `ssh-ed25519` alone
  keeps its certificate back. podssh's own list names the certificates of
  the keys that it signs first, as OpenSSH's does. A certificate of a key
  file of a security key (`id_ed25519_sk-cert.pub`) or of a TPM goes the
  same way, signed in the device or the TPM once the server took it, after
  the probe of the device (T-1105). A login by a certificate is not kept for the
  signature at once of T-664, whose key is the plain one. `-G` prints each
  `certificatefile` after the `identityfile` lines.
- **A key's echo while a download runs** (T-661, `crates/podssh-ssh/src/pace/`).
  The window that podssh grants a channel bounds what its server has in flight,
  and so what waits in front of a key's echo in each queue between, the relay's
  too. For 2 s after a key on a session with a pty, each channel of the
  connection (the session's own, so that Ctrl-C shows sooner, the forwards,
  SFTP, a command, the agent's) gets the path's rate times its least round trip
  plus 40 ms, and a third more, as russh tops a window up once a quarter of it
  is used, not half, so that a window that bounds the flow grows (T-670);
  16 KiB at least, shared among the channels that carry bulk. Idle, plus
  200 ms. Each channel takes messages of 4 KiB at most (OpenSSH's client asks
  for 32 KiB), so that a slow path's window holds a few. The rate is the most
  bytes a second of the last 5 to 10 s, over 64 KiB at least; the round trip
  runs from a window adjust to the first byte that only it allowed, less its
  message's time on the path, the least of 10 to 20 s: end to end, through
  any relay or proxy, against any sshd. To time the path and not its queue, the
  windows drain to 16 KiB at the first key after a pause and each 10 s of a
  download until a round trip is timed with no other bulk in flight, 10 s at
  most, not until a guess from the rate (T-670). Unmeasured, a channel has the
  window of before, 512 KiB, topped up at half. Where nobody types, the same
  rule grows a window past it, up to the cap of the road, as a window is what a
  road holds for a slow reader (T-662): 16 MiB on `--direct` (and on the direct
  road after the relay hosts), on the iroh road and at podssh's relay role (its
  resumable layer); 1.5 MiB through the default relay, under the 2 MiB of its
  `1013`; on a node's pair road the layer's window there, 768 KiB (T-443) or
  three quarters of the queue that the relay publishes;
  512 KiB on each other road. The channels that carry bulk share the cap, each
  512 KiB at least, and a `-J` hop's channel has the whole of it. russh asks
  the handler for each target (`vendor/patches/russh/0002-window-target.patch`)
  and its room (`vendor/patches/russh/0004-window-low.patch`). podssh's own
  senders (the local side of `-L`, `-R` and `-D`, `-W`, SFTP's writes and the
  copy by exec) wait while a key waits for its echo, 1 s at most; the session's
  next output is the echo. On the direct road, `TCP_NOTSENT_LOWAT` of 16 KiB
  where `setsockopt` takes it (Linux, macOS); `-v` says a refusal.

## Forwarding

- `-L` and `-D` (T-038) listen here, as the operator ruled
  ([decisions.md](decisions.md), 2026-10-08): a listener that the user
  asks for, made before anything connects; the bind and the listen are the
  probe. One that cannot be made ends the run (255) with the system's words
  and `-W HOST:PORT`, which needs none; `PODSSH_LISTEN=no` refuses each
  (78), as for `podssh pipe` and `podssh agent`.
- The forms are OpenSSH's `parse_forward`: `-L [bind_address:]port:host:hostport`,
  `-L [bind_address:]port:remote_socket`, `-L local_socket:host:hostport`,
  `-L local_socket:remote_socket`; `-D [bind_address:]port` and, beyond
  OpenSSH, `-D local_socket`; `-o LocalForward` with a space between the
  two sides, and `-o DynamicForward`. A field in brackets is taken as it
  is, a backslash makes the next character plain, a field with a `/` is a
  socket path, and `${NAME}` is a variable. A port of 0, and a port that
  is not a number, are refused (OpenSSH also looks a name up in the
  services database).
- The address: a port with no address listens on 127.0.0.1 and ::1, or with
  `-g` or `GatewayPorts yes` on 0.0.0.0 and ::; `localhost` is loopback,
  `""` and `*` each address, another is that address, as OpenSSH's
  `channel_fwd_bind_addr` chooses for a client. One of two addresses may
  fail, not both. A TCP port takes each local user, and other hosts when
  it is not loopback, which podssh says without `-v`. A socket path is the
  listener of `podssh pipe unix-listen:`: mode 0600, a client of another
  user is closed. A socket already at the path is refused, as OpenSSH
  refuses it, unless `StreamLocalBindUnlink yes`, which replaces one that
  nobody serves; one that a program serves is refused either way.
- Each connection goes to the destination over a new channel:
  `direct-tcpip` with the client's address as its originator, or
  `direct-streamlocal@openssh.com` to a socket on the server. `-D` speaks
  SOCKS4, SOCKS4a and SOCKS5 with CONNECT and no authentication, and
  answers once the server opened the channel, with the reason of a refusal
  (OpenSSH answers first); BIND, UDP ASSOCIATE and authentication are
  refused. The channels of many connections open at the same time; a
  server may take 60 s to open one, and a SOCKS client 30 s to ask.
- `ClearAllForwardings yes` drops each `-L`, `-D` and `-R`, and `-W`
  implies it, as in OpenSSH. `-G` prints `clearallforwardings`,
  `gatewayports`, `dynamicforward` and `localforward` as OpenSSH 10.3p1
  does.
- `-R [bind_address:]port:host:hostport` (T-035) needs no local listener:
  the server listens, and podssh connects out for each connection that it
  takes, as one more outbound connection, through `HTTPS_PROXY` when it is
  set and within 20 s. On the measured sandbox a connection back to
  loopback is refused; podssh then closes that channel, and says why on
  stderr. `-o RemoteForward=[bind_address:]port host:hostport` is the same,
  and each one is kept. A port of 0 lets the server choose, and podssh
  prints it, as OpenSSH does.
- `-R` takes each form of OpenSSH (T-365), read as `-L` reads its own: a
  socket path on the server (`remote_socket:host:hostport`), asked for with
  `streamlocal-forward@openssh.com`; a socket on this host as the target
  (`[bind_address:]port:local_socket`, `remote_socket:local_socket`), on
  Unix; and a SOCKS proxy that the server listens for and podssh serves
  (`[bind_address:]port`, or `remote_socket` alone): SOCKS4, SOCKS4a and
  SOCKS5 with CONNECT, as `-D` reads them, each target dialed from this
  host through `HTTPS_PROXY`, and the answer sent after the dial, so that a
  target that is down gets its code. A channel for a path that podssh did
  not ask for is refused. `~C -KR PATH` and `-O cancel` stop a forward of
  a path; `-G` prints each form as OpenSSH 9.6p1 does (a SOCKS one as
  `[socks]:0`). A server that refuses a path (sshd's
  `AllowStreamLocalForwarding no`, or one that it cannot bind) gives no
  reason, so podssh names the path.
- A server that refuses `tcpip-forward` gives no reason (RFC 4254, section
  4, has no field for one), so podssh names the port: a warning, or with
  `-o ExitOnForwardFailure=yes` the end of the run (exit 255). A channel
  that the server opens for a port that podssh did not ask for is refused.
  A server of Go's x/crypto/ssh (gliderlabs/ssh, and the gateways built on
  it) puts words after its refusal anyway, and data after its answer to a
  keepalive that it does not know: podssh reads past them, as OpenSSH's
  client does, so the refusal is the same warning there, and the default
  keepalive (each 60 s) holds a quiet session (T-460). russh 0.65.0 ended
  the connection on such data; `vendor/russh` carries the repair
  (`vendor/README.md`). A connection that ends while the forwards are asked
  for names its cause: the server's words, else the error.
- `-A` forwards the agent (T-036), off by default as in OpenSSH; `-a`
  turns it off, and the last of the two wins, over `-o ForwardAgent`, whose
  first value wins. podssh asks for it on the destination's session
  (`auth-agent-req@openssh.com`) before the shell or the command, never on
  a jump host of `-J`, and joins each agent channel that the server then
  opens to a new connection to the agent: the one that podssh logs in with
  (`IdentityAgent`, else `SSH_AUTH_SOCK`; on Windows also OpenSSH's named
  pipe, then Pageant), as OpenSSH forwards the agent of `IdentityAgent`, or
  the one of `-o ForwardAgent=PATH` or `$NAME`. It is one more connection
  to a local socket or pipe; nothing listens. An agent that does not answer
  within 10 s refuses that channel, and podssh says so once.
- **The risk:** while the session lasts, the server, and root on it, can
  use each key of the agent, though it cannot read one. Before the server's
  first byte on each agent channel, podssh binds the agent to the server's
  host key, as OpenSSH does (`session-bind@openssh.com`, T-279: the host
  key, the session identifier and the server's signature of it, from the
  first key exchange, which russh 0.65.0 gives the client, T-356), so an
  OpenSSH agent hides and refuses each key that
  `ssh-add -h` limits to other hosts. An agent that refuses the bind (one
  that knows no extension: Pageant, `podssh agent`) serves the channel
  unbound, as with OpenSSH, and `-v` says so; one that does not answer it
  within 30 s refuses the channel. Forward only to a server that you trust, or
  use `-J`, which needs no agent on the server. `podssh scp`, `podssh sftp`
  and `podssh cp` run nothing on the server that would use an agent:
  their `-A` is accepted and forwards none.
- A channel that the server opens for the agent with no `-A`, or on a jump
  host, is refused as administratively prohibited, with a warning, as
  OpenSSH refuses it. A server that refuses the request says so, and the
  session goes on without the agent.
- `-X` and `-Y` forward X11 (T-037) to the display that `DISPLAY` names,
  off by default; `-x` turns it off, and the last of the three wins, over
  `-o ForwardX11`. The server listens; for each `x11` channel that it opens,
  podssh connects to the local X server (`:N` is the socket
  `/tmp/.X11-unix/XN`, on Windows TCP port 6000+N; `HOST:N` is TCP port
  6000+N of HOST), as one more local connection, and puts the real cookie in
  place of a spoofed one: the server is given a random cookie of the same
  length (`x11-req`), never the real one, and a channel whose X client sends
  another is closed. `-Y` uses the cookie of the authority file
  (`XAUTHORITY`, else `~/.Xauthority`, read by podssh itself), and gives the
  server's X clients the access of each local one. `-X` uses an untrusted
  cookie that `xauth` makes (`XAuthLocation`, else `xauth` in `PATH`), which
  lasts `ForwardX11Timeout` (20 minutes), after which a new X11 channel is
  refused; with no `xauth`, `-X` is refused, naming `-Y`.
  `ForwardX11Trusted yes` makes `-X` act as `-Y`. Before anything connects,
  podssh checks `DISPLAY`, that its X server answers, and that there is a
  cookie, or that the X server takes a connection with none (as VcXsrv and
  X410 do with access control off); a check that fails ends the run with
  255 and its reason, where OpenSSH goes on with no X11. X11 goes on a
  session alone (with `-N` or `-W` it is not asked), on the destination
  alone, never on a jump host, and such a run makes a connection of its
  own, with no `ControlPath`. **The risk:** with `-Y`, a program on the
  server can read what you type in each X window and draw in each; forward
  only to a server that you trust.

## Connection sharing

`-M`, `-S`, `-O`, `ControlMaster`, `ControlPath` and `ControlPersist`
(T-039), on Unix: OpenSSH's control socket and its protocol
(`PROTOCOL.mux` version 4), so OpenSSH's `ssh -O check` and its clients
work with a podssh master, and podssh's client with an OpenSSH master. A
client passes its stdin, stdout and stderr to the master (SCM_RIGHTS),
which Windows cannot: there `-M`, `-S` and `-O` are refused (64), and the
keywords have no effect.

- A master: `-M` (`-MM` asks), or `ControlMaster yes`, `ask`, `auto` or
  `autoask` with `ControlPath` or `-S`. The socket is made before anything
  connects, as `-L` is: `podssh pipe`'s socket of mode 0600, after a
  socket that nobody serves is removed; a client of another user is closed
  (root may use it, as in OpenSSH); the socket goes when the master ends.
  A socket that cannot be made refuses the run with `-M` (255), and with
  `auto` it is said and the run connects alone; `PODSSH_LISTEN=no`
  refuses a master as each listener.
- A client: `-S PATH`, or `ControlPath` with `ControlMaster no`, `auto` or
  `autoask`. When a master answers, the run goes through it: its `-L`,
  `-D` and `-R` first, as OpenSSH's client sends them, then its session or
  its `-W`; with `-N`, the forwards stay with the master and the run ends.
  When none answers, the run connects alone, and with `auto` it becomes the
  master. A session with a pty puts the local terminal in raw mode and
  relays SIGWINCH to the master, which reads the new size from the terminal
  it holds; the exit code is the master's EXIT_MESSAGE, or 255 with none.
- The master serves sessions (a pty, the environment, a subsystem, the
  escape character of the client), `-W`, `-O check`, `exit` (the master
  ends with 0), `stop` (no new client; the socket goes), and `forward` and
  `cancel` of `-L`, `-D` and `-R`, which it serves on its own connection.
  `-O proxy` is refused. `ControlMaster ask` confirms each request that
  changes something on the terminal or through `SSH_ASKPASS`.
- `podssh mux` (T-1082, "`podssh mux`" below) names the socket by the host,
  starts the master in the background and speaks to it, and gives the same
  on Windows over a named pipe.
- A podssh master offers `frames@podssh` in its hello (T-303), which
  OpenSSH's client passes over: a podssh client with `--frames` then asks
  for them in the session's environment, and the master draws the frames
  on the client's terminal ([terminal.md](terminal.md), "The latest
  screen: frames"). The master takes that entry out, so no server sees it.
- `ControlPersist yes|TIME` keeps a `-N` master for that long with no
  client (`0` is forever, as in OpenSSH). A master with its own session
  ends with it, once its clients' sessions have ended: start a lasting
  master in the background with `podssh ssh -f -M -N -S PATH HOST` (T-380).
  `--persist` does not take part.
- Every client shares the master's one relay session, and its limits
  (`docs/relay.md`); a drop of the master ends each client's session.
- Read from OpenSSH 10.3p1's own bytes (`scripts/mux-capture.py`): each
  `bool` of `PROTOCOL.mux` is a `uint32`, and the port of a stdio forward
  a `uint32`, not the string that the document says.

## SSH inside TLS: `ssh+tls://`

T-372, GitHub #61: some SSH servers on port 443 sit behind TLS, as stunnel
serves them, and a proxy that waits for TLS on port 443 resets plain SSH.
`ssh+tls://[user@]HOST[:PORT]` (port 443 by default) is such a hop, as the
destination or as any hop of `-J`:

- TLS over the stream that reaches the hop: the relay's, `--direct`'s
  through `HTTPS_PROXY`, or the `direct-tcpip` channel of the hop before it;
  its certificate checked for `HOST` with podssh's trust (`--ca-file`,
  `SSL_CERT_FILE`, `CaFile`, else the system's stores and the compiled-in
  roots), as each of podssh's TLS is.
- SSH inside it, the host key checked as for each hop and recorded under
  `[HOST]:PORT`.
- A failure names its step: the connection, TLS (an unknown issuer with
  what to do, T-340, or a certificate for another name), or SSH.
- `podssh doctor --hop ssh+tls://...` runs its three probes inside TLS.

Tested against stunnel in front of the test's SSH server
(`crates/podssh-cli/tests/ssh_tls_hop.rs`).

## A guest of the jump host: `vsock://` and `podvm://`

T-1085, GitHub #373: a virtual machine with no network (podvm's
`--podvm-net none`, or any guest with a vsock device) has an SSH server
on its vsock, which its host alone reaches. `podssh ssh -J HOST
vsock://[user@]CID[:PORT]` reaches it through that host:

- The guest is a later host of the chain, the destination or a later hop
  of `-J`, port 22 by default (systemd's sshd listens there in a guest).
  podssh asks the hop before it for a `direct-tcpip` channel to the host
  `vsock/CID`, systemd's spelling (`systemd-ssh-proxy`), which
  `vsock/CID[:PORT]` gives too; no DNS name and no address can be it. The
  session, its pty and its `-L`, `-D` and `-R` run inside that channel, as
  behind any jump host (`crates/podssh-ssh/src/guest.rs`).
- The jump host must be `podssh serve --allow-vsock` on Linux (see
  `podssh serve`). A stock sshd reads `vsock/CID` as a name and refuses
  it; the line then says what opens a guest (exit 255). Where the jump
  host is `podssh serve`, its own words follow the code's (T-1111).
- `podvm://[user@]BOX[:PORT]` names a box of podvm on the jump host, port
  22 by default, and goes on the wire as `podvm/BOX`. The jump host must
  be `podssh serve` with podvm on its PATH, and no flag: serve finds the
  box's link with `podvm inspect` and opens it (podvm's contract, its
  answer to COORD-163; see `podssh serve` below). A stock sshd reads
  `podvm/BOX` as a name and refuses it; the line then says what opens a
  box.
- Refused before anything connects (64): a guest as the first host,
  which this host would dial (`podssh ssh vsock://3` with no `-J`); a CID
  of 0 (the hypervisor's), 4294967295 (the wildcard) or not a number; a
  port of 0 or past 65535; a name of a box that is not a letter or a digit,
  then letters, digits, `-`, `_` and `.`.
- The host key is recorded under `vsock/CID`, or `[vsock/CID]:PORT` off
  port 22, and the blocks of `ssh_config` for `vsock/*` apply. A CID is
  the jump host's: two jump hosts with a guest of the same CID share the
  name, so `HostKeyAlias` tells them apart.

Tested in `crates/podssh-cli/tests/jump_vsock.rs`: the refusals before
anything connects; OpenSSH's `-W vsock/1:PORT` through `podssh serve
--stdio --allow-vsock` to a listener on the vsock's loopback, and refused
without the flag; and `podssh ssh -J` through `podssh serve --listen
--allow-vsock` to `podssh serve --stdio` behind that listener. A host
with no `vsock_loopback` says that the last two did not run. The box of
podvm is tested in `crates/podssh-cli/tests/jump_podvm.rs`, with a
stand-in of podvm (a script on serve's PATH, and Unix sockets in the
place of the box's links): OpenSSH's `-W podvm/BOX:PORT` through `podssh
serve --stdio` to each port, and each fault's reason; and `podssh ssh -J`
through `podssh serve --listen` to the box's sshd.

## Shadowsocks servers: `--shadowsocks FILE`

T-373, GitHub #62: a Shadowsocks server takes a target in an address header
and dials it, as the relay's forward path does, with a key in place of a
token. `--shadowsocks FILE` makes the servers of FILE the road, in place of
the relay, for `ssh`, each command that reaches its server as `ssh` does,
and `proxy`:

- FILE is private, as a pair file is: a regular file of the user that
  others cannot read (78 otherwise). Each line is an `ss://` URI of SIP002
  (`ss://USERINFO@HOST:PORT#TAG`, USERINFO `method:password` in base64url or
  percent-encoded; the older form, all of it in base64, is read too), or
  `subscription https://URL`; `#` starts a comment. A line that cannot be
  read is refused by its number, never its text, as it holds a password. The
  URI comes from a file and never from the command line, where argv would
  show the password.
- The AEAD form alone: `chacha20-ietf-poly1305`, `aes-256-gcm` and
  `aes-128-gcm`, written in podssh-ws with the ciphers of podssh's own TLS
  (`pod_egress::shadowsocks` of PodUtils/podcrates): a salt, then chunks, each the
  payload's length sealed on its own and the sealed payload; the master key
  by `EVP_BytesToKey` with MD5, each stream's key by HKDF-SHA1 with
  `ss-subkey`; the nonce a counter of 12 bytes, little-endian, that each seal
  and each open takes. And Shadowsocks 2022 (SIP022, T-492):
  `2022-blake3-aes-128-gcm`, `2022-blake3-aes-256-gcm` and
  `2022-blake3-chacha20-poly1305`, whose key is a pre-shared key of 16 or 32
  bytes in base64 (`shadowsocks/sip022.rs`): each stream's key by BLAKE3's
  `derive_key` with the context `shadowsocks 2022 session subkey`; the
  request's fixed header (its type, the timestamp, the length of the next)
  and its variable header (the address and 1 to 900 bytes of random
  padding); the response's fixed header, whose type, timestamp (30 s at most
  from this host's clock, which the refusal names) and request's salt are
  checked. A key of several users (`iPSK:uPSK`, SIP023) and a key that
  names a plugin, another program, are refused by name (78).
- The servers are tried in the order of the file, as the relay hosts are:
  TCP to the server, through `HTTPS_PROXY` when one is set, then the salt and
  the target's address in the first chunk. `ssh` waits 10 s for the server's
  salt and first chunk, as the SSH server behind it speaks first; a server
  that is silent, closes, or whose chunk does not open gives way to the
  next. Silence names the proxy as the likely cause when one carried the TCP
  (T-317's wording), else the password or the method. `proxy` takes a server
  that says nothing for 3 s, as a pipe's client may speak first.
- A subscription is fetched through the proxy over TLS, with podssh's trust,
  at most 1 MiB: lines of `ss://`, the same in base64, or SIP008's JSON;
  other schemes are counted and passed over. Its list is kept in the cache as
  `shadowsocks-HASH.json` (mode 0600, under a hash of the URL), read for a
  day, and fetched again when each kept server failed. At most 16 servers of
  a list are tried. A line shows a subscription by its host alone, as its
  path may hold the provider's token.
- An Outline access key (T-493): `ssconf://HOST[:PORT]/PATH` (read as
  `https://`, as Outline's client reads it) or `key https://URL`, with a
  name after `#`. It is fetched and kept as a subscription is (a file of its
  own in the cache, as a key and a list of one URL are two), and its body is
  one server: an `ss://` link, JSON with `server`, `server_port`,
  `password` and `method`, or the YAML of Outline's configuration
  (`transport`, `tcpudp`'s `tcp` part or a `shadowsocks` one, with `cipher`,
  `secret` and `endpoint`: `HOST:PORT`, a `websocket` with its `wss://` URL,
  or `first-supported` with its `options`, the first that podssh reads). A
  reader of the subset of YAML that the keys use
  (`yaml.rs` of `pod_egress::shadowsocks`, PodUtils/podcrates): block mappings and lists,
  plain and quoted scalars, comments, anchors; flow collections, block
  scalars, tags and merge keys are refused by name. A salt's `prefix`, a
  WebSocket with an `endpoint` of its own, and Outline's other types are
  refused by name; the UDP part is not read.
- Shadowsocks in a WebSocket (`ws.rs` of `pod_egress::shadowsocks`, PodUtils/podcrates), as
  outline-ss-server's listener `websocket-stream` serves it behind a TLS
  front: podssh's WebSocket to the `wss://` URL (TLS checked for its host,
  through `HTTPS_PROXY`), then the same stream in binary messages, as the
  Outline SDK's client writes it. A 404 names a path that is not the
  server's, another refused upgrade its status, and a closed or silent
  stream the key; no line shows the URL's path, often the server's secret.
  `ws://` goes to this host alone.
- A run has one road: `--relay-host`, `--relay-failover`, `--direct`,
  `--forwarder`, `-4`, `-6` and a destination with a road of its own are
  refused beside it (64). The host key of SSH protects the session, as on
  each road.
- `podssh doctor --shadowsocks FILE` gives a line for the first server: the
  TCP, the salt and the first chunk with their time, then GitHub's published
  host key on `github.com:22` through it.
- A published key is shared with strangers, has no operator who answers for
  it, and changes: podssh names no server and no list, and its tests use
  servers that podssh did not write on the loopback, never a public one.

Tested against `ssserver` and `sslocal` of shadowsocks-rust
(`crates/podssh-cli/tests/shadowsocks_cli.rs`), and against a codec written
from the specification with known answers that OpenSSL computed
(`shadowsocks.rs` of the tests of `pod-egress`, PodUtils/podcrates). The access keys and the WebSocket are tested
against a stand-in of outline-ss-server's listener in the same test, and
against outline-ss-server's own release behind nginx by
`scripts/interop-outline.sh` (`.github/workflows/outline-interop.yml`),
whose target is GitHub's SSH endpoint, as the server dials no private
address.

## A forward proxy over TLS: `--via URL`

T-439, the operator's ruling Q66: a standard forward proxy that the user
runs over TLS (Caddy with forwardproxy, squid's `https_port`, h2o) is a road
with no relay. `--via https://[USER@]HOST[:PORT]` makes it the road, in
place of the relay, for `ssh`, each command that reaches its server as
`ssh` does, `proxy`, `pipe` (its `tcp:` and the first hop of `ssh:`) and
`doctor`, which checks it:

- podssh dials the proxy as it dials the relay, through `HTTPS_PROXY` when
  one is set (by its name, as the host's proxy resolves it), then TLS checked
  for HOST with podssh's trust (`--ca-file`, `SSL_CERT_FILE`, the stores).
  The port is 443 when none is named. A scheme other than `https://`, a
  path, a query and a password in the URL are refused (64).
- ALPN offers `h2`, then `http/1.1`, and the proxy chooses
  (`PODSSH_VIA_HTTP=1.1` or `2` offers one alone). On HTTP/2 the tunnel is
  a CONNECT of RFC 9113, section 8.5: `:method CONNECT` and `:authority
  HOST:PORT`, no `:scheme` or `:path`; its DATA frames carry the bytes, and
  END_STREAM is the half-close. The connection is kept for the run, so that
  the sessions of `podssh each` are streams of one connection; `-v` says
  whether a session took a new connection or shared one. A proxy that resets
  the CONNECT on HTTP/2 gets HTTP/1.1 on a connection of its own, and `-v`
  says why. A reset with `CONNECT_ERROR` is the proxy's word that the target
  failed, and nothing is tried again.
- On HTTP/1.1, `CONNECT HOST:PORT HTTP/1.1` with `Host` and `User-Agent`,
  and the answer's head read a byte at a time, so that the target's first
  bytes stay in the tunnel.
- The credentials are Basic, from `--via-auth-file FILE` or
  `PODSSH_VIA_AUTH_FILE`: a regular file of the user that others cannot
  read (78 otherwise), one line, `USER:PASSWORD`, or the password alone when
  the URL names USER. A URL that names a user with no file is refused (64).
  On HTTP/2 the header is sensitive, so HPACK never indexes it. No message
  shows the line.
- A `407` is said with its words: the schemes of `Proxy-Authenticate`, and
  whether podssh sent credentials or none, with the flag to give them
  (77, as `proxy` exits for a refusal of the proxy's; 403 too).
- `PODSSH_VIA` names the proxy where the command line names no other road
  (`--relay-host`, `--relay-failover`, `--forwarder`, `--shadowsocks`);
  beside `PODSSH_RELAY` or `PODSSH_FORWARDER` it is refused (78). A run has
  one road: `--via` beside one of those flags, `--direct`, `-4`, `-6` or a
  destination with a road of its own is refused (64).
- `podssh doctor --via URL` gives a line in its section `via`: the host's
  proxy that carried the TCP, if one did, the version of HTTP that the
  proxy chose and the time of its CONNECT, then GitHub's published host key
  on `github.com:22` through it.

Tested against stand-ins on the loopback, h2's own server for HTTP/2
(`crates/podssh-ws/tests/via.rs`), and against Caddy with forwardproxy and
squid over TLS in containers, through a plain squid as the host's proxy
(`scripts/interop-via.sh`, `.github/workflows/via-interop.yml`).

## VLESS servers: `--vless FILE`

T-440, the operator's ruling Q66: a VLESS server that the user runs
(Xray-core, shoes, sing-box) takes the target from a short header and dials
it, so it is a road with no relay. `--vless FILE` makes the servers of FILE
the road, in place of the relay, for `ssh`, each command that reaches its
server as `ssh` does, `proxy` and `doctor`, which checks each:

- FILE is a regular file of the user that others cannot read (78
  otherwise), as a pair file: a share link on each line, as panels and
  Xray-core's clients give them,
  `vless://ID@HOST:PORT?type=ws|xhttp&security=tls|none&sni=&host=&path=&mode=#TAG`;
  `#` starts a comment. The ID is a UUID (the dashes optional), or a word of
  1 to 30 bytes, which is UUIDv5 of it under the zero namespace, as
  `XTLS/Xray-core:common/uuid/uuid.go` maps it. No message shows a line or an
  ID: a refusal names the line's number.
- VLESS's request (`header.rs` of `pod_egress::vless`, PodUtils/podcrates): the version 0,
  the ID's 16 bytes, no add-ons, the command TCP, the port, then the address
  (a type byte: 1 IPv4, 2 a name, 3 IPv6). The server's answer is the
  version and its add-ons, sent with the target's first bytes; a server that
  refuses the ID, or cannot reach the target, ends the session with none.
- `type=ws`: TLS to HOST:PORT through `HTTPS_PROXY` when one is set,
  checked for `sni` (else `host`, else HOST), then the upgrade at `path` with
  `host` in `Host`, and the stream in binary messages; the request rides the
  first, with no early data in a header. A refused upgrade says that
  `type=xhttp` passes where the upgrade does not.
- `type=xhttp`: XHTTP on HTTP/2, `h2` chosen by ALPN (or HTTP/2 with no TLS
  for `security=none`), each request with the padding that the server
  checks, `Referer` with a query `x_padding=` of 100 to 1000 `X`.
  `mode=packet-up` (and `auto`, as Xray-core's client takes it with TLS): a
  streamed GET of `PATH/SESSION` down, and a POST of `PATH/SESSION/SEQ` for
  each chunk up, one at a time, at most 1,000,000 bytes each; `stream-up`: the
  same GET, and one streamed POST up; `stream-one`: one POST to the path,
  its body up and its answer down. A streamed upload says
  `Content-Type: application/grpc`. A server, or a front end that ends TLS
  on the way, that chooses HTTP/1.1 (or refuses HTTP/2 with no TLS) gets
  packet-up and stream-up over HTTP/1.1 on two connections to it (Q67,
  T-456): the GET on the first, its body streamed as it comes (chunked,
  by its length, or to the connection's end), and on a second connection,
  opened only then, the POSTs of packet-up with their lengths, one at a time
  on a kept connection that is dialed again when the server closes it, or
  stream-up's one chunked POST; `-v` and `doctor` say "on two connections".
  `stream-one` is refused there (`proxy` exits 78, and `ssh` 255, as for
  each first hop that it does not reach): Go's server reads a request's
  whole body before it answers on HTTP/1.1.
- The link's `extra` (JSON of `xhttpSettings`) gives `headers`,
  `xPaddingBytes`, `noGRPCHeader`, `scMaxEachPostBytes` and `mode`; a key that
  only paces or pools Xray-core's own client is passed over, and each other
  key is refused by its name unless it holds its default.
- A flow (`xtls-rprx-vision`), REALITY, VLESS's encryption and `type=tcp`
  are refused (78) by their names.
- The servers are tried in the order of the file. An SSH session waits up to
  10 s for VLESS's answer, which comes with the server's version line; a
  pipe of `proxy` takes the stream after 3 s of silence, as its client may
  speak first. Xray-core holds a session to a private address with no word
  for a VLESS inbound, unless the `finalRules` of its `freedom` outbound
  allow it (`proxy/freedom/freedom.go`), and the line of the wait says so. A run has one road: `--vless` beside `--relay-host`,
  `--relay-failover`, `--forwarder`, `--shadowsocks`, `--via`, `--wstunnel`,
  `--direct`, `-4`, `-6` or a destination with a road of its own is refused
  (64).
- The first write that carries data is one write of 3,333 bytes
  (`pod_egress::coalesce`, PodUtils/podcrates), padded where the request is
  short and recorded as short. Over XHTTP the request's head and its first
  data are that write; over a WebSocket it is the upgrade head alone, because
  Xray-core's gorilla server refuses a frame before the handshake, and
  VLESS's request follows in the first binary message. `-v` and `doctor`
  name the size, the short write and which of the two shapes applies.
- `--early-data WORD` (`0rtt`, `1rtt` or `off`; default: `off`, or the
  word of `PODSSH_VLESS_EARLY_DATA`) offers early data where the link's `ed`
  names a size: `0rtt` announces it while the nonce is new, and a nonce that
  this process used inside 10 minutes is refused, with the same session at
  1-RTT; `1rtt` takes that fallback from the start. The nonce never goes in a
  line or a log. The flag goes with `--vless`; without it the run is refused
  (64).
  A word of the flag that is none of the three is refused (64) in the
  flag's name; the same word in the variable is 78, in the variable's name.
- `podssh doctor --vless FILE` gives a line in its section `vless` for each
  server, and for each mode where a link says `auto`: the transport that
  carried it, the time of VLESS's answer, the first write's size and whether
  it was short, then GitHub's published host key on `github.com:22` through
  it. A link of `stream-one` over HTTP/1.1 is refused (78) with the reason
  Go's server gives: it reads a request's whole body before it answers, and
  a session's body never ends.

Tested against stand-ins on the loopback, h2's own server for XHTTP and
a stand-in of HTTP/1.1 alone (`vless.rs` of the tests of `pod-egress`, PodUtils/podcrates), and against Xray-core and shoes in
containers, through a plain squid as the host's proxy and behind nginx,
which does not pass the upgrade (`scripts/interop-vless.sh`,
`.github/workflows/vless-interop.yml`).

## A wstunnel server: `--wstunnel URL`

T-441, the operator's ruling Q66: a server of erebe/wstunnel that the user
runs (`wstunnel server wss://[::]:443`), one static binary that takes the
destination from its client, is a road with no relay.
`--wstunnel wss://HOST[:PORT]` makes it the road, in place of the relay, for
`ssh`, each command that reaches its server as `ssh` does, and `proxy`. The
protocol is read in wstunnel's source at v11.1.0, and at v10.0.1 and v9.7.4
for the versions before it (`pod_egress::wstunnel` of PodUtils/podcrates):

- podssh dials the server as it dials the relay, through `HTTPS_PROXY` when
  one is set, then TLS checked for HOST with podssh's trust (`--ca-file`,
  `SSL_CERT_FILE`, the stores); `ws://` has no TLS. The URL takes no path,
  no query and no user (64); `https://` and `wts://`, wstunnel's HTTP/2 and
  WebTransport, are refused with the scheme that the same server takes,
  as each server serves its WebSocket and its HTTP/2 on one port.
- The upgrade is `GET /PREFIX/events`, with
  `Sec-WebSocket-Protocol: v1, authorization.bearer.JWT`. The JWT's claims
  are those of wstunnel's client: an id (a UUID of version 4), the protocol
  `{"Tcp":{"proxy_protocol":false}}`, the host (an IPv6 one in brackets)
  and the port. It is signed with HS256 and the key that wstunnel 9.1 to
  10.0 check, a constant of its public source; 10.1 and later check no
  signature, so the one token serves 9.1 to 11. A server of 9.0 or before
  reads the protocol `Tcp` with no field, and cannot read it.
- What the server checks of a client comes from `--wstunnel-secret-file
  FILE` or `PODSSH_WSTUNNEL_SECRET_FILE`: a regular file of the user that
  others cannot read (78 otherwise), with `path-prefix PREFIX` (the prefix
  that the server's restriction holds as its secret), `credentials
  USER[:PASSWORD]` (Basic, as wstunnel's own client encodes it) or
  `authorization VALUE` (the header as it is), for a restrictions file that
  matches `Authorization`; or one line, the prefix alone. With no file,
  podssh is the client of wstunnel's defaults: the prefix `v1`. A secret
  over `ws://` goes to this host alone (64). No message shows a line of the
  file; one names it by its number.
- The server dials the target before it answers. Its 101 names the
  subprotocol `v1`; one that does not is no wstunnel server that podssh
  speaks to, and is said so (69). Each refusal is a 400 whose body names no
  cause: "Invalid request" from 10 on, "Invalid upgrade request" before.
  podssh quotes it and says what it means in that version: a path prefix or
  an `Authorization` that the server does not take, a target that its
  restrictions do not allow, or one that it could not reach, and that its
  log names which; or, from 9, a server too old for the token (77, as a
  refusal of the server's; a 401 or 403 of a server in front of it too).
- The bytes go in binary frames, each masked with a key of zero: wstunnel's
  server takes a payload without its mask unless it runs with
  `--websocket-mask-frame` (fastwebsockets 0.10 applies a mask on reads
  only when told), so a fresh key would change each byte, and a key of
  zero reads the same either way. The mask bit stays set, as RFC 6455 asks
  of a client; the bytes are SSH's, or TLS's under `wss://`.
- `PODSSH_WSTUNNEL` names the server where the command line names no other
  road (`--relay-host`, `--relay-failover`, `--forwarder`, `--shadowsocks`,
  `--via`, `--vless`); beside `PODSSH_RELAY`, `PODSSH_FORWARDER` or `PODSSH_VIA` it is
  refused (78). A run has one road: `--wstunnel` beside one of those flags,
  `--direct`, `-4`, `-6` or a destination with a road of its own is refused
  (64).
- `podssh proxy --wstunnel URL HOST PORT` carries the pipe; the end of stdin
  sends no Close, as a Close is no half-close, and the server's Close ends
  the pipe once the target closed.

Not taken (T-441's Decision): wstunnel's HTTP/2 and WebTransport, a check
of `doctor`, and `pipe`'s `tcp:`. Tested against stand-ins on the loopback
that read a client as wstunnel's server does
(`crates/podssh-ws/tests/wstunnel.rs`), and against wstunnel's own server
of the pinned release in a container, with OpenSSH's sshd as the target
(`scripts/interop-wstunnel.sh`, `.github/workflows/wstunnel-interop.yml`).

## A chisel server: `--chisel URL`

T-490, the operator's ruling Q66: a server of jpillora/chisel that the user
runs (`chisel server --port 443 --auth USER:PASS`), one static binary that
takes the destination from its client, is the road in place of the relay.
`--chisel https://HOST[:PORT][/PATH]` makes it the road for `ssh`, each
command that reaches its server as `ssh` does, and `proxy`; `PODSSH_CHISEL`
names it where the command line names no other road.

- podssh opens the WebSocket to it with the subprotocol `chisel-v3`, through
  `HTTPS_PROXY` when one is set, its TLS checked for HOST with podssh's
  trust (`--ca-file`); `http://` goes to this host alone (64).
- Inside, SSH as chisel's client speaks it: the version
  `SSH-chisel-v3-client`, the password of `auth USER:PASSWORD`, the
  server's key checked against `fingerprint BASE64` when the file names
  one, the global request `config` with the one remote, then a channel
  `chisel` to the first hop for each session, the sessions of one run on
  one connection; chisel's `ping` each 25 s.
- `--chisel-auth-file FILE` (`PODSSH_CHISEL_AUTH_FILE`): a private file of
  `auth USER:PASSWORD` and `fingerprint BASE64`; never the URL or argv.
- The refusals: a 404 "Not found" in chisel's words (69); a wrong password,
  a key that is not the file's fingerprint, and a target that the server's
  authfile does not allow (77).
- russh's client opens a channel of a type of its own with
  `vendor/patches/russh/0005-channel-open-raw.patch`.

## Trojan servers: `--trojan FILE`

T-491, the operator's ruling Q66: a Trojan server that the user runs
(trojan-gfw, trojan-go, Xray-core, sing-box), behind a real certificate on
port 443, takes the destination from its client and is the road in place of
the relay. `--trojan FILE` makes it the road for `ssh`, each command that
reaches its server as `ssh` does, and `proxy`.

- FILE is private (as a pair file): a share link on each line,
  `trojan://PASSWORD@HOST[:PORT]?type=tcp|ws&sni=&host=&path=#TAG`, tried in
  order; the password never goes to argv, a log or a message, and podssh
  keeps only the hex of its SHA-224.
- `type=tcp` (the default): Trojan's request is the first bytes of TLS to
  HOST:PORT; `type=ws`: the first message of a WebSocket over TLS at the
  path, where a CDN or a front end serves other paths. TLS goes through
  `HTTPS_PROXY` when one is set, checked for `sni` with podssh's trust
  (`--ca-file`).
- Trojan has no answer: a session waits up to 10 s for the target's first
  bytes (SSH's version line), and a pipe takes the stream after 3 s of
  silence. A wrong password gets the server's fallback, an HTTP server,
  whose `HTTP/` line is said (77); a server with no fallback ends the
  session, said as such.
- Refused by name (78): a flow, REALITY, `security=none`, `allowInsecure`,
  another `type`. `fp` and `alpn` pass: a Trojan server does not read the
  ClientHello.
- Trojan's UDP associate (command `0x03`) is not spoken: this client carries
  TCP to a target and no UDP path. `podssh doctor --trojan` states both
  controls by name, from `trojan::capability()`, and makes no connection.

## Hysteria 2 servers: `--hysteria FILE`

T-580, the operator's ruling Q82: a Hysteria 2 server that the user runs
(`apernet/hysteria`) dials the destination over QUIC, and to one with no
credential it is an HTTP/3 web server. Where UDP passes, `--hysteria FILE`
makes it the road for `ssh`, each command that reaches its server as `ssh`
does, and `proxy`; `doctor --hysteria FILE` checks each server.

- FILE is private (as a pair file): a share link on each line,
  `hysteria2://AUTH@HOST[:PORT]/?sni=&pinSHA256=&insecure=&obfs=salamander&obfs-password=#NAME`
  or `hy2://`, tried in order; AUTH and Salamander's password never go to
  argv, a log or a message.
- A probe first (T-400's packet, of `pod-quic`): one QUIC packet of a
  reserved version to the server's port, three times within 1.5 s, which a
  server of QUIC answers with a Version Negotiation. No answer: the road
  ends at once, with a line that UDP does not reach the server (69), and no
  QUIC handshake waits its 5 s. No HTTP proxy carries UDP: a server whose
  host has a proxy of `HTTPS_PROXY` is not tried (69), as the quick
  tunnel's QUIC; `NO_PROXY` with its host lets UDP go straight to it.
- QUIC on `pod-quic`'s noq with podssh's provider, TLS 1.3 with the ALPN
  `h3`, checked for `sni` with podssh's trust (`--ca-file`), or by
  `pinSHA256`: the server's own certificate alone, by the SHA-256 of its DER.
  Under `PODSSH_ECH=strict` a server whose `sni` is a dotted name (no
  address) is not tried, and nothing is sent (69): QUIC's hello is never sealed.
  Then HTTP/3's control stream and `POST /auth` (QPACK's static table, the
  status read in Huffman's code of digits): any status but 233 is a
  credential that the server did not take (77). Each session is its own
  connection, its stream the TCP request `0x401` and the server's answer,
  whose message is said when the server could not reach the target (69).
- Salamander (`obfs=salamander`) wraps each datagram, the probe's too.
  Refused by name (78): `insecure=1` with no pin, several ports (port
  hopping), `obfs=gecko`, `ech`, `hysteria2+realm://`.
- The code is in `podssh-ws`'s `hysteria/` (feature `quic`, on in each
  build) until `pod-egress` of PodUtils/podcrates is taken (Rule Q3).

## Going to the background: `--detach` and `-f`

T-380, after the study of `docs/detach.md`: a run that must outlive its
call goes to the background by podssh itself, where `&` and `nohup` fail
(a closed pty's SIGHUP, a background job's read of the terminal, a caller
that reads its pipes to their end or kills their holder's group, a busybox
with no `nohup`).

- `podssh ssh -f` (`--detach`, or `ForkAfterAuthentication yes`), with a
  command or `-N`, as OpenSSH's `-f`; a shell or `-W` is refused (64). Ready
  once the request went: after the login, with `-L`, `-D` and a control
  socket bound before it. A command reads no stdin (`-n`), and its output
  goes to the log.
- `podssh pipe --detach`, with a listening side whose other side is not
  stdio: ready once it listens.
- `podssh node --detach`: ready once the node is online (a quick tunnel's,
  once registered; the iroh road's, once its ticket is said); with no
  `--install`, `--uninstall` or `--temporary`. For a node that must
  outlive a logout or a reboot, `--install`.

How: the parent starts this program again (`/proc/self/exe`, which runs
this image even when `podssh update` replaced its file, else the path that
the system gives, else the name that started it), with the word
`--detach-child` first, its stdout a pipe back, and its stdin and stderr the
caller's. The child closes each descriptor from 3 up and resets its signals
at its start, then runs the command as in the foreground: its prompts (a
password, a passphrase, a host key) use the caller's terminal. At ready it
sends stdin to the null device and stdout and stderr to its log, leaves the
terminal and its session (`setsid`, SIGHUP ignored; on Windows it frees the
console that it shared, out of the caller's job where the job allows it,
and a console program that it starts later opens no window), and says so to
the parent, which prints the child's pid and log
and exits 0. A child that ends first gives the parent its code, its lines
already on the caller's stderr; Ctrl-C before ready reaches both.

- The title (T-1157): the child shows a neutral name, `pod-agent`, in
  `comm` and in the command line, never `podssh` or the words of the run,
  so that a monitor that ends each process whose name holds `ssh` leaves it
  be. `PODSSH_TITLE` or the settings file's `Title` (1 to 15 letters,
  digits, `-`, `_` or `.`) change it; `off` keeps the name that started
  podssh. Linux: `pod_enter::title::hide` rewrites the command line and
  `comm`, with `prctl(PR_SET_NAME)` for `comm` alone where it refuses.
  Other Unix (macOS): the child's `argv[0]` is the title, and the words after
  it stay in `ps`. Windows: the image name is the file's; nothing is set.
  `podssh detached list` and `status` find the run by its lock and pid, not
  by its name, and `status` prints `title:` (`none`, or the title with what
  it could set). `ps` shows the title, not podssh: that is the point.
- The log: `detached/VERB-PID.log` in the cache (mode 0600, in a directory
  of mode 0700), cut back past 1 MiB, its earlier part in `.log.1`; none
  with `PODSSH_CACHE_DIR=none`. The cut renames the log and puts a new file
  in place of stdout and stderr (`dup2`; on Windows `SetStdHandle`), so the
  lines written meanwhile go to `.log.1`, where a copy and a cut lost them
  (T-397); a supervisor of `--restart` alone cuts the log that its runs
  share, and each run takes the new file within a minute. Where the rename
  fails, the copy and the cut of before.
- Each start of `--detach` or `-f` removes the files of `detached/` older
  than 30 days whose run runs no more: no lock of the name is held, and the
  process of a log's pid is gone (T-397).
- At ready the run leaves the caller's working directory, which an unmount
  would refuse, for the root (on Windows the system drive's), unless a word
  of the run may still need it: a relative path of this host (a separator,
  a leading `.`, a name of a file there, or the value of a flag that takes a
  file), or a command that runs here (`exec:` of `pipe`, `ProxyCommand`,
  `LocalCommand`, `KnownHostsCommand`). In doubt it stays (T-397).
- Where a sandbox has no `/dev/null`, the run's stdin is a pipe whose writer
  is closed, and with no log its outputs a pipe whose reader is closed; it
  ended with 75 before (T-397). A supervisor's runs take the same.
- Refused as the first process of a namespace (69), which ends with it.
  Named first, as they may still end the run: a unit of systemd
  (`INVOCATION_ID`), WSL (`WSL_DISTRO_NAME`), Termux (`TERMUX_VERSION`), and
  a namespace whose first process is `bwrap`.
- A CI's job ends the run at the job's end: podssh touches no variable by
  which a CI finds its processes (`RUNNER_TRACKING_ID`, `BUILD_ID`,
  `JENKINS_NODE_COOKIE`).
- A login session's scope of systemd, where logind kills a session's
  processes at logout: at ready the run asks the user's systemd, over
  D-Bus, for a scope of its own, `podssh-detached-PID.scope`, as tmux
  does (T-381, Q61); `PODSSH_SYSTEMD=no` asks nothing, `yes` asks outside a
  session too. The user's last logout still ends it where lingering is
  off, as it ends the user's systemd (`loginctl enable-linger`), and its
  log says so.

**`--restart`** (T-390, from the study of the daemonizer d-mon): a server
that only a detached tunnel reaches is locked out when the run ends, by a
crash, an abort or the OOM killer. With `--restart` beside `--detach` (or
`-f`), the parent starts a small supervisor in the child's place
(`--detach-supervise` first, a form that podssh alone writes), which starts
the child, passes on its prompts, lines and ready, then leaves the terminal
itself; the parent prints the supervisor's pid, the run's, and the log.
The supervisor holds no runtime and no connection. Once the run was ready,
it starts the run again after each end, with the relay's backoff (1 s
doubling to 30 s, jittered), the count reset after a run of 30 s, and it
never gives up; it does not restart after 64, 77 or 78, which a new start
would repeat, nor after its own SIGTERM or SIGINT, which it passes to the
run (SIGKILL after 10 s). A restarted run has no terminal: its stdin is the
null device, and its lines go to the same log, each restart a line. A run
that ends before its first ready ends the supervisor with its code, as
without `--restart`. Not adopted from d-mon: PDEATHSIG (a supervisor that is
killed leaves the run going), a cap of restarts over the run's whole life,
and a restart before the first ready. After 5 runs in a row that end within
10 s of their start, it starts the binary that `podssh update` kept,
`podssh.prev` (T-396), where it runs here. Without `--detach` it is refused
(64).

**The heartbeat** (T-394): a run that hangs (a deadlock, a stopped process,
a runtime that no longer polls) stays alive to each check, and serves
nothing. Each run that a supervisor starts sets the time of
`detached/NAME.alive` each 10 s, from a task of its own runtime, which runs
only while the runtime polls; the supervisor reads it each 10 s, and ends a
run whose file has not changed for 90 s (SIGTERM and SIGCONT, as a stopped
process acts on SIGTERM only once it goes on; SIGKILL after 10 s), with a
line, then starts it again. It compares the file's times with each other,
never with its clock, so a clock that jumps ends no run; and it watches a
run only once it has seen it beat, so a run that cannot set the time (no
cache) is never ended for it, with a line: a run ended each 90 s would lock
its server out. It sets the file's time, not its bytes, which a full disk
still takes. `podssh detached status` shows the age of the last beat.

**`--detach-name NAME` and `podssh detached`** (T-392, from the same
study): a run in the background holds the lock of its name,
`detached/NAME.lock` in the cache, from before its connection to its end;
with `--restart` its supervisor holds it, so that each restart keeps it,
and each run that the supervisor starts holds `NAME.run.lock`, so that a
run whose supervisor died still holds its name. A second start of a name
that runs (a cron line, a unit, a person) refuses with 75 before it
connects, and names the pid that runs, where it would start a second copy
that the relay refuses for a node of the same pair (409) and that a `-R`
forward meets as a port in use. With no `--detach-name`, the name is the
verb and the holder's pid (`ssh-4242`), which no other running run has, so
a run with no name is never refused. The kernel lets a lock go when its
process ends, however it ends (`flock`, or `LockFileEx` on Windows, as
`File::try_lock` takes them), so no stale file keeps a name taken; with no
cache (`PODSSH_CACHE_DIR=none`) there is no lock, a line says so, and the
run goes on. Beside the lock, `NAME.json` records the run: its pid, the pid
of a supervisor's run, its words, its log and its start; and, as the run
exits, the time of its end and its exit code, which `status` and `list`
show (T-1007; a run that was killed writes neither). A record that cannot
be read is listed and said as unreadable (T-1006).
`podssh detached list` writes a line for each run (its name, its state, its
pid, its words); with none, stdout stays empty and one line on stderr says
that no run is known and names the directory read, none with `-q`; `list
--json` writes one object, `runs` (`[]` for none) and `dir` (T-506).
`status NAME` writes its fields, with 0 when it runs and 69 when
it does not; `stop NAME` sends SIGTERM to the holder of the name, then
SIGKILL after 10 s to each holder still there, the supervisor first (on
Windows `TerminateProcess` at once, the supervisor first), and exits 0 once
each lock is free. Each trusts the locks, never a pid alone: a record stays
after its run ended, and the system gives its pid to another process; a pid
is signalled only while its run's lock is held, and it is the pid that the
holder wrote. The same lock now guards the socket of `podssh session`: two
starts of one name could both find its path free, and the second, whose
bind failed, removed the first's socket; its daemon holds `NAME.sock.lock`
for its life, and a second one is refused (69). On Unix the daemon that ends
removes the file while it still holds it (T-1225; T-1068 kept it): a
start that opened the file before then holds a file with no name, finds
that the path names another file, and tries again, so no two daemons
hold one name.
Elsewhere, and after a kill, the file stays and the next start takes
it; `list` reads only `NAME.sock`.
On Windows the supervisor's end leaves the run; it has no signal to pass.

## `podssh each`

Replace HOSTS with `--hosts-file FILE` (one list per line, blank lines and # comment lines ignored, 1 MiB
maximum), `--hosts-file -` for stdin, `--all` for literal ssh_config names (optionally `-F CONFIG`), or
`--home DIR --all` for mux machines. Put `--` before the command. Mux uses the registered login and the
exchange of mux exec, with no fallback to a new login. Its destination is the machine name.

`--watch SECONDS HOSTS [-- COMMAND]` reuses each login. An unreachable host gives `machine.silent` once,
recovery `machine.back`. Failed logins back off from at least one second to the longer of one minute and the polling interval. Each host reports a changed Linux boot id `machine.restarted`. `--disk-limit PERCENT` gives
`disk.full` on first reaching the threshold for /, including at startup. A change from the previous command
exit gives `command.changed`. Command output is discarded. Samples have 30 seconds by default, adjustable
with `--host-timeout`. Stop with Ctrl-C or `--timeout`. `--jsonl` writes each change. Only `--hook PROGRAM`
starts a local program with event and host as arguments and the JSON in PODSSH_EVENT.

`--host-timeout SECONDS` covers login through session end. `--timeout SECONDS` covers the run including the
queue. Both accept fractions. Expiry gives 255 and failure `host-timeout` or `timeout` for an active host.
Queued hosts have null exit. `--jsonl` flushes one host object per line as it ends. As with mux exec, `sent`
means the command may have gone out. A known status or signal ends it with null `kind`. Otherwise `kind` is
`unknown` after submission (it may still run), or `retry` or `refused` before it. No command is replayed.

Both `each` and `run` take `--script FILE HOST -- ARGS...`. The arguments are literal. The script goes
unchanged to sh or the interpreter named after #! (words separated by whitespace, reading from -). NUL is
refused. CRLF warns unless converted with `--lf`. `--stdin FILE` feeds the command on every host. Each file
may hold 16 MiB. A script starts after its upload completes. With separate stdin the host needs sh, mktemp -d, rm, cat, wc, head -c, tail -c and /dev/fd.

`podssh each [OPTIONS] HOSTS [--] COMMAND...` runs one command on each host
of a list (T-183, `crates/podssh-cli/src/each/`). It is a verb of its own:
`podssh ssh` keeps the command line and the exit codes of OpenSSH for one
host, and a list of hosts changes both.

- **The hosts** are a comma list of `[user@]host[:port]`, each named in the output as it is written; a
  blank or a tab parts no hosts here (T-504): `'a b'` is refused with 64, and the refusal gives `a,b`.
  A host named twice runs once. Each one is resolved as `podssh ssh` resolves a destination, with the
  `Host` blocks of `ssh_config` for that host, before anything connects: a bad host fails
  the whole run with 64, and nothing has run anywhere.
- **Nodes** (T-708): a host can be a node, `node://[user@]NAME` or a name of the net, reached over
  the roads that `podssh ssh node://` races to it, with one connection for each node; a node that does
  not answer fails that host alone. `podssh run` and `podssh job` take a node the same way (a job needs
  sh at the node's TARGET: an sshd or `podssh serve`). The node of an `iroh:` or `derp:` ticket goes over
  its road, the session carried in a task as for a node (T-782), with the client's key of the cache;
  `PODSSH_IROH_RELAY` and `PODSSH_DERP_SERVER` name the relays, as these commands take no flag of them.
- **Braces and groups** (T-184, `crates/podssh-cli/src/hosts.rs`) are
  expanded first, so that a shell that has no braces (dash, cmd,
  PowerShell) and a settings file can name many hosts. An item takes the
  braces of bash, in bash's order: `PREFIX{A..B}SUFFIX` (numbers, with the
  zero padding of the wider of A and B when either starts with 0, as
  `{01..12}`; or letters, `{a..c}`), `{A..B..N}` with a step,
  `{a,b,c}` (an empty item gives the rest alone), and each nested. `@NAME`
  is a group of the settings file (below), whose hosts are a list of the
  same kind and can name groups. A word gives 1000 hosts at most; more,
  none, an empty host, a range that runs backwards (bash would count down),
  braces that hold nothing or neither a list nor a range, a blank inside
  braces, and a group that is not there are usage errors (64). Square
  brackets stay an IPv6 literal (T-007), as in `pdsh` they would be a
  range: braces are what users of bash and csshw know. `podssh ssh` takes a
  pattern that gives one host, such as a group of one, and refuses one
  that gives more, with 64 and `podssh each` in the message. The settings
  for each host stay in the `Host` blocks of `ssh_config` (T-043): a group
  is a list of names, never their settings.
- **The options** are those of `ssh` that make sense for many hosts: `-p`
  and `-l` (for each host that names none: a host's own `:port` wins over
  `-p`, T-976), `-i`, `-o`, `-F`, `-J`, `-v`,
  `-q`, `--direct` and the relay's. `--parallel N` runs at most N hosts at
  once (8 by default, 64 at most), each on a connection of its own, in one
  process and one runtime, on the road and the SSH client of `ssh`: no
  second client. `--snippet NAME` and `--yes` run a command of the
  settings file on each host (see "Snippets").
- **No terminal or prompt.** Each session has no pty (`-T`)
  and by default reads no stdin (`-n`). `BatchMode` is on: an unknown host key
  refuses its host and gives its fingerprint and
  `-o StrictHostKeyChecking=accept-new`; a password is never asked. The
  keys that `accept-new` records go in one at a time, also within the
  process (T-029 covers two processes). A `SessionType` of `ssh_config`
  that asks for no command is refused (64), and so is a `node://` or
  `iroh:` destination; the forwards, X11 and the control socket of
  `ssh_config` are not used, and `-v` says so.
- **One relay token.** Through the relay, a token is read or minted once,
  before the hosts start, so that each host reads the one that the cache
  keeps: the relay sees one mint, not one for each host (it allows 120
  attempts with no token a minute for each address). With
  `PODSSH_CACHE_DIR=none`, each host mints its own.
- **The output.** The far output of each host goes through a sink in place
  of the process's streams (`podssh_ssh::io::Sink`): each line becomes
  `HOST: LINE` on stdout or stderr, as the host wrote it, and one writer
  puts each line whole, so that no host's line cuts another's; a line of
  more than 64 KiB comes in pieces, each with its label, and a last line
  with no newline gets one. podssh's own messages of a host are
  `podssh: HOST: ...`, each line of them, and a note or a warning that each
  host has is said once. With `--output-dir DIR`, the bytes go unchanged to
  `DIR/HOST.out` and `DIR/HOST.err`, and the status to `DIR/HOST.status` at
  the host's end; nothing of theirs goes to stdout. A byte of HOST other
  than a letter, a digit, `.`, `_`, `-` and `@` is `%XX` in a file's name,
  and two hosts whose files would differ only in case are refused (64).
  The files are made before anything connects (73 when they cannot be),
  with mode 0600 on Unix. An existing result name refuses the run with 73. An empty DIR is a usage error (64), as it names no directory (T-1061).
- **The exit status** is the largest status of the hosts: 0 only when each
  host gave 0, and 255 for a host that could not connect or log in, or
  whose session ended with no status. `--fail-fast` starts no new host after
  a failure (a status other than 0, or no session); the hosts that run end
  as they end. A summary on stderr gives each host and its status, or why
  it has none; `-q` leaves it out.
- **A record for a program** (T-484, GitHub #94,
  `crates/podssh-cli/src/each/record.rs`). `--result-file FILE` writes one
  JSON object to FILE at the end, a new file for its owner alone (mode
  0600 on Unix), and the lines stay as they are; `-` is refused (64), as
  stdout carries the lines. `--json` writes the same object on stdout once
  each host ended: each host's stdout and stderr go into its record in
  place of the lines, as `ssh_exec` of `podssh mcp` gives them (`stdout`,
  `stdout_encoding`, `stderr`, `stderr_encoding`: 1 MiB of each at most, as
  text when it is UTF-8 and else as base64, so that no byte changes;
  `truncated` when more came; empty, and not `truncated`, for a host that
  did not start, T-982), and podssh's own lines stay on stderr. With
  `--output-dir` the bytes go to the files, and each host's record names
  them in `files` (`stdout`, `stderr`, `status`), for output past the cap.
  The object: `schema` (1), `podssh` (the version), `exit` (the run's),
  `counts` (`hosts`, `ok`, `failed`, `not_started`, as the summary counts
  them) and `hosts`, in the order of the list, each with `host` (the label),
  `destination` (`user@host:port`), `exit` (its part of the run's exit;
  null when it did not start), `status`, `signal`, `end`, `failure`,
  `bytes` and `relay` as `ssh --result-file` gives them, `error` (the
  words of its failure, or null), `duration_ms` and `files` (or null). A
  host with no session has the end `failed`, and the class `connect` when
  its session said no other. Each host's facts are its own session's: the
  record of `podssh_ssh::outcome` is the session's inside
  `outcome::scoped`, with its phase and the server's last words, so that
  two hosts that fail at once each name their own failure; with no scope,
  as for `podssh ssh`, it is the process's. `--json` and `--result-file`
  with `--interactive` are refused (64).
- A host's session is not tried again after a drop of the relay, as
  `ssh`'s is (T-025): `each` makes one try of each host. The phase of a
  try is each session's own since T-484, as the rest of its record is.

### The broadcast: `--interactive`

`podssh each --interactive [OPTIONS] HOSTS` opens a shell on each host,
and sends each line that the user types to the hosts of the selection
(T-185, `crates/podssh-cli/src/each/broadcast/`). It is the line mode of
csshw and of the `synchronize-panes` of tmux, with no panes and no full
screen: podssh is a CLI (`docs/decisions.md`, Q6). A broadcast mistake
costs once for each host, so the broadcast has a stop that acts at once.

- **The shells.** Each host gets a shell with no pty (`-T`), on the road
  and the SSH client of `ssh`, as a command of `each` does; each host is
  open at the same time, 64 at most. A `RemoteCommand` of `ssh_config` is
  not used (`-v` says so), and a `SessionType` that asks for no shell is
  refused (64). A COMMAND, `--parallel`, `--fail-fast` and `--output-dir`
  are refused (64).
- **The local terminal keeps its normal mode.** Its own line discipline
  echoes and edits the line, and podssh reads whole lines. Each line goes,
  with a newline, into the queue of each selected host; the CR of a
  console's CR LF goes. The output of each host comes as `HOST: LINE`, as
  for a command, and podssh's own words come as `podssh: ...` on stderr.
- **The commands of podssh** are the lines that start with `:`: `:all`,
  `:none`, `:only HOST...`, `:list`, `:intr` and `:help`. A word of
  `:only` takes the braces and the groups of HOSTS, and names a host by its
  label, or by its label without `USER@`; a word that names no host
  changes nothing. A line that starts with `::` goes to the hosts with one
  `:` less.
- **The emergency stop** is a key that the terminal turns into a signal,
  so that it acts at once, also while a line is half typed: `Ctrl-\`
  (SIGQUIT) on Unix, Ctrl-Break (`CTRL_BREAK_EVENT`) on Windows. The
  terminal drops the line that is half typed. podssh then selects no host,
  and drops each line that waits in a queue, a line that waits for its
  second Enter, and what it read and had not acted on; it says
  "broadcast stopped; :all starts it again". A line that a session has
  taken is sent: it is in the SSH channel, or it is the one line that the
  session sends now. The stop is armed before anything connects, also when
  SIGQUIT was ignored at the start (a script's `&` leaves it so); where it
  cannot be armed, podssh exits 78.
- **`--stop-key KEY`** moves the stop to another control key on Unix, as
  `^X` or `Ctrl-X` (T-322), for a user of dtach or abduco, which take
  Ctrl-\ for their own detach: the terminal's QUIT character is that key
  for the run, so the terminal still raises SIGQUIT and drops the half
  line, and the old character comes back on each way out. A key that the
  terminal keeps (INTR, EOF, SUSP, ERASE, KILL, the ends of a line) and
  anything but one control key are refused (64); so is the flag on
  Windows, where Ctrl-Break is the stop. The banner and `:help` name the
  key in effect. With stdin not a terminal there is no key, and the stop is
  `kill -QUIT`.
- **Ctrl-C goes to no host.** While the input goes on, podssh says what to
  type instead: `:intr` sends `signal INT` (RFC 4254, section 6.9) to each
  selected host, and a server may ignore it (`docs/terminal.md`, "Ctrl-C
  with no remote pty"). At the end of the input (Ctrl-D; Ctrl-Z on
  Windows), each shell reads what waits for it, then its end; Ctrl-C then
  cuts the hosts whose shell still runs, each with 130.
- **`--confirm`.** A line for more than one host waits for a second Enter
  (an empty line); another line drops it, with a word.
- **The queues.** Each host has a queue of 64 KiB: the lines that its
  session has not taken. A session takes a line only when it can send it,
  so a host that reads slowly fills its queue. A line that does not fit
  does not go to that host: the host leaves the selection, podssh names it,
  and the summary counts the lines that did not reach it. No byte that the
  user typed is dropped with no word.
- **The exit status** is the largest status of the shells, as for a
  command: 255 for a host with no session.

## Snippets

A snippet is a command that the settings file keeps, with placeholders for
the values that change (T-187, `crates/podssh-cli/src/snippets.rs`).
`podssh ssh --snippet NAME [user@]host [WORD...]` and
`podssh each --snippet NAME HOSTS [WORD...]` run it in place of a command.

- **The table.** After a line `[snippets]` of the settings file (below),
  each line is `NAME COMMAND`, or `NAME = COMMAND`. A name is as a group's.
  A command in double quotes, with none inside, loses them: a `#` that
  starts a word outside double quotes starts a comment, as in `ssh_config`.
- **The placeholders.** `{{host}}` is the host that podssh connects to,
  after `HostName` (OpenSSH's `%h`); `{{user}}` is the user; `{{port}}` is
  the port; `{{1}}` to `{{9}}` are the words after the host. The words must
  be as many as the highest `{{N}}`: a word that no placeholder takes would
  be a command of its own, and is refused (64). Blanks inside the braces
  are allowed. A `{{` that starts no name, as `{{.Names}}` of a Go
  template, is text, and `\{{` gives `{{`. An unknown name is the file's
  fault (78, with its line), as each bad line of the file is.
- **The quoting.** Each value goes in quoted for a POSIX shell, as one word
  that runs nothing: a value of letters, digits and `@%+:,./_-` as it is,
  else in single quotes, each `'` as `'\''`. A `=` and a `~` are quoted,
  as zsh and each shell read them first. A placeholder inside the
  command's own single or double quotes would undo the quotes of podssh,
  so the file refuses it (78), and a quote that does not close too. A
  template for another shell (cmd, PowerShell) must not put a placeholder
  inside its own quotes.
- **The question.** The command line is resolved as each one is; then the
  values go in, and the whole command is shown before anything connects:
  `the snippet NAME runs this on HOST:` and the command, each control
  character as its escape. podssh asks `Run it? [y/N]` on the terminal or
  through `SSH_ASKPASS`, and the question holds the command, as stderr can
  go elsewhere; only `y` or `yes` runs it. With `--yes` it runs with no
  question, and the command goes to stderr (not with `-q`). With nobody to
  ask (no terminal and no `SSH_ASKPASS`), or with `BatchMode`, and no
  `--yes`, the command is shown and the run is refused (64). Each other
  answer, Ctrl-D and a failed askpass program refuse it too (64). `-G`
  asks nothing and runs nothing.
- **`podssh each`** shows each host with its command, or the command once
  when it is the same on each host, and asks once for all the hosts,
  before a file of `--output-dir` is made. `BatchMode` in the
  `ssh_config` blocks of one host forbids the question.
- **The command line.** `--snippet` given twice, `--yes` with no
  `--snippet`, a name that the file does not have, and `-N`, `-s`, `-W` or
  `-O` with `--snippet` are refused (64), and so is a `SessionType` of
  `ssh_config` that asks for no command. `Match command` sees the command
  as written, with its placeholders. `--persist` and `--attach` refuse a
  snippet, as they refuse a command; `--sudo` and `--su` run it as root.
- The gate's `scripts/interop-snippets.sh` gives the values `a'b` and
  `x; touch MARK` to OpenSSH and Dropbear: each comes back unchanged, and
  MARK is never made.

## The host picker

`podssh ssh` with no destination is a usage error (64). When stdin and
stdout are both terminals, a person is there, and podssh first offers the
literal `Host` names of `ssh_config` (T-188,
`crates/podssh-cli/src/ssh/picker.rs`):

- The names come from the files that a run reads (`-F`, else
  `PODSSH_SSH_CONFIG`, else `~/.ssh/config` and the system's file), in
  their order, each once, and from each `Include` whose block holds for any
  host: outside each block, or after `Host *`. A pattern (`*`, `?`) and a
  negated name are not names, and `known_hosts` is not read, as its names
  can be hashed.
- A name with a comma, a brace or a leading `@` is a word of many hosts
  (T-184), never one destination, and is not listed either.
- Beside each name, the list shows what a connection to it resolves
  (T-832): `user@host`, `:PORT` when it is not 22, and `via JUMP`, from the
  same records as `--list-hosts` (below); a name that resolves nothing is
  shown alone, as the run then says why.
- Each name has a number. A number picks its name; other text narrows the
  list to the names whose line (name or what it resolves) holds it, case
  set aside. An empty line, the end of input and a terminal that fails pick
  none (64). A number outside the list and a text that no name holds are
  said, and the question comes again, 20 times at most.
- With a command, several numbers (`1 3` or `1,3`) pick each of those
  hosts, once each, in the order typed, and the run is `podssh each` over
  them with the same command and flags (`picker::to_each`): the fan-out of
  `each`, not a loop of dials in the picker. With no command, several
  numbers are said ("Several hosts take a command"), and the question
  comes again.
- With no destination, the first word after the flags is the destination,
  as OpenSSH parses it: `podssh ssh -F cfg echo hello` logs in to `echo`,
  and the picker is not shown. So the command of several hosts comes by
  `-o RemoteCommand=COMMAND` (or `--snippet NAME`), which needs no
  destination (`picker::given_command`, T-864):
  `podssh ssh -o RemoteCommand=uptime`, then `1 3`. `podssh each` takes
  `-o RemoteCommand=COMMAND` in place of `-- COMMAND` too. `RemoteCommand
  none` is no command, as OpenSSH clears it, for `podssh ssh` as for the
  picker. T-864's Decision names the forms that lost (`--` with nothing
  before it, an empty destination `''`, a flag of its own).
- The name picked takes the path of a typed destination: its `Host`
  blocks, the relay or `--direct`, and the rest of the command line.
- With no name to list, or with stdin or stdout not a terminal, nothing is
  read, and the run refuses with 64 and `missing destination`, as before:
  a script still gets its usage error. A test that calls `dispatch::run`
  has no terminal, so it never sees the picker.

### `--list-hosts`

`podssh ssh --list-hosts` prints the aliases as data and connects to
nothing (T-832, `crates/podssh-cli/src/ssh/list_hosts.rs`). The aliases are
the picker's, in the same order. Each record is what `podssh ssh ALIAS`
resolves with the rest of the command line, through
`resolve::resolve_or_refuse` itself, so that the list and a run cannot
differ:

```json
[{"alias": "db", "host": "db.internal", "port": 22, "user": "me",
  "identity_files": ["/home/me/.ssh/id_ed25519"], "proxy_jump": "bastion",
  "error": null}]
```

- `host` is the host after `HostName`, in lower case, as `-G` prints
  `hostname`; `identity_files` are the files that the login would try,
  expanded (OpenSSH's defaults when none is given); `proxy_jump` is
  `ProxyJump` or `-J` as given, `null` for none.
- An alias whose block resolves nothing (a usage fault, as the run would
  refuse it) keeps its place, with its reason in `error` and `null` in the
  other keys; the list still exits 0. Each object has the same keys.
- No key, no passphrase and no password is in it: names, a port and paths.
- A fault that each alias meets stops the list: exit 78, nothing on
  stdout. A fault of one alias's own block is that alias's `error`, and
  the list goes on (T-867). The same table is in the manual and in
  `crates/podssh-cli/tests/ssh_list_hosts.rs`:

  | Fault | Ends |
  | --- | --- |
  | A file of the list that cannot be read: a missing `-F` file, a directory, more than 4 MiB | 78 |
  | An `Include` read for any host (outside each block, or under `Host *`) of a file that others may change | 78 |
  | A bad line outside each block, or under `Host *` (`Port 99999`) | 78 |
  | A bad variable (`PODSSH_RELAY=bad host!`), found by a host of no alias (`podssh-list-hosts.invalid`) | 78 |
  | A bad line in one alias's block (`Port 99999`, `HostName` with no value) | that alias's `error` |
  | An `Include` of one alias's block of a file that others may change | that alias's `error` |
  | A usage fault of one alias (a name that starts with `-`) | that alias's `error` |
  | `HostName 300.1.1.1`: no name is resolved, nothing connects | listed as written |
  | The file of `-F` (or `PODSSH_SSH_CONFIG`) with mode 0666 | listed: not checked, as in OpenSSH |

- The file of `-F` and of `PODSSH_SSH_CONFIG` is not checked for its owner
  and mode, by `--list-hosts` as by `podssh ssh` itself: OpenSSH 10.3p1
  checks `~/.ssh/config` and each file that an `Include` reads, and not the
  file that `-F` names (`ssh.c`, `process_config_files`). The list and a
  run read the files alike (T-867's Decision).
- A destination or a command with `--list-hosts` exits 64.
- A destination that is no alias and does not resolve does not open the
  picker (T-832's Decision): a destination given is an explicit ask, and
  this host often cannot resolve names at all (the relay dials them).

## `podssh forward open`

`podssh forward open [OPTIONS] [user@]host` asks a host which TCP ports its processes listen on, and
forwards the one that the user picks (T-1168, GitHub #398, `crates/podssh-cli/src/forward_open/`). It
is a verb with a subcommand, as `mux forward add` is, and `open` is its only one.

- **Two steps, one connection at a time.** The first login, with the connection flags of `ssh` (`-p`,
  `-l`, `-i`, `-o`, `-F`, `-J`), runs one command with no pty and ends. The forward is then `podssh ssh
  -N -L LOCAL:HOST:PORT`, run by the code of `ssh`, so that it has the persistence of T-1167 and the
  errors and exit codes of `-L` with no second copy of them. Lost: both steps on one connection (the
  persistence and the route watch are in the run of `ssh`; a password is asked twice).
- **The probe.** `sh -c 'SCRIPT'`, as `containers`: one line, ended by `podssh-forward done`, so that a cut
  output is not believed (69). It reads `/proc/net/tcp` and `/proc/net/tcp6` where `[ -r ]` says that it
  can (rows in the state `0A`, the process by the socket's inode in `ls -l /proc/[0-9]*/fd` and the name
  in `/proc/PID/comm`, so only the processes of this login are named), runs `ss -ltnp` where `command -v`
  finds it, and `netstat -ltn` only where neither of the first two is there. Where `uname -s` says
  Darwin, a BSD or DragonFly, or `-ltn` printed no `LISTEN`, it runs BSD's `netstat -an -p tcp`, whose
  rows give the port after the last dot (`127.0.0.1.8080`, `*.22`, `::1.631`; T-1229). With none of the
  three: 69, one line that names each. Where no source printed a line, or each row of `LISTEN` failed to
  parse, the list is empty for want of a reading, not of a listener: 69, "podssh could read no list of
  its listening ports", and why. It reads 5000 rows of a table and 50000 descriptors, 8 MiB in all, and
  waits 30 s. Nothing runs there that the probe did not find (AGENTS.md, section 5, rules 1 and 3).
- **The list.** One entry for each port, in the order of the ports: the port, the addresses (`*` for each),
  the process as `name (pid)` or `-`; a name has letters, digits and `._+@:/-`, 32 at most, any other byte
  is `?`. At most 1024 ports. The target of the forward is `127.0.0.1` where a socket listens on 0.0.0.0
  or loopback, else `::1` for `::`, else the one address that the socket is bound to. A row that does
  not parse is left out and counted (`-v` says how many). The kernel's address words are read in the
  order of a little-endian host.
- **The choice.** With stdin and stdout both terminals, and no `--list`, each line has a row number and
  `read_line` asks for a port or a row; a port of the list wins over a row of the same number, an empty
  answer or `q` ends with 0, five wrong answers end with 64, Ctrl-C with 130. Otherwise the list is
  printed and nothing is forwarded. `--target PORT` forwards that port with no probe, for a `localhost:PORT`
  that a terminal's integration saw; it takes a `node://`, `iroh:` or `derp:` destination, which the probe
  does not.
- **The ports.** The port here is the port there, and 8000 more for a port under 1024. `--local-port` gives
  another. A port that is held fails as `-L` does (255, the system's words). The URL, `http://localhost:PORT/`,
  is the one line of stdout of a forward, printed before the login.
- **`-b BLOCK`** is the name of a `Host` block, in the place of the host word; two that differ are 64.
- **Exit status.** 0 for a list, or an answer that picked nothing; 64 for usage; 69 for no way to read the
  sockets or a cut command; 255 for the connection or the login; for a forward, that of `ssh -N`.

## `podssh containers`

`podssh containers [OPTIONS] [user@]host` lists the containers of a host,
each with the `podssh ssh` command that enters it (T-190,
`crates/podssh-cli/src/containers/`). It is a verb, not a form of the
destination: `node://` and `cf://` name a road to an SSH server, and a
container is a command on the server, which `podssh ssh -t HOST -- docker
exec -it NAME sh` already says in OpenSSH's words.

- **One login, one script.** podssh logs in as `ssh` does, through the
  relay or with `--direct`, with `-p`, `-l`, `-i`, `-o`, `-F` and `-J`, and
  runs one command with no pty: `sh -c 'SCRIPT'`, so that a login shell
  that is not POSIX (csh, fish) only starts `sh`. The script looks for
  docker, podman and kubectl with `command -v`, on the `PATH` of a command,
  and runs the list of each that it finds: `docker ps` and `podman ps` with
  the format `{{.Names}}`, and `kubectl get pods -o name` in the current
  context and namespace, with `--request-timeout=20s`. `--tool` asks one
  tool alone. A program runs only where the probe found it (AGENTS.md,
  section 5, rule 3): none here, and none there that `sh` did not find.
- **Marks.** A line `podssh-containers TOOL` comes before each tool's list
  on stdout and on stderr, `podssh-containers end TOOL STATUS` after it,
  and `podssh-containers done` at the end. Text before the first mark (a
  start-up file, a banner) is dropped; a list with no last mark was cut,
  and is not believed (69). The list waits 60 s at most, and podssh reads
  1 MiB of it at most.
- **Names.** A name is taken when it has letters, digits, `_`, `.` and `-`
  alone, a letter or a digit first, and 253 bytes at most, as Docker,
  Podman and Kubernetes name them; kubectl's has `pod/` first. Such a word
  is one word to each shell, so the command that carries it cannot be read
  as two. A name of another form is left out, and named on stderr (65).
- **The lines.** Each line on stdout is the tool, the name, padded, and
  `podssh ssh -t FLAGS HOST -- TOOL exec -it NAME sh` (`kubectl exec -it
  pod/NAME -- sh`), with the connection flags that were given; a value that
  is not one plain word is in single quotes. A tool that fails (no access
  to docker's socket, a cluster that does not answer) gives its lines of
  stderr, `podssh: TOOL: ...`, and its status; the other tools go on.
- **`--exec NAME`** enters NAME on the same connection, after the list:
  a password is asked once. The first tool, in the order docker, podman,
  kubectl, whose whole list holds NAME runs its exec with the program of
  `--shell` (`sh` by default; one word of letters, digits, `_`, `.`, `-`
  and `/`). `pod/` may be left out of a pod's name. With a terminal here,
  or with `-tt`, the session has a pty and the tool gets `-it`; with none,
  `-i` alone, as docker refuses `-t` when its input is not a terminal. A
  name that two tools list (docker and podman, or a `docker` that runs
  podman) is said on stderr, and `--tool` enters the other.
- **The exit status:** 0 when each tool gave its whole list; 65 when a
  name was left out; 69 when the host has none of the tools, one failed,
  the list was cut, or `--exec` names no container that a whole list has;
  255 when the connection or the login failed, or the list did not end in
  time. With `--exec`, the status of the session, as `ssh` gives it. A
  usage error is 64 before anything connects: a value of `--exec`,
  `--shell` or `--tool` that is not one, `--shell` or `-t` with no
  `--exec`, a word after the host, and a `node://` or `iroh:` destination.
  The forwards, X11 and the control socket of `ssh_config` are not used,
  and `-v` says so.
- `podssh pipe exec:` (T-174) carries the streams of `docker exec -i`, and
  Docker's contexts here are not used: they connect with OpenSSH, not with
  podssh.

## `podssh run`

With `--script FILE` the host receives only the script stream unless `--from DIR` explicitly asks for the
project copy too. See `podssh each` for input and argument rules. A named far directory must already exist
without a copy.

`podssh run [OPTIONS] [user@]host[:DIR] [--] COMMAND...` copies a project to
a host, then runs a command in it, with the command's exit status (T-192,
`crates/podssh-cli/src/run_cmd/`).

- **The project** is the working directory, or `--from DIR`. The far
  directory is the DIR of `host:DIR` (a relative DIR, and `~/`, are under
  the home directory; `scp://[user@]host[:port]/DIR` works too), else
  `~/.podssh/run/NAME`, NAME the name of the project here. A parent that is
  not there is made, with mode 0700. The home directory itself and the root
  are refused (64). The connection flags are those of `ssh`, and the `Host`
  blocks of `ssh_config` apply.
- **The copy is that of `podssh cp -r -p`**
  (`crates/podssh-cli/src/cp/sync.rs`): each file to a temporary name,
  verified by its digest, then renamed, with its times kept; several files
  at once, as `cp` sends them with no `--parallel` (T-474); a new
  connection after a break, and a new relay session before its limits. It
  goes onto the far directory itself, also when the directory is there,
  and a file whose size and time of change (to the second) are the far
  file's is not sent again: a second run with no change sends no file. It
  goes over SFTP, as a directory of `cp -r` does. `target/`,
  `node_modules/` and `.git/` never go, at any depth, nor what the
  project's `.podsshignore` (a pattern a line, as the file of
  `--exclude-from`), `--exclude` and `--exclude-from` leave out; `run
  --help` names them in the row of `--exclude` and below the options
  (T-475). Before the command starts, the summary of `cp`
  says at the default level what the copy did (T-472): `1 copied (34 B), 2
  unchanged, 2 left out, in 0.6 s (56 B/s)`, also before the error of a
  copy that failed; `-q` silences it. `left out` counts the paths that the
  excludes left out, each the top of what it left out (`target`, not each
  file in it), and `-v` names each with its pattern: `PROJ/target: left out
  by target/` (T-475). A copy that lasts writes a plain line each 10 s
  where stderr is no terminal, as `cp` does.
- **`--no-ignore`** (T-475) sends `target/`, `node_modules/`, `.git/` and
  what `.podsshignore` names too; `--exclude` and `--exclude-from` still
  apply.
- **Nothing on the far side is removed**: an exclude leaves a path out of
  the copy, and what an earlier run sent stays there, as `run` has no
  `--delete` (`cp -r --delete` makes a mirror). `cp -r` has no default
  excludes and reads no `.podsshignore`: it copies what its command line
  names (T-143's Decision), where `run`, a loop of work on a project,
  reads its ignore file (T-192's Decision).
- **`--dry-run`** (T-475,
  `crates/podssh-cli/src/run_cmd/dry.rs`) connects and makes the copy's
  looks, which only read, then prints on stdout what the copy would change,
  in the lines of `cp -r --dry-run`: `mkdir DIR` for each far directory
  that is not there (the parents of the far directory first), `copy SRC ->
  DST` for each file whose size or time differs from the far file's,
  `link DST -> TARGET` for a link that is not there as it is here, `skip
  SRC: WHY` for an item that the copy would not copy (a FIFO, a loop); then
  `run cd 'DIR' && COMMAND`.
  After a run and one change, the plan is that file and the command.
  Nothing changes on either side and nothing runs; stderr counts the paths
  that the excludes left out (`2 paths left out by the excludes; -v names
  each`), and no summary comes, as for `cp`. The exit is 0, or 255 when
  the far side cannot be read: a far session that stops answering during
  the plan gives no plan, as its looks would read as files to copy.
- **Then the command** runs on the same connection, as `podssh ssh` runs
  one: `cd 'DIR' && COMMAND`, DIR in single quotes for a POSIX shell, the
  words of COMMAND joined with spaces as OpenSSH joins them, with stdin and
  no pty. When the relay session has less than 16 MiB left after the copy,
  the command runs on a new session.
- **The exit status** is the command's, with the rules of `podssh ssh`;
  a copy that failed exits 255 and runs nothing. 64 and 78 come before
  anything connects.
- **`--result-file FILE`** gives the copy's files and the command's
  status, signal, end and bytes in one object (T-486; "The record of a
  copy: `--result-file`").

## `podssh job`

job start --log-max BYTES rotates two parts per stream using a pipe. lost_bytes counts evicted bytes across streams. A cursor behind the retained log gets a gap record with lost_bytes and next. job log --follow --jsonl gives heartbeat records while the job runs. job log --since OFFSET --limit BYTES bounds a single read. Continue with next from its cursor record.

| JSON reason | Exit | Meaning |
| --- | ---: | --- |
| accepted | 0 | Start accepted or replay confirmed |
| usage | 64 | Invalid arguments |
| output | 74 | Local output failed |
| configuration | 78 | Invalid settings |
| failed | 255 | Request failed |
| unknown | 255 | Start may have executed. Inspect its id |

job start --id ID accepts eight hex digits. A private receipt survives stop. A replay of the same command and runner returns the accepted id, and a different request using that id fails. Preserve the remote request directory for as long as retry is possible. With --json, start returns schema, id, reason, code and replay (true for a previous acceptance). An uncertain send returns unknown and id. Query job status or retry the same id. Recognized JSON calls return reason and code on failure.

job status HOST ID --json gives schema 1 and job. job list --json gives schema, host and jobs. Each job has id, command, state, status (shell wait status), exit_code and signal. It records started_ms (client epoch milliseconds), started_s and ended_s (remote epoch seconds at launch and finish), pid and pid_start_ticks (Linux ticks since boot). Log sizes are bytes, stdout_bytes and stderr_bytes. Unknown fields are null. Above 128 the shell wait status can be ambiguous. signal is then maybe and exit_code is null. For example both exit 143 and signal 15 give status 143. job activity HOST --json gives schema and activity, busy for queued or running jobs, otherwise unknown because detached writers can escape the shell.

job stop --json returns schema 1, id, outcome (ended, stopped, removed, gone or lost), and descendants (never_started for a removed queued job, otherwise unknown). The plain runner asks its group or command to end gently before escalation. On Linux, stop, status and activity check same-user environments for a random PODSSH_JOB mark. processes gives coverage (proc or unknown), found PIDs with start ticks, ended PIDs and unreadable PIDs. A process can clear its environment. No scan proves the machine idle.

job log --since OFFSET returns JSON lines for the selected stream, also with --follow. Each bytes record has schema 1, event bytes, at (zero-based byte offset), next (first unread byte) and base64 (raw bytes). A cursor record gives schema, event and next at completion. Resume with the next value from the last complete record. An offset past the file is an error.

job start passes one string to sh. Multiple words are literal by default, including pipes and wildcards. Use --argv for a single program or --shell to join words for sh. --cwd selects the directory and --env NAME=VALUE repeats. Request receipts keep these values, so avoid secrets. job start writes both streams directly to one file. With --split each goes to its own file. job log then labels stdout followed by stderr. Choose --stdout or --stderr for raw bytes or to use --since or --follow on a split job.

`podssh job [OPTIONS] SUBCOMMAND HOST [ID [DIR]] [-- COMMAND...]` keeps jobs
on a far host that go on after the connection ends (T-193), and a queue of
them (T-197; `crates/podssh-cli/src/job/`).

- **The host** is a plain POSIX host, reached as `podssh ssh` reaches a
  destination, with the connection flags of `ssh` (`-p`, `-l`, `-i`, `-o`,
  `-F`, `-J`, `-v`, `-q`, `--direct` and the relay's) and the `Host` blocks
  of `ssh_config`. A `node://` or `iroh:` destination is refused (64).
- **Nothing of podssh runs on the host** but a POSIX sh script,
  `crates/podssh-cli/src/job/far_notmux.sh` and then
  `crates/podssh-cli/src/job/far.sh`, as one file. Each call sends it on the stdin of
  `sh -c 'INSTALL' sh MARKER ACTION ARG...`, and the host keeps it as
  `~/.podssh/jobs/v2.jobs.sh`, mode 0600 in a directory of mode 0700: a new
  name, then a rename, so that a reader never reads half of it. The login
  shell, POSIX or not, only starts `sh`, and each word is one quoted word,
  as for the copy by exec of `cp`. The answer comes after a random marker,
  so that text which a login prints first is never read as an answer.
- **tmux holds each job.** tmux is probed, never assumed (`AGENTS.md`,
  section 5, rule 1), as for `--persist` (T-178). `start HOST -- COMMAND`
  makes the job's directory `~/.podssh/jobs/MILLIS-ID` (the time of the
  start in milliseconds, then 8 random hex digits), and starts
  `tmux new-session -d -s podssh-job-ID`, which runs the command in `sh`,
  in the home directory, with no input. The output and the errors go to the
  file `out` of that directory, and the exit status to `status` at the end.
  Then podssh prints the ID on stdout. With no tmux on `PATH`, `start` exits
  255 and names tmux, and nothing starts. The command must follow `--`, so
  that no word of it is read as a flag of podssh, and a command with a
  newline or a NUL has no word for a far shell (64 for each).
- **A host with no tmux is told what installs it** (T-481). The far script
  answers `missing tmux PM ID WHO`: PM, the first of `apk`, `apt-get`,
  `dnf`, `yum`, `zypper`, `pacman`, `brew` and `pkg` that `command -v`
  finds; ID, the `ID=` of `/etc/os-release`; WHO, `root`, `own` (the
  login owns the manager's file, as Homebrew's), `sudo` (on `PATH`) or
  `user`; each `-` when unknown. The command comes from the table of
  `crates/podssh-cli/src/install_hint.rs`, which T-590 made for an sshd:
  "to install it on ubuntu: sudo apt-get install -y tmux", with `(as
  root)` after it for a `user`, and brew never under sudo. podssh names it
  and runs none; then the refusal names `--no-tmux`. `ssh --persist` asks
  the same probe, a line of sh for the login shell
  (`crates/podssh-ssh/src/missing.rs`), whose list of managers a test
  holds to the table's.
- **`--no-tmux`, the user's choice, never the default** (T-481), for a host
  that has no tmux and cannot get it: `start` and `submit` run the job
  with no tmux. The job's directory gets `kind` (`plain`); its runner,
  `nohup setsid sh v2.jobs.sh - plain NAME lead` (with no `setsid` on `PATH`,
  `nohup sh v2.jobs.sh - plain NAME alone`), with no input and its output to
  the null device, writes its PID to `pid` (`pid.start` holds the PID of
  `$!` until then), starts the command in `sh` as its own child, and
  waits. **The runner handles its own group**. `stop` writes the file
  `stop` and checks marked descendants. a watcher of the runner's asks it each second
  (USR1) to look, and the runner sends TERM to its process group (its own
  TERM ignored) where it leads one (`lead`, and `/proc/PID/stat` shows its
  group as its PID), else to the command alone, and KILL to the command
  10 s later. The command is a child that the runner has not waited for,
  so the system has given its PID to no other process, and no call reads a
  PID from a file to signal it: T-193's reason to set `nohup` aside is
  gone. `stop` waits 15 s for the status, then removes the directory; a job
  that runs on keeps it (`stuck`, 255), and one whose runner is gone is
  removed after 5 s (`lost`), after a check for marked processes. A job is
  `running` while the PID of its runner is alive and, where `/proc` shows
  it, its command line holds `v2.jobs.sh`; else `lost`. `submit --no-tmux`
  starts the queue's runner the same way, `v2.jobs.sh - runner plain`, whose
  lock is the directory `runner.lock` (made by `mkdir`, with the runner's
  PID; a lock whose runner is gone is taken over); a runner of either kind
  starts no runner of the other, and starts each job as its kind asks.
  What a job loses with no tmux: it stays in the login's scope of systemd,
  so logind's `KillUserProcesses` ends it at the logout, as it ends a tmux
  built with no systemd support; and a stop does not reach a process that
  the command put in a group of its own, nor, with no `setsid`, one that
  it started in the background.
- `list HOST` prints a line for each job, in the order of their starts:
  the ID, the state (`queued`; `running`; `done`; or `lost`, when no status
  is there and nothing runs it, neither tmux session nor runner, T-1070),
  the exit status (`-` while there is none) and the command. `log HOST ID`
  writes the job's output to stdout as it comes, also after the job's end.
  `stop HOST ID` ends the tmux session of that exact name,
  `-t =podssh-job-ID`, never one whose name only starts so, and removes the
  job's directory with its output. Its line says what the job was when the
  stop came (T-978): stopped; ended, with its status; queued, and never run;
  or lost. The tool `job_stop` of `podssh mcp` returns the same line.
- **The queue lives on the far host** (T-197), so that the client can stop
  at any time and needs no listener to wait (`docs/decisions.md`, Q7: no
  logic of GPUs and no list of devices; the slots are the only limit).
  `submit HOST -- COMMAND` makes the job's directory with the state
  `queued`, and starts the runner, `tmux new-session -d -s podssh-runner`,
  unless one runs: the name of the session is the lock, so that no second
  runner starts. The runner, the far script itself, starts the oldest
  queued job (the names sort by the time of the submit) while fewer jobs
  run on the host than the slots, and checks again each second; with
  nothing queued and nothing running, it gives its name up, looks once
  more, and ends, so that a submit at that moment starts a runner of its
  own. `--slots N` (1 to 64) sets the slots, which stay for the next
  submits; 1 until one sets them. A job of `start` runs at once, and counts
  against the slots. A list or a state that finds a queued job and no
  runner, as after a restart of tmux's server, starts one.
- **A list of hosts for `submit`**, with the braces and the groups of
  `podssh each` (T-184): one `list` of each host gives its jobs queued or
  running, the host with the fewest gets the job, the first of the list on
  a tie, and stdout gives `HOST ID`. A host that does not answer is left
  out, and said; with none, nothing is queued (255).
- **`log --follow HOST ID`** (T-485) gives the job's output as it comes,
  on one connection, then exits with the job's status. Each call of the far
  action `follow ID FROM` answers `out N`, N the offset where its bytes
  begin, then each new byte of `out`, read each second with `tail -c +N`
  into a file of the job's directory and counted with `wc -c`, so that each
  byte goes once; it ends once the status is there and nothing more came,
  once the job is lost, or after 20 s. Then a call of `state`: `done N`
  ends the run with N, `running` or `queued` calls `follow` again from the
  count of the bytes that came, and `lost` ends it with 255. A call that
  broke goes on, on a new connection (5 in a row at most, as `wait`), where
  the output stopped, with no byte twice; and a call of 20 s keeps the 30 s
  that each piece of an answer has, so a dead link is found as for each
  call. `--from-end` starts at the size of the output then; `--timeout
  DURATION` ends it with 75, the job running on. `--jsonl`: one object for
  each line, `{"event":"line","text":...}` or, for bytes that are not
  UTF-8, `"base64"`, a line of more than 1 MiB with no newline given as it
  is; then `{"event":"end","state":...,"status":...}` (the state last read
  at a `--timeout`). A reader that went (`| head`) ends the follow, with 0.
  `--follow` alone, with no `-f`: on `ssh`, `-f` is `--detach`, and `job`
  takes the connection's options of `ssh`. The script goes with each call,
  some 19 KiB each 20 s on a quiet job.
- **`events HOST ID`** (T-1170) gives the job's states as JSON lines until
  it ends (`crates/podssh-cli/src/job/events.rs`): one object each with
  `schema` (1), `event`, `job`, `host` and `time_ms`. `status` (with `state`
  and `status`) at each change of the state, the first read too; `started`
  once, when the job ran, before the `status` that shows it; `child_exited`
  with `exit_code` once; `end` last, with `state` and `exit_code` (null for
  a lost job). The state is read each second (`wait` reads each 5 s) over
  one connection, and after a broken call a new one, 5 in a row at most; the
  tracker outlives the connection, so no event is given twice. The exit is
  that of `wait`, 75 at `--timeout`, 0 for a reader that went away, 74 for
  a write that failed. No output line comes here (`log --follow --jsonl`
  has those). A job holds no forward (the forwards of a result file are
  `ssh`'s), so no event of one is given.
  `--status-protocol` (T-1171): the call is `state ID osc`, and the far
  script (`blocked_osc` of `crates/podssh-cli/src/job/far.sh`) turns ESC and
  BEL of the last 4 KiB of the job's output into line ends and takes the
  last line that starts `]7501;` (OSC 7501, the Program Status Protocol); a
  running job whose last one holds `state=blocked` has the state `blocked`.
  No other call reads the output for a sequence, and the bytes are never
  changed. A terminal on stderr gets `ESC ] 7501 ; state=blocked BEL` when the
  job enters `blocked` and `state=running` when it leaves it. `--notify-url
  URL` (with the protocol; `crates/podssh-cli/src/job/notify.rs`) posts each
  `blocked` status event after its line is written: JSON, or ntfy's text for a
  host whose first label is `ntfy`; through `HTTPS_PROXY` (the one outbound
  request the user asked for, rule 2 of `AGENTS.md`), 5 s each, once more on
  a failure, a failed hook one line with the scheme and host alone (the path
  and the query may hold a token) while the stream goes on. argv shows
  `--notify-url` to other users (T-1186), so the URL also comes from
  `--notify-url-file FILE` (its first line; the file as a key's: yours,
  closed to others, no link, read by `crate::secret_file`) and from
  `PODSSH_NOTIFY_URL` (only with the protocol). The flag wins, then the file,
  then the variable; the two flags together are 64, a bad file or variable
  78, each naming the file or the variable, never the URL.
- `wait HOST ID` reads the job's state every 5 s, each read a call of its
  own, and exits with the job's status, or 255 for a job that is lost.
  After a lost connection it connects again, 5 times in a row at most,
  with the backoff of the relay opener; a host that does not answer the
  first connection is 255 at once. `--timeout DURATION` exits 75 when the
  job has not ended by then; the job runs on.
- `fetch HOST ID [DIR]` copies the job's output to `DIR/out`, as `podssh cp`
  copies a file (over SFTP, or by exec; a temporary name, the digests, a
  rename; a new connection after a break), and with `--files GLOB` each
  regular file of that pattern of sh, in the home directory of the host, to
  `DIR/files` by its path. DIR is `./podssh-job-ID` by default. A pattern
  with an absolute path or a `..` is refused (64), and so is each path that
  has no place under `DIR/files`. DIR is made before anything connects
  (T-1065): one that cannot be made here, or that is no directory, is 73
  with a line that names it, as `cp` says a destination, never the 255 of
  a host out of reach; a file under it that cannot be written is 73 too,
  and the levels of DIR that the fetch made go again while they are empty. A job that is queued or running is not
  fetched, as its output is not whole until it ends (75). A lost job is
  fetched as it is, then a line names it lost, and the exit is 255, as
  `wait` and `log --follow` end for it (T-986). `list --json` gives one
  JSON object: `host`, and `jobs`, each with `id`, `state`, `status` (null
  while there is none), `started_ms` and `command`.
- **The exit status** is that of `podssh ssh`: 0; 64 for a usage error and
  78 for a setting, before anything connects; 255 when the host cannot be
  reached or logged in to, has no tmux, has no job of that ID, gives no
  answer, or a job of `--no-tmux` runs on after its stop; for `fetch` also
  a file of the host that cannot be read. `wait` and `log
  --follow` give the job's status; 75 when their `--timeout` passed, and
  when `fetch` finds the job queued or running. `fetch` gives 73 when DIR,
  or a file in it, cannot be made here; a fault of the host wins over it. `--no-tmux` with another
  subcommand than `start` and `submit` is 64, and so are `--from-end`,
  `--jsonl` and `--timeout` with `log` without `--follow`.

## A word with no subcommand

`podssh example.org` never connects. podssh selects a suggestion in two
steps:

1. The form of the word: `@`, `.` or `:` gives `Try: podssh ssh <word>`.
2. The edit distance, with an absolute limit and a shared two-letter prefix.

The edit distance alone suggests `doctor` for `example.org` and `cp` for
`xz`. The first step prevents this.

## `podssh cp`

With `PODSSH_MUX_HOME` set, `cp`, `mv`, `run`, `job`, `each` and `sftp` use the
home’s connection for a bare registered machine name or alias, even when a `Host` block has that name. The client checks
the home’s known hosts file and requests no credentials. A user, port or connection
option such as `-F` keeps the ordinary login. Files over 8 MiB can use a separate login on the
registered primary route with its pinned key. Large streamed copies between registered
machines also use separate logins. A submitted command whose reply is lost has an
unknown outcome. The client never submits that command a second time.

`podssh cp SRC... DST` copies files between this host and a server over
SFTP (`crates/podssh-ssh/src/sftp/`), or by exec when the server has no
SFTP, through the relay or with `--direct`, with the connection flags of
`ssh` (`-o`, `-J`, `-i`, `-v`, `-q`) and `-P` for the port.

- An operand names a server when a `:` comes before any `/`, as scp reads
  it: `[user@]host:path` or `[user@][IPV6]:path`. `./a:b` is a local file;
  on Windows a drive letter (`C:\x`) is local. `host:` is the login
  directory, as a source (read as `host:.`) and as a destination (T-1128).
  `-P` that is no port is refused by its own name (64). Two local operands, sources from both sides, or remote
  sources on two servers exit 64 before anything connects.
- **A node of a pair** (T-296): `node://[user@]NAME[/ROUTE]:path` is the
  node of the pair under the label NAME, reached as `podssh ssh node://NAME`
  reaches it (`crates/podssh-cli/src/ssh/node_roads.rs`, `reach`, T-551):
  the race of its roads, or the operator's leg alone, the resumable layer
  when the node offers it, the end-to-end channel, and the host key under `node://NAME`. The
  path comes after the first `:` after the name, as a `/` there names a
  route (T-089); with no `:`, it is the login directory. `--pair-file`,
  `--client-key`, `--node-key`, `--no-e2e` and `--no-resume` (T-612) are
  those of `ssh`. A port,
  `-J` and `--direct` cannot reach a node, and exit 64 before anything
  connects. The session carries no relay budget of its own: the layer
  moves it to a new leg before the relay's limits (T-155), and a node in
  plain mode that the relay cuts is a broken connection, which the copy
  goes on after; so is a session of `--no-resume` whose link ends. `scp` and `mv` take the same operand, and `sftp` the
  destination `node://[user@]NAME[/ROUTE][:path]`.
- **A member of the net** (T-453): `[user@]NAME:path`, where NAME is a
  member with the role `node` of the net held here (`podssh net`), is that
  member's node, as `podssh ssh NAME` reads its destination: each copy hands
  the operand's server to `ssh`'s resolution, which asks the net first
  (`crates/podssh-cli/src/ssh/node.rs`, `destination`); a name with a dot is
  a host. The net names the node's key, which the channel checks. A copy
  races the tickets that the net names beside the pair under NAME (or
  `--pair-file`), as `ssh` does (T-551), so a member that its DERP ticket
  reaches needs no pair here. `mv` takes `NAME:path` and `node://NAME:path` for one server,
  which renames within itself, and refuses one file named both ways (64).
  `scp` and `edit` take the same operand, and `sftp` the destination
  `[user@]NAME[:path]`.
- **The destination's name never holds a file that was not verified.**
  The bytes go to `.NAME.podssh-RANDOM.part` beside the destination (a new
  file of mode 0600). The SHA-256 of what was sent is compared with the far
  side's; then the file takes the source's permission bits (from Windows the
  server's default, see "What a copy keeps") and is renamed
  onto the destination, at once with `posix-rename@openssh.com`. Without it,
  an existing destination is removed first, and podssh says that the
  replace was not atomic. A failure before the first byte removes the temporary file; a later one keeps it, named with its record in the failure's line, for the same command (T-1224).
- The far digest comes from podssh's own request `sha256@podssh` when the
  server lists it (`podssh serve`, T-150: no exec and no second read; its
  JSON names it as how the far side was checked); else from `sha256sum`,
  `shasum -a 256` or `openssl dgst -sha256` over exec, when the server runs
  one; else from a second read over SFTP (`ForceCommand internal-sftp` runs
  no command). A request that fails on a server that lists it gives way to
  the next of these, which names a failure that is real.
  The size and the MAC of SSH alone miss a wrong offset, a short write, and
  a source that changed while it was read.
- Several sources go into a directory that is there: a destination that
  is a file, or is missing, is looked at once before any source goes and
  said once, with its true reason (73, T-935). A copy from server to server goes
  through this process over simultaneous SFTP sessions. Neither the file
  nor its chunks are staged here. With `--sparse`, aligned zero blocks become
  holes on the destination, including at the end of the file.
  SHA-256 on both servers must agree before
  the destination takes its name. A server without SFTP, a special target,
  `--delta` or `--inplace` retains the older temporary-file path for a file.
- **Requests in flight** (T-140): on the SFTP road, the reads and the
  writes of a copy go with up to 64 requests in flight, each of the
  server's size (`limits@openssh.com`, else 32 KiB), and never more in
  flight than the cap of the road's window, which the window grows to where
  nobody types (T-662): of OpenSSH's 255 KiB, 64 on `--direct` (16 MiB), 6
  through the default relay (1.5 MiB, shared by `--parallel`'s tasks), 3 on
  a node's pair road, 2 elsewhere (512 KiB). Replies may come in any
  order; each block is written in
  the file's order, so a copy that breaks goes on from the end of the part
  that the server acknowledged, and a short read is asked again for its
  rest. No reply within 60 s of the last one is a failure. The second read
  of a far digest goes the same way. `-v` says the size and the requests
  of each copy, and its rate before the digest. `scp -X` and `sftp -R`,
  `-B` and `-X` set them.
- **`--parallel K`** (T-141): a file of more than one chunk of 8 MiB goes
  as chunks at fixed offsets, K at once (1 to 16), each over an SFTP
  session of its own, so a channel and a window of its own, in the one
  connection; each writes its chunks into the temporary file at their
  offsets. The default is four streams, or one with a bandwidth limit.
  `--connections K` allows 1 to 8 independent logins per server for a
  chunked file. A direct `cp` without either flag uses up to four logins
  from 256 MiB if SFTP setup took at least 400 ms, otherwise one.
  Each extra connection starts while the
  first one works. A lost worker returns its unfinished chunk to the queue.
  The side file keeps the chunks that are done, so a copy that breaks goes
  on with the others. The digest covers the whole file after the last
  chunk, and nothing is renamed before it. Through the relay the tasks
  share 1.5 MiB in flight, below the 2 MiB queued that close a session, and
  a task takes a chunk only while the session may carry it whole. The copy
  by exec goes in one stream, and `-v` says so.
- **Several files at once** (T-297, T-474, T-1309). By default a plain
  regular file that fits one SFTP write shares its session with others.
  Each session starts with up to 16 files and adjusts to the response time,
  up to 120 files. Up to four sessions share the connection. Other files
  go four at a time, each in its own session. A large file waits for them
  and uses its own parallel chunks. `--parallel K` sets both counts to K
  and gives each small file a session too. Use 1 for serial copies.
  If the connection breaks, the next one continues each file from its record.
  Through the relay the files share 1.5 MiB in flight, as the chunks do.
  The report keeps the order of the sources, and the exit code is that of
  the first failure in that order. `mv` removes each source after the
  copies, and `scp`, which copies as `cp` does and has no `--parallel`,
  takes the default too. The copy by exec, `podssh edit` and `sftp`'s batch
  go one file at a time.
- **`--delta`** (T-142): over an older version of the same file on the
  other side, only the blocks of 1 MiB that changed go. The SHA-256 of each
  far block comes from one command over exec (`dd` into `sha256sum`,
  `shasum` or `openssl`), that of each local block is read here. The
  temporary file is made from the old one where it is (for a copy up
  `copy-data` inside the server, else, T-470, the file made over SFTP as
  for any copy and filled by one command there, `cat -- OLD >| TEMP`, so no
  byte of the old file crosses; for a copy down a copy on this disk), only
  the blocks that differ cross, and the size is set. The digest of the
  whole file then decides: a difference falls back once to a full copy,
  and says so. Each other reason for a full copy is one line at the default
  level, once for each file (`-q` silences it): no `copy-data` and no
  command; no command, `dd` or digest tool for the blocks; a command that
  made no copy of the old file; a copy by exec, which sends no delta; a
  copy that goes on from an earlier attempt's temporary file, in full where
  it was. A destination that is not there, or is empty, says it at `-v`
  alone. With `--jsonl` the `done` object gains `"delta"`:
  `{"blocks": N, "sent": K, "bytes": B}`, or `{"full": "REASON"}` with
  `no-older-file`, `no-copy-data`, `no-block-digests`, `no-far-copy`,
  `by-exec`, `resumed` or `digests-differ`. `-v` says the blocks sent and
  their bytes. The full copy stays the default.
- **`-r`** (T-143) copies a directory and what it holds, depth first with
  `lstat`, 64 levels at most: each file as one copy goes (a temporary name,
  the digest, the rename), each symbolic link as a link; a new directory gets
  the source's mode (from Windows the server's default), and one that was there keeps its own but with `-p`, as with `scp`. `scp -r` follows links, as OpenSSH's does: a
  directory reached on two paths (a link `alias -> real` beside `real/`)
  is copied twice, as OpenSSH's `scp` copies it, and a loop is a directory
  that is its own ancestor on the walk's path (by device and inode here,
  by `realpath` on the server), which is said and not followed (T-926). A
  source `DIR/.` copies what DIR holds into the destination, as GNU `cp -r`
  and rsync read it (T-937). A tree onto a name that is a file is refused
  once (73), with nothing of it tried (T-935). A directory goes over SFTP:
  a server with none copies no tree (69, as for a server with neither SFTP
  nor the tools of a copy by exec, T-936). A device, a FIFO or a socket in a tree is not copied (one named as a source fails, 66, as OpenSSH's `scp` fails, T-1224), and is no
  failure (T-476), as OpenSSH's `scp` and `sftp` skip one: one line at the
  default level names its kind (`SRC: not copied: a FIFO`), `--jsonl` gives
  a `skipped` object, and the exit stays 0 when nothing else failed; the
  same in `podssh run` and `sftp`'s `put -r` and `get -r`. Each name that a
  far listing gives must be one component: `.`, `..`, a `/` or a NUL, and
  here on Windows a `\`, a `:`, a device's name or a trailing dot or space,
  are refused (70), so nothing is written outside the target. Into a
  directory that exists the copy goes under it, with the source's name; else
  it is the destination, made up as down, with a trailing `/` too
  (T-1129). A directory that cannot be made is said once (73), with the
  missing directory above it where that is the cause, and nothing under it
  is tried. A name that is not UTF-8 is not copied from either side (66,
  "the name is not UTF-8, and SFTP names are text here"): the SFTP library
  gives a far one with U+FFFD in place of its bytes, so a name with U+FFFD
  that no `lstat` finds is read as such; `--delete` leaves such a name in
  its target, with a note. Each other item that fails (a loop, a depth past
  64, a listing or a link that cannot be read, a refused name) is said once,
  as is each failed file of a list of sources; the rest goes on, and the exit is the first failure's,
  in the order of the sources. With `--jsonl` each failure is an `error`
  object. `--exclude PATTERN` (repeatable; `*` and `?` within a name; with
  a `/`, from the root of the copy) and `--exclude-from FILE` (a pattern a
  line; `#` starts a comment; a FILE that is not UTF-8 text is 65, T-1129)
  leave paths out, and nothing else does: `cp
  -r` has no default excludes and reads no `.podsshignore`, which `podssh
  run` reads (T-475); `--dry-run` says each action
  (`mkdir`, `copy`, `link`, `hardlink`, `backup`, `delete`, `skip`) and
  changes nothing, also for a source that is one file, with or without
  `-r`, and for `mv` (T-924, T-1128, `crates/podssh-cli/src/cp/dry.rs`); a
  directory without `-r` fails as the copy would (66). `--delete`,
  `--exclude` and `--exclude-from` go with `-r` (64). The plan names only what
  would change: a directory or a link that is there as the copy would make
  it is no action (T-934). With `--jsonl` each action is
  `{"event":"plan", "action", "source", "destination"}`, with `"target"`
  for a `link` or a `hardlink` (what it names) and `"reason"` for a `skip`;
  a key that does not apply is null (`source` of a `delete`, `destination`
  of a `skip`). `mv -r` removes the source once each item of it is
  copied, and leaves a special file and the directories that hold it, and
  says so. `--delete` goes on past a special file, and never deletes its
  name. With SFTP on both ends, `cp -r A:src/. B:dst` streams the
  contents into `dst`. Without the final `/.`, an existing destination
  directory receives a subdirectory named `src`. Recursive transfers need
  both SFTP sessions and cannot use the temporary-file path.
- **What a copy keeps** (T-146, `crates/podssh-cli/src/cp/meta.rs`): the
  source's permission bits always. From Windows, which has none (its read-only
  mark is not carried), a file that is replaced keeps its own, and a new file and
  a new directory get what the server gives one by itself (T-1373, T-1387), with
  `-p` too: 0600 under a umask of 077, as with stock `scp`. The server says it
  (`crates/podssh-cli/src/cp/bits.rs`): the first new file in a directory is opened
  with no mode, its mode is read, and it is made private before its first byte;
  one round trip more, once for a directory by each SFTP session at most. The
  record of a copy that broke keeps the mode. By exec, the command of the
  rename makes an empty file beside it for a moment (`.podssh-RANDOM-PID`), under
  the login's umask or the directory's default ACL, and gives its bits. A server
  that tells no mode leaves the file 0600, said at `-v`. A link in the place of the file gives way
  to a file with the mode of the one that it names. A copy between two servers
  through Windows takes the mode of its source on the first, 0600 where that one
  tells none. `-p` keeps the access and the
  modification times too (`scp -p`, `sftp -p`, `get -p` and `put -p` as
  well), and with `-r` each directory's, set after its files; `--owner`
  keeps the owner and the group by number where the side that writes may
  give a file away (root), and says once where it could not. Each is set
  on the temporary file before the rename; a side that refuses the mode or
  the times fails the copy, and the destination stays as it was. Where a
  server's rename changes the times (Cygwin's sets the access time), they
  are set once more after it. A block of 64 KiB of zeros, aligned in the
  file, is a hole, never sent, and the size is set at the end: up when the
  source has holes (fewer blocks than its size, or the sparse attribute on
  Windows), and both ways with `--sparse`; not with `--parallel` or
  `--delta`, which may write a block again. Within one `-r` upload, two
  names of one file (one device and inode; on Windows one volume and file
  index) arrive as one file with two names, by `hardlink@openssh.com`, else
  as two files, said once. SFTP
  version 3 carries the times in whole seconds from 1970 to 2106 and no
  inode, extended attribute or ACL: those, a far source's hard links, and
  the owner on Windows are not kept.
- **`--inbox`** (T-1172, `crates/podssh-cli/src/cp/inbox/`) puts one file in
  a session's inbox on the host and prints its absolute path there, alone, on
  stdout: `podssh cp --inbox [--session NAME] SRC HOST:`, or with the bytes
  on stdin, `podssh cp --inbox --stdin-name NAME HOST:`. A terminal that
  pastes a file, or a process that wants one on the host, calls it and types
  or reads the path. The inbox is `~/.podssh/inbox/SESSION/` (the session
  `default` with no `--session`: 1 to 64 letters, digits, `-`, `_` and `.`,
  no leading dot). Each directory of it is made with mode 0700 and checked
  with `lstat` (a link is never followed; a mode that lets others in is set
  back or the upload is refused), each file has mode 0600. The stored name is
  `MILLISECONDS-NONCE-BASE`: the time, a random 32-bit part (a pid is not
  unique across PID namespaces) and the base name with `/`, `\` and each
  control character turned into `_` and a leading dot too, at most 120
  bytes; `../x` stays a name inside the directory. `--inbox-max BYTES`
  (default 64M) refuses a file before it is sent (64), and a stream as it
  passes it; `--inbox-total BYTES` (default 1G) bounds what the session's
  directory holds, summed from its listing (73); the host's free space is
  read with `statvfs@openssh.com` where the server has it, and a file needs
  1 MiB more than its size. The bytes go into `.partial-*` beside the stored
  name, are synced, and a rename ends it; a failure removes the side file.
  SFTP only (exit 69 on a host with none); no resume, no digest, none of the
  other flags of `cp` (64), and `mv` has none. With `--jsonl` one object,
  `{"event":"inbox","path":...,"bytes":...}`. Removal of an inbox with its
  session's record waits for T-1165.
- **`--inplace`** (T-147, `crates/podssh-cli/src/cp/in_place.rs`) writes
  into the destination itself, with no temporary name and no rename: the
  file keeps its inode, so its other hard links and each program that
  holds it open see the new bytes, no second copy needs room, and no name
  is added to its directory. It is opened with no truncation, written, and
  cut to the source's size; the digests are compared as for each copy.
  podssh says first, on stderr, that a copy that fails leaves its
  destination damaged, and each failure after the first write names the
  destination as damaged (a mismatch exits 70). The file that it would
  write is refused when it is a symbolic link or a directory (64), here
  before anything connects; a destination that is a directory takes the
  file under the source's name, as a copy without `--inplace` does (T-932:
  the refusal is of the name written, never of the directory that holds
  it). A copy that broke goes on at its offset in the destination;
  with `--delta` only the changed blocks are written into it, and no
  `copy-data` is needed; `mv` removes the source only after the check. By
  exec, the first attempt writes with `cat >` (a truncation keeps the
  inode) and a later one appends. No holes are made in place.
- **A destination that is a device or a FIFO** (T-1038,
  `crates/podssh-cli/src/cp/special.rs`) takes the bytes into itself, as
  OpenSSH's `scp` and `sftp` write them: opened to write with no new name,
  no truncation, no rename and no change of its mode or times, so
  `/dev/null` stays a device even as root. Here the check is `metadata`
  (through a link); there it is a `stat` of the destination, by SFTP, or
  `test` by exec. Nothing can be read back from it: down, the far digest
  of the source checks the bytes that came; up, the verifier is
  `none: a device keeps no bytes to read back`. A FIFO here is opened with
  no wait, so one that no process reads is refused at once (73); a socket
  is refused (73). A copy into one that broke does not start again (a
  FIFO's reader has its first bytes). `mv` within one server, and a copy
  within one server (`copy-data`), refuse to rename onto one (73).
  `--result-file` takes the same check.
- **A destination that is there** (T-473,
  `crates/podssh-cli/src/cp/clobber.rs`), with the names of GNU `cp` and
  rsync, as OpenSSH's `scp` has none (`scp -n` stays an unknown flag, 64).
  `-n` (`--no-clobber`) leaves it as it is: the copy looks first, before
  any byte goes (`lstat`, here `symlink_metadata`), says `DST: there, so
  not replaced` once at the default level, and the file is a skip, with
  exit 0. A name that comes during the copy stays too: the verified file
  takes its name by a hard link (`hardlink@openssh.com`, POSIX `link()` on
  OpenSSH's server; here `std::fs::hard_link`; by exec `ln`), which never
  takes a name that is there, then its temporary name goes. With no hard
  link, the look is the guard, and `-v` says so; with `--inplace` too, as
  the bytes go into the name itself. `-u` (`--update`) copies a file when
  its destination is missing, when the source's time of change is later,
  or when the times are equal and the sizes differ, as rsync's does; the
  times in whole seconds, as `podssh run` compares them. A file that stays
  is said at `-v`; a time that is not known (by exec, no `stat`) copies the
  file, said at the default level. `-b` (`--backup`) keeps the old file at
  its name with the suffix `~` (`--suffix SUFFIX`): a hard link of the old
  file takes that name before the rename (an older backup there goes
  first), so the destination's name is never missing; with no hard link, a
  rename of the old file first, which `-v` says. With `--delete`, a name
  that ends with the suffix, and a directory that holds one, are never
  deleted, as rsync protects its backups. A link of a tree under `-n` or
  `-u` is made only where its name is missing or names the same, as a link
  has no time of the source's; under `-b` the old one takes the suffix.
  `mv -n` and `mv -u` keep each source that they did not copy. Between two
  servers the look is at the second, before any byte goes there; the
  first leg keeps the source's time for `-u`. `-n` with `-b`, `-b` with
  `--inplace`, `--suffix` with no `-b`, and a suffix that is empty or
  holds a `/` are refused (64). Each file left out counts as skipped in
  the summary, and is a `skipped` object with `--jsonl` (`"why"`: `exists`
  or `not newer`); the `done` object of a copy with a backup gains
  `"backup"`; `--dry-run` says `skip SRC: exists`, `skip SRC: not newer`
  and `backup DST -> DST~`.
- **Progress** (T-145, T-472). One gauge for
  the run, which each road feeds: a file in one stream, the chunks of
  `--parallel`, the files K at once and the copy by exec. On stderr, when
  it is a terminal and `-q` is not given, one line that a carriage return
  rewrites, 4 times a second at most: for one file the name, the bytes of
  the total, the percent, the rate and the time left; with several, the
  file in flight, the run's files done of its files, its bytes and its
  rate, one line for the run and not one for each file at once. Where
  stderr is no terminal, `cp`, `mv` and `run` write a plain line each 10 s
  once the run has passed 10 s, with no carriage return and no escape
  (`podssh: 3 of 20 files, 1.2 MiB in 10 s (122.9 KiB/s); now NAME, 40.0
  KiB of 80.0 KiB`), so that a copy that lasts shows that it lives and a
  short one writes none; `scp`, `sftp`, `edit` and `job` write none there,
  as OpenSSH's `scp` and `sftp` write none. A control character of a name
  is a `?` on either line. `-q` and `PODSSH_PROGRESS=off` silence both;
  `PODSSH_PROGRESS=line` draws the terminal's line whatever stderr is.
  With `--jsonl`, a file making progress gives a `progress` object at most
  once per second. Trees of short files also report while bytes move.
  `stream` identifies the worker that advanced the file, within this run.
  `bytes` and `total` are file offsets and sizes. `rate` is bytes per second
  since the file started, excluding earlier bytes. `files` counts finished
  files, `total_files` counts files known so far, and `run_bytes` counts
  bytes moved in this run, including repeated writes. A `done` object
  includes `resumed_bytes`. The final `summary` gives logical bytes and
  rate, `files` (copied, renamed and unchanged) and separate counts.
  Treat names as JSON strings, including escaped line breaks. Read byte
  and file counts as 64-bit integers. An `error` has a stable `kind`
  and numeric `code`. A handled signal or overall timeout gives a summary with `partial: true`,
  its exit code, and the progress totals known at cancellation. A forced kill can end the stream at any event.
- **The summary** (T-472). At its end a run of `cp` or `mv`, and the copy
  of `podssh run`, says on one line at the default level what it did:
  `3 copied (3.1 MiB), 2 unchanged, 1 skipped, 1 failed, in 12.0 s (264.5
  KiB/s)`. Each count of zero is left out but the first, and so are the
  bytes and the rate when nothing was copied; unchanged counts the files
  that `run` left as they were, skipped a device, a FIFO or a socket of a
  tree and a file that `-n` or `-u` left out (T-473), left out the paths of
  a tree's source that an exclude left out, each named at `-v` with its
  pattern (T-475), and failed each failure. It comes also after a
  failure, before the run's first error, which waits for it, so that the
  error that gives the exit code stays the last line: one rule for a
  failure before any file, a file's, and an item of a tree's (T-1129); each
  later failure is said when it comes. An interruption and the `--timeout`
  say the error that waited before their own line. `-q` silences it; with `--jsonl` a `summary` object on
  stdout takes its place (`copied`, `bytes`, `renamed`, `unchanged`,
  `skipped`, `left_out`, `failed` and `seconds`). A move that the server
  renamed counts as `renamed`, with no bytes, not as copied (T-933):
  `1 renamed, in 0.1 s`. `run` says it before the command starts, so
  that the command's stdout stays its own. A dry run gives none, nor a run
  that the `--timeout` ended, whose records went with it, nor `scp` and
  `sftp`, which keep the output of OpenSSH's.
- **An interruption and a limit** (T-145). The first SIGINT or SIGTERM
  (Ctrl-C on Windows) ends the copy in
  flight, keeps the temporary file and its side file, names them, and
  exits 130; the same command then goes on from them; a second signal ends
  podssh at once. The line of `--timeout` (75) names them too, and the
  bound as it was given (`1 ms`, `2 s`, T-931). `-l LIMIT` (`cp`, `mv`, `scp`, `sftp`) is OpenSSH's, in
  Kbit/s: a token bucket before each request, requests of 10 s of bytes at
  most, and about one second of them in flight.
- **`--delete`** (T-144), with `-r`, makes the copy's root a mirror: what
  it holds and the source lacks goes, a directory after what it holds, at
  the end of the run and only when each copy of the run succeeded; after a
  failed copy nothing goes, and stderr says so. An excluded name never
  goes, nor the file that a link names (the link goes). A root of a file
  system and the home directory are refused as the root (64). `--dry-run`
  lists each `delete`; at the end stderr gives the number of deletes, and
  `-v` and `--jsonl` give each one.
- **A server with no SFTP subsystem gets a copy by exec**
  (`crates/podssh-cli/src/cp/byexec.rs`), and podssh says so once. Each
  step is one command on a channel with no pty, `sh -c 'SCRIPT' sh PATH...`:
  the login shell, POSIX or not, only starts `sh`, and each path is one
  quoted word. A path with a newline or a NUL has no such word and is
  refused (64).
- A probe finds the far tools first: `cat`, `wc`, `mv` and `rm` are needed;
  `chmod`, `base64` and the digest tools are used when they are there. Then
  the 256 byte values go through `cat`. When they come back unchanged, the
  bytes go raw; else through `base64`, which adds a third to what counts
  against the relay, or the copy is refused. With no POSIX `sh`, or a
  needed tool missing, the copy exits 69 and names what is missing.
- Each answer comes after a random marker, so text that a login prints
  first (a start-up file, a `ForceCommand` banner) is never taken as data.
  The temporary name, the digests and the rename (`mv -f`, atomic on one
  file system) are those of the SFTP road. A copy down keeps mode 0600: no
  portable command reads the far file's mode; with `-p` or `--owner`,
  `stat` gives it (GNU's and BusyBox's `-c`, else BSD's `-f`), where the
  server has one. Up, `chown`, `chmod` and `touch -t` (in UTC) set what a
  copy keeps on the temporary file before `mv`; with no `chmod` a new file stays
  0600. A copy within one server
  goes through this host. Each step with no file data waits 15 s at most.
- `--jsonl` prints one object per file: `{"event":"done", "source",
  "destination", "bytes", "sha256", "verified_by", "atomic"}`, with
  `"delta"` too after `--delta` (T-470), or
  `{"event":"error", "source", "message", "code"}`, one for each failure;
  and `{"event":"skipped", "source", "why"}` for each special file of a
  tree (T-476), and each file that `-n` or `-u` left out (T-473), with
  `"backup"` in the `done` object of a copy that kept the old file.
- Each SFTP reply with no file data waits 30 s at most, each read or write
  60 s (T-133); `--timeout` bounds the whole copy, the login included, and
  with no terminal it is required, or `PODSSH_TIMEOUT` in its place (64
  with neither): nobody may be there to stop a run that waits. `scp` and
  `sftp` take it as a bound and need none (T-508).
- **A copy goes on after a broken connection**
  (`crates/podssh-cli/src/cp/resume.rs`): a relay close, a lost link or a
  step with no reply keeps the temporary file, and a new connection writes
  on at the offset below which each byte is in it; by exec, once the far
  file stands still (two sizes 2 s apart), up with `cat >>` and down with
  `tail -c`. With `--retry-for DURATION`, the time without progress after
  a break defaults to 5 minutes. Backoff between attempts stops at 10 seconds.
  The overall `--timeout` still applies. A refused login, a host key other than
  the first connection's, or another answer ends it at once.
- A private tree journal keeps the original destination layout and SHA-256
  of completed files. On restart the client checks both sides before reusing
  a file, even when sizes and modification times match. An interrupted file
  continues from the saved offset or completed chunks. A file too small to
  checkpoint is sent again. No cache means no persistent restart record.
- The offset is kept across runs too, in a private side file of the cache
  directories (`podssh-cp-*.resume`, never a byte of the file): the same
  command, run again, goes on while the source is as it was; else it
  starts over and says so. The digest covers the whole file: a continued
  copy whose digests differ starts once more from the first byte, then
  fails. A copy that fails for good before its first byte (a destination
  that cannot be written) keeps no side file and no lock file, and its
  temporary file, if the server made one, goes (T-930). The lock file
  (`podssh-cp-*.resume.lock`) goes when its copy lets it go, while the lock
  is still held, so none stays empty in the cache (T-1129); a run that takes
  a lock checks that its file is still the one at the name, and else opens
  it again, so a lock file removed under it guards nothing twice. The state of the
  source in the side file has a form of its own (`local LEN NANOS DEV:INO`,
  `sftp SIZE MTIME`, `exec LINE`, `-` for what is not known), and a side
  file in the earlier form, Rust's `Debug`, is still read (T-929).
- **Each failure is one line in the system's words** (T-929,
  `crates/podssh-cli/src/cp/words.rs`): Rust's `(os error N)` is left out
  of each line of `cp`, `mv`, `scp`, `sftp` and `edit`, and a connection
  that failed for one cause says that cause alone, not a second line. A
  note of `-p` or `--owner` names the destination, never the temporary
  name (T-937).
- **Before the relay's limits** (64 MiB both ways, 12 h for each session),
  a copy opens a new session and goes on at its offset, with no wait: it
  counts each session's payload bytes and age against a budget of 60 MiB
  and 11 h 30 min (`docs/relay.md`, "Limits that users see";
  `PODSSH_SESSION_BUDGET` lowers the bytes). Each new connection meets the
  first one's host key, and logs in as the first did: a key that a
  passphrase opened, or a password that the server took, is kept in memory
  for the run, so no new question comes. `--direct` has no such limit.

### Copy exit codes

| Exit | Meaning |
| --- | --- |
| 0 | Completed, including intentional skips |
| 64 | Invalid arguments |
| 65 | Invalid or oversized exclude file |
| 66 | Source missing or unreadable |
| 69 | Server or required service unavailable |
| 70 | Session or integrity failure |
| 73 | Cannot create or replace the destination |
| 74 | Output could not be written |
| 75 | Time limit reached. Retry the same command to resume |
| 77 | Login refused |
| 78 | Configuration or capability error |
| 130, 143 | Interrupted or terminated. Rerun to resume |

## `podssh mv`

`podssh mv SRC... DST` moves files, with the operands and the flags of `cp`
(`crates/podssh-cli/src/cp/moving.rs`).

- **Within one server, the server renames**, and no byte moves:
  `posix-rename@openssh.com` (else the rule of `cp`: remove, then rename,
  said), or `mv -f` by exec. When the server fails the rename for a reason
  of its own (two file systems), the move is a copy and a delete, said
  first.
- **Between hosts a move is not atomic**, and podssh says so on stderr
  before any byte moves: the copy of `cp`, its digest check, then a delete
  of the source. Between two servers, a third connection removes it.
- **The source goes last**: after the digests matched and the rename onto
  the destination succeeded, and only while it is still the file that was
  copied: the same size and time of change; here the same file (the device
  and inode, or on Windows when it was made); by exec the same line of
  `ls -lnid`; and where a digest command runs on its side, the same bytes.
  A source that changed stays, and the move exits 66. A delete that fails
  exits 70 and says that the copy is complete and verified: the data is
  then in two places, never in none.
- One file named twice is refused (64): as typed (`host:a host:./a`), here by device and inode
  (`m2 ./m2`, a hard link; on Windows the canonical path, T-1221), all before anything connects;
  or by the server's answer (`realpath`, or `test -ef` by exec).
- `--jsonl` adds `"source_removed"` to each `done` object; a rename has no
  digest (`"sha256": null`) and `"verified_by": "rename"`.
- **A directory within one server** (`mv -r`, T-933,
  `crates/podssh-cli/src/cp/moving_dir.rs`): the server renames it, as a
  file, into a directory that is there under its own name; a directory
  never replaces a name that is there already (73; with `-n` or `-u` the
  source stays, exit 0), and a directory never moves into itself (64).
  Without `-r` a directory source says `mv -r moves it` (66). A file
  replaces a file that is there, as `cp` and GNU `mv` do, and `-n`, `-u`
  and `-b` keep it (T-1128). The login directory (`host:`, `host:.`) never
  moves (64, before anything connects): its move would rename the home or
  empty it; `cp -r` copies it.
- **`--dry-run`**, with or without `-r`, moves nothing and removes nothing
  (T-924, T-1128): a rename
  within one server is planned as `rename SRC -> DST`, a move between
  servers as a `copy` and a `delete`.
- **The record** (`--result-file`): `removed` names each source that went;
  with `-r`, each file, link and directory of the tree, the files first
  (T-925).
- **`-n`, `-u` and `-b`** (T-473) are `cp`'s: a source whose destination
  stays is not moved and stays, and `mv -r` leaves it with the directories
  that hold it. Within one server, `-n` moves by a hard link
  (`hardlink@openssh.com`, by exec `ln`) and the removal of the source's
  name, so a name that came since the look stays; `-b` keeps the old
  destination before the rename.

## `podssh scp` and `podssh sftp`

Each takes the command line of OpenSSH's own (`crates/podssh-cli/src/flags/scp.rs`,
`crates/podssh-cli/src/sftp/`), and copies as `cp` does: over SFTP (or by
exec for `scp`), under a temporary name, verified by its digest, then
renamed.

- **Each letter of OpenSSH 10.3p1's usage parses**: supported, accepted
  with no effect (`scp -3`, `-s`, `-T`; `sftp -a`, `-f`, `-N`), or refused
  by name with what to use instead. `-s`, `-R` and `-B` are switches on
  `scp` and take a value on `sftp`, so each verb has its own table.
  `scp -B` is `BatchMode=yes`; `sftp -s NAME` names the subsystem.
- **The requests in flight and their size** (T-140): `sftp -R COUNT` and
  `-B BYTES`, and `-X nrequests=COUNT` and `-X buffer=BYTES` of both, as
  OpenSSH reads them (`K`, `M` and `G` scale a size; the last of each
  wins). A count is 1 or more, and a size 1 to 256K bytes; out of range is
  a usage error (64) that names the flag. podssh keeps 64 requests and 512
  KiB in flight at most, and the size within the server's limit.
- **A URI operand**, `scp://[user@]host[:port][/path]` (or `sftp://`), is
  read as OpenSSH's `parse_uri` reads it: the path after the first `/` is
  under the login directory, `//` makes it absolute, the user and the path
  are percent-decoded, and the port is that operand's own. `cp` and `mv`
  take URIs too.
- **A node of a pair** (T-296): an operand of `scp`,
  `node://[user@]NAME[/ROUTE]:path`, and a destination of `sftp`,
  `node://[user@]NAME[/ROUTE][:path]`, reach the node as `cp` reaches it;
  `-P`, `-J` and `--direct` with a node exit 64. A member of the net is
  reached by its name alone, as for `cp` (T-453).
- **`--timeout DURATION` bounds the whole run and is never required**
  (T-508, the operator's ruling Q72): the login, each file and, for `sftp`,
  the batch, with `PODSSH_TIMEOUT` as its default, and 75 when it passes,
  as for `cp`. With no terminal it is not asked for, as OpenSSH's `scp` and
  `sftp` run in pipes with no such flag, and each wait of a copy has its
  own limit: `ConnectTimeout` the login's (60 s by default), 30 s each SFTP
  reply with no file data, 60 s each read or write. `cp` and `mv` need it
  with no terminal (64), as nothing else bounds the whole run there. The
  gate reads the row of `--timeout`: `optional` is a bound that is never
  required (`crates/podssh-cli/src/flags.rs`, `FlagRow`). Usage errors are
  64 where OpenSSH gives 1.
- **`sftp -b FILE`** (`-b -` for stdin) runs each line in order and prints
  it first, as written (`sftp> -rm x`, as OpenSSH's `sftp` prints it,
  T-1131); `@` before a command keeps the line from being printed, and `-`
  keeps its failure from ending the batch, a line that podssh refuses
  included. Else, on a terminal, `sftp`
  asks at a prompt; with no terminal and no `-b` it refuses (64). A
  destination whose path names a file fetches it and ends.
- **A get or a put that ends early** (T-1131) keeps its part and the side
  file of `cp`, named by the server, the port, the direction and both
  paths (`crates/podssh-cli/src/sftp/kept.rs`). The first SIGINT or
  SIGTERM ends the run as it ends `cp`'s: `podssh sftp: interrupted; the
  partial copy stays at ...` with its record, and 130 (143 at SIGTERM,
  whose line says `interrupted by SIGTERM`). The same batch run
  again goes on in that part while the source has the same size and time
  of change; else the part goes and the copy starts over. So `sftp -a`
  and `reget` need nothing more. One session holds the batch: a get or a put whose connection breaks takes no new one, where `cp` does; its line names the part and its record for `reget` or `reput` (70, T-1223).
- The commands: `get` and `put` (`reget` and `reput` are the same: each goes
  on from a part that a run left, T-1223; `-p` keeps the times, as `sftp -p` does
  for each), `rename`, `rm` (with `*` and `?` in the
  last name), `mkdir [-p]`, `rmdir`, `ls [-1afhlnrSt]`, `cd`, `lcd`, `pwd`,
  `lpwd`, `chmod`, `df [-hi]` (`statvfs@openssh.com`; a server with none,
  as `podssh serve`, fails it with 69, T-936), `help`, `version`,
  and `bye`. `put` takes `*` and `?` in the last name of a local path, as
  OpenSSH's `sftp` expands one: each file that matches goes, in order, and
  a pattern that matches nothing is 66 (T-937); `get` and `rm` take them in
  the last name of the server's path; with either, a name that starts
  with a dot matches only a pattern that does. `lcd` says `no such
  directory` for one that is missing, and `not a directory` for a file.
  `symlink OLD NEW` and `ln -s OLD NEW` make a symbolic link (OLD as
  typed), `chown` and `chgrp` set an owner or a group by number, `lls`
  lists a directory here and `lmkdir` makes one (T-1051). `ln` with no
  `-s` (a hard link), `lumask`, `progress`, `copy` and `lchdir` are
  refused by name with 70, as EXIT STATUS gives a command that is not
  implemented; `help` lists them. `!command` runs nothing here: 64.
- **`ls` lists as OpenSSH's sftp does** (T-471,
  `crates/podssh-cli/src/sftp/listing.rs`; `do_ls_dir`, `do_globbed_ls` and
  `ls_file` of OpenSSH 10.2p1 to 10.6p1). Without `-l` or `-1` the names go
  in columns of the width of the terminal on stdin, else 80; `-1` puts one
  a line. `-l` gives OpenSSH's long form, seven columns: the mode with the
  type letter of each kind (`-`, `d`, `l`, `p`, `s`, `c`, `b`) and the
  set-id and sticky bits, `?` for the link count (SFTP version 3 carries
  none), the owner and the group 8 wide at least, the size 8 wide, the time
  of change in the local zone (the hour within half a year, else the year),
  then the name as typed. For a directory, each entry is the line that the
  server wrote (its long name), as OpenSSH prints it, unless the server
  names owners by number (`users-groups-by-id@openssh.com`, asked once for
  a listing) or `-n` or `-h` is given; then podssh makes the line, and also
  for an entry that came with no long name. A file or a pattern always gets
  the line made here. `-n` gives the numbers, as OpenSSH 10.4p1 and later
  do (10.2p1 and 10.3p1 still named them), `-h` the sizes as `fmt_scaled`
  (`512B`, `1.5K`, `5.0M`). `-t` sorts the newest first, `-S` the largest
  first, `-r` turns the order round, `-f` keeps the server's (and `-r` does
  nothing with it); `-a` shows the names that start with a dot. A path is
  shown before each name (`ls dir` gives `dir/a`); a pattern, in the last
  name, matches a name that starts with a dot only when it starts with one,
  `.` and `..` too, as OpenSSH's glob does.
- **`get -r` and `put -r`** (or `-R`; each `get` and `put` after `sftp
  -r`) copy a directory with T-143's walk, its checks of names and its copy
  of each file (`crates/podssh-cli/src/cp/tree_conn.rs`): each link as a
  link, a device, a FIFO or a socket skipped with a note and no failure
  (T-476), each directory's
  mode (and with `-p` its times) after its files, and a name of a far
  listing that is not one component refused. Into a directory that exists
  the tree goes under it, with its own name; else it takes the name given.
  The batch prints its line once, as for one file; an item that fails is
  said, the rest goes on, and the command fails at its end with the first
  failure's code. Each file goes over the batch's session, as a `get` or a
  `put` does: a broken session ends the command, and no side file is kept.
  Several sources that a pattern names (`get -r dir*`) each go under the
  local directory, with their own names.

## The record of a copy: `--result-file`

`cp`, `mv`, `scp`, `run` and `sftp` take `--result-file FILE` (T-486,
GitHub #97, `crates/podssh-cli/src/cp/result.rs`): at the end of each run,
also of one refused before it connected, one JSON object in FILE, so that a
harness reads what happened with no parsing of stderr and no sum of the
events of `--jsonl`, which stay as they are.

- **The keys of `ssh --result-file` keep their meaning**
  (`crates/podssh-cli/src/ssh/result.rs`), and each verb adds keys:
  `schema` (1), `verb`, `exit` (the code that podssh exits with),
  `failure` (the class, or null), `error` (its words, or null),
  `duration_ms` and `relay` (`host`, `close_code`, `reason`, and
  `sessions`, the relay sessions that the run opened: a copy past the
  relay's limits opens more than one; null with no relay). `ssh`'s own
  object keeps its keys, with no `verb`: a reader of it compares it whole.
- **The classes**: those of T-054 where the connection failed, as the
  run's own record says (`connect`, `relay`, `host-key`, `auth`); `copy`
  for a source, a destination, or a step that the server refused (no SFTP
  after the login is one); `verify` for digests that differ; `session` for
  a session that broke; `timeout` after `--timeout` (75) and `interrupted`
  after a signal (130); `usage` and `config` for a refusal before anything
  connects (64, 78).
- **The copies** add `files` (`sent`, `unchanged`, `skipped`, `deleted`,
  `failed`, as the summary counts them) and `transferred` (`up` and `down`:
  the bytes of the files through this host, with `--delta` the blocks that
  went, none for a rename or a hard link, and both ways between two servers
  through this host). `bytes` is null: it is the streams of a command in
  `ssh`'s object, and a copy runs none. After `--timeout`, `files` and
  `transferred` are null, as the run's counts went with it (T-472). `mv`
  adds `removed`, the sources that it removed once their copy was verified.
- **`run`** adds the `status`, `signal`, `end` and `bytes` of its command,
  as `ssh` gives them; `bytes` is null when the command did not run, as
  after a copy that failed. Its `transferred` is up alone.
- **`sftp`** adds `commands` (`run`, `failed`) and `failed_command`, the
  line of the batch whose failure ended it, as the user wrote it, or null;
  a fetch of the destination's file is one command. Its unit is the
  command: it has no `files` and no `transferred`, and `bytes` is null.
- The facts are the run's own: its outcome, and the record of its own
  scope (`podssh_ssh::outcome::Scope`, T-484), which its connections and
  the command's session write, never the process's. A new file is made for
  its owner alone (mode 0600 on Unix), by the one writer of `ssh`'s: it is
  written under a private name beside FILE, then renamed onto it, so a
  file that was there, with its mode, is replaced (T-928); a FIFO or a
  device takes the object as it is. `-` is refused (64), as stdout is the
  run's. A FILE whose directory is missing, or is not a directory, is
  refused by `cp`, `mv`, `scp` and `sftp` before anything connects (73);
  a FILE that still cannot be written at the end is a line on stderr, and
  a run of theirs that succeeded then exits 73, as its record is missing
  (T-928). `ssh`, `run` and `each` keep their exit code.

## `podssh edit`

`podssh edit [user@]host:PATH` changes one file of a server in an editor
here (`crates/podssh-cli/src/edit/`), with the connection flags of `cp`;
on a terminal no `--timeout`: a person decides how long an edit takes.

- **The fetch** is the copy down of `cp` (a temporary name, the digests, a
  rename; a new connection after a break), into a new directory of mode
  0700 in the cache directories (`edit-RANDOM`), as a file of mode 0600
  with the far file's name, so that the editor knows its kind by its name
  or its extension; a name that this system cannot hold becomes `file` with
  the extension. podssh records the far file's size and time of change (by
  exec, the line of `ls -lnid`), its SHA-256 and its mode. A
  `PODSSH_CACHE_DIR` that refuses the copy is said once, with why and where
  the copy went, as each file of the cache says it (T-1041).
- **No session while a person edits.** The connection closes before the
  editor starts: no relay session waits, so its idle limit (180 s) and its
  12 h cap cannot end an edit, and a lost link costs nothing. The second
  connection meets the first one's host key and logs in as the first did,
  with no second question (T-136, T-137).
- **The editor** is `VISUAL`, else `EDITOR`, else `vi` when a probe finds
  it on `PATH` (`AGENTS.md`, rule 3); with none, the exit is 78 and the
  message names `EDITOR`. A value is a program and its words, split at
  blanks with no shell, or one program whose path has a blank. The editor
  runs on this terminal: `edit` needs a terminal on stdin and stdout (else
  64, checked after the editor's choice, so that a test with no terminal
  reaches both refusals; the refusal names `--no-terminal`). While it runs,
  SIGINT and SIGQUIT are ignored here (on Windows a listener holds Ctrl-C),
  so the keys are the editor's.
- **`--no-terminal`** (T-510) runs an editor that needs no terminal, a
  script that changes the file in place (`EDITOR='sed -i s/a/b/'`): its
  stdin is `/dev/null` (`Stdio::null`), its stdout goes to podssh's stderr,
  so podssh's stdout stays empty, and the check of the far file before the
  send is the same, so an agent gets the check that `cp` has not. With no
  terminal it needs `--timeout` or `PODSSH_TIMEOUT` (64 with neither, the
  gate's words of `cp`), which bounds the editor's run: when it passes,
  podssh kills the editor, sends nothing and exits 75; the first SIGINT or
  SIGTERM does the same with 130; a copy that holds a change then stays,
  named. `--timeout` without `--no-terminal` is 64, and `PODSSH_TIMEOUT` is
  read only with it: on a terminal a person decides. A flag, not a guess
  from `EDITOR`: podssh cannot tell an editor that needs a terminal from
  one that needs none, and `vi` with no terminal waits for ever. So with
  `--no-terminal` the fall back to `vi` is gone: `VISUAL` or `EDITOR` names
  the editor, an empty value counts as unset, and with neither the exit is
  78 (T-998).
  An editor whose program returns while its window stays open leaves no
  change when it returns, and the copy goes: give it its flag to wait, as
  `code --wait`.
- **The check before the send.** A copy whose SHA-256 did not change sends
  nothing (exit 0). Else a new connection compares the far file with the
  record: its size and time of change (by exec, the line of `ls -lnid`),
  then its SHA-256 (`sha256sum` over exec, else a second read), as a write
  in the same second keeps the size and the time. When the far file
  changed, nothing is sent and the exit is 73: a change made there is never
  overwritten. The check and the rename are a moment apart; no lock of
  SFTP version 3 closes that moment.
- **The send** is the copy up of `cp`, with the far file's mode on the
  temporary file before the rename, so the name never has another mode.
  `Shape::mode` carries it to both roads; without a mode from the server,
  the file gets the copy's mode, from Windows 0600, and podssh says so.
- **A symbolic link stays a link**: over SFTP, `lstat` finds it and
  `realpath` names the file that the edit changes; by exec, where no
  portable command names that file, a link is refused (66).
- **The copy here** goes after a success. After a failure it stays and is
  named when it holds a change, with its directory: `your copy stays at P;
  rm -r DIR once you merged it`; and goes when it holds none. A later run
  says once, at the default level, which kept copies are more than 7 days
  old (the newest file in each `edit-*` directory of the cache), with their
  directories, and removes none: each holds a change of the user's. An
  editor that
  ends with a status other than 0 sends nothing, and `edit` exits with that
  status (128 + N for signal N). The first SIGINT or SIGTERM while a file
  moves ends the run with 130: during the fetch nothing stays here; during
  the send the copy stays, named, with the far side's partial copy. A
  failed send names a partial copy only when the server made one: a
  temporary file that could not be opened (a directory that refuses it)
  is no partial copy, and its record goes (T-927).

## `podssh tx`

`podssh tx send FILE` and `podssh tx receive [DIR]` (T-831) move one file through the terminal of
a `podssh ssh` session, for a path where ZMODEM breaks: tmux, or another program that draws a
terminal of its own between the far shell and the session's pty, repaints what passes and drops
ZMODEM's control bytes (`docs/terminal.md`, "Where ZMODEM survives"). It is typed in the far shell,
so it needs podssh at the far end too: the same static binary. The near end is the `podssh ssh`
session's own watch, which asks where a file goes, or which file goes, as it asks for `sz` and
`rz`.

- **The words.** `send` takes one file; `receive` takes one directory at most, the current one with
  none. Any other shape is 64 before the terminal is touched. Its usage reads `send FILE | receive
  [DIR]`, one argument at most. It has no flag.
- **Each byte is printable ASCII, CR or LF**: the codec `pod_term::transfer` of PodUtils/podcrates,
  as `docs/terminal.md` ("The 7-bit envelope (T-831, step 2)") designs it. Nothing listens and
  nothing connects (`AGENTS.md`, rule 2): the session's terminal carries it all.
- **The file** comes as `cp` writes a copy: a temporary name beside it, the size and the SHA-256,
  then the rename. At the far end `receive` never replaces a name that DIR has: it skips it and
  exits 75. At the near end a name that exists asks `Replace it? [y/N]`, and only `y` replaces it.
- **The limits.** A terminal of 48 columns at least; each wait 20 s, the first 120 s; Ctrl-C or
  five CAN at the near end stop it at both ends. A question at the near end has no limit: the
  near end tells the far end that it waits (the frame `HOLD`). After a file is kept, `receive`
  waits 25 s more, reading its terminal, so that a confirmation that the terminal lost goes again;
  Ctrl-C or Ctrl-D ends that wait at once.
  The near end's question has no limit by design (`HOLD`): a person may be away, and the far end
  waits as long as `HOLD` keeps coming. A transfer that the near end never took, or that Ctrl-C
  stopped, leaves the far end's trigger and `STOP` lines on the screen (`docs/terminal.md`, "What a
  transfer that the near end never took leaves"); `clear` or Ctrl-L removes them.
- **Exit codes** (sysexits): 0 the file was kept; 64 a usage error, no terminal, or one too
  narrow; 65 the size or the SHA-256 differs, or the other end broke the protocol; 66 FILE or DIR
  cannot be read; 73 the file that came cannot be created in DIR, written or kept; 75 refused, skipped, cancelled,
  or no answer in time. The last line on stderr says which. A `send` whose file and SHA-256
  went, but whose confirmation did not come back in 20 s, exits 0 and says so.

## `podssh open`

`podssh open URL|FILE` (T-1169) asks the client of a `podssh ssh --allow-open` session to open a
link, or a file of the host. It is typed in the far shell, or is `BROWSER` there, so that a program
that prints `http://localhost:PORT` for a login opens it on the client and its callback returns.

- **The request** is one private OSC, `ESC ] 7502 ; open ; url|file ; BASE64 ST`, on the controlling
  terminal of the process (`/dev/tty`; inside tmux in its passthrough, which needs `allow-passthrough`).
  It needs no channel of its own, so it works through a standard sshd, and nothing connects or listens
  (`AGENTS.md`, rule 2). No answer comes back: the line says that the client was asked.
- **The near end** is the session's watch (`crates/podssh-ssh/src/open_serve.rs`), only with
  `--allow-open`, in a session with a pty and a local terminal, as ZMODEM is watched. The flag is off by
  default: any output of the host, a file that `cat` shows, could carry the sequence. The watch cuts the
  request from the output, says one line for each, and serves at most 32 in a session.
- **A URL** is http or https (the scheme table is `open_wire::target`); user information makes it
  a plain URL, never `localhost`. A `localhost`, `127.0.0.1` or `[::1]` URL needs its port: the client
  forwards that port as `~C -L PORT:127.0.0.1:PORT` does, refuses a port that something here holds, and then opens
  the URL. Any other URL is opened as it is.
- **A file** is named in full by the host. The client fetches it over SFTP on the session's own connection
  (`open_fetch.rs`: 64 MiB at most, a directory of mode 0700 with a name of 64 random bits, the file 0600, a
  name with no separator or control character), opens the path, and removes the directory at the session's
  end. With no SFTP it says so, and `podssh tx send FILE` is the way.
- **The opener** is found by a probe of PATH, never assumed (`open_client.rs`): `xdg-open` or `gio open`,
  `open`, and on Windows `rundll32` of the system directory. With none, the URL or the path is printed. The host
  can ask for a URL or a file, never for a command.
- **Exit codes**: 0 the request was written; 64 a word that is no URL or file; 65 a name that is not UTF-8; 66 FILE cannot
  be read; 69 no terminal.

## `podssh doctor`

`podssh man doctor` gives the checks. The rules behind them:

- `doctor` takes the relay settings of `ssh` and `proxy` (`--relay-host`,
  `--relay-addr`, `--ca-file` and their variables), so it checks the path
  that they use.
- **The sections at once** (T-511, the operator's ruling Q73). The
  sections that connect (the egress's probes, the quick tunnel's edge, the
  relay, the forwarders and each road that the run names, iroh and tor in a
  build with them, OpenTunnel, DERP, the public carriers, the pairs and the net, T-435) start together by default, each into
  its own part of the report, and the report keeps its order: a part's
  lines go out once each part before it has ended, the first that still
  runs line by line, as a run of one section at a time showed them. A run
  then takes about as long as its longest section, not their sum (22 to
  40 s in the testers' runs of `v1.0.0`, most of it the iroh relays, the
  DERP servers and the quick tunnel's edge). Each section still reaches its
  servers one after another, so a run holds at most one connection for
  each section that runs, five in a run with no flag, no stored pair and no member relay
  (the egress, the relay, OpenTunnel, DERP, the public carriers), with the one UDP socket of the
  line `nat` (T-641), and the relay's forward races its hosts as `ssh` does
  (Q10). `--jobs N` (1 to 64), or `DoctorJobs N` in the settings file,
  starts at most N together, in the order of the report; `--jobs 1` is one
  after another, as before. A bad value is 64 for the flag, 78 for the
  file.
- **`--quick`** (T-511) checks this host, the egress and the relay alone,
  what each run of `ssh` and `proxy` needs, with the section of each road
  that the run names (`--forwarder`, `--shadowsocks`, `--via`, `--vless`).
  It leaves out the quick tunnel's edge (its roots, `UDP out`, `edge
  road`), the line `nat`, iroh and tor in a build with them, OpenTunnel, DERP, the public carriers, the pairs and the net, and says
  so in its last line, `sections` in the section `left out`, as `????`: a
  check that did not run. The MCP tool `doctor` takes it as `quick`.
- **`--tier`** (T-706, GitHub #166) checks this host alone, with the lines of its
  section, and ends with one verdict of its capabilities in the section `tier`:
  `identity` (a user name, from the database or a variable, and the capability that
  binds a port below 1024, read from the sets of `/proc/self/status` and never
  changed), `exec` (the probe of the line `exec`: a copy of podssh ran from a
  directory, or none did), `terminal` (the line `pty`), `state` (the line `token
  cache`) and `resolver` (one class of the dialer's order: proxy, pins, system,
  cache, DNS over HTTPS, or none). Each is `ok`, `closed` or `????`; a
  capability that could not be read is `????`, never `ok`. A closed one is a fact:
  it never fails the run and counts as no check, and its line ends with
  "unavailable because of this" and the commands and flags that it closes, from one
  table in the code (`crates/podssh-cli/src/doctor/tier.rs`), whose test checks each
  verb and flag in it against the flag table. The `exec` rung is the path probe
  alone: no `memfd_create` and `execveat` probe, as no feature reads that rung yet.
  The serve side's tty routes (T-248) join the `terminal` rung when they exist. It
  ends the run before the egress, as `--hop` and `--stream` do. The MCP tool
  `doctor` takes it as `tier`. With `--hop`, `--probe`, `--policy`, `--dns-zone` or
  `--dns-server` it is a usage error (64), which it once passed over in
  silence (T-972).
- **What a prober sees** (T-1175, GitHub #400). `podssh doctor --probe
  HOST[:PORT]` checks this host, then makes one request for `/` with no token,
  through `HTTPS_PROXY`, and prints `probe` (the status line), `probe headers`,
  `probe body` (its first line), `probe tls` (the ALPN of the handshake) and
  `probe ech` (what ECH did, as the line `ech` says it). The line `probe note`
  says that a box that ends TLS in front of the host sees what the edge sees:
  this is a measurement of one request, never a claim of invisibility. With
  `--hop`, `--stream` or `--tier` it is 64
  (`crates/podssh-cli/src/doctor/probe.rs`).
- A flag of doctor that cannot be used is refused before any probe
  (T-972): a `--hop` whose host no dial takes (`bad host!:22`) is 64, as a
  bad port is; a word of `--h2-shape` is 64 and its line names the flag; a
  word of `PODSSH_H2_SHAPE` is 78 and its line names the variable.
- `ok`: the check ran and podssh can work with the result. A condition that
  podssh is made for (no listener, no pty, no user database entry, no DNS)
  is a fact and gives `ok`.
- `FAIL`: something that podssh or one of its fallbacks needs is broken: a
  proxy setting that cannot be used, no place to record host keys, a relay
  host that does not answer, no token, a forward session that fails or
  meets the wrong host key, or a clock more than one hour wrong.
- `????`: the check could not run. It never counts as `ok`, and it never
  makes the run fail.
- Servers are identified by equality (GitHub's published host key), never
  by the form of a banner. The lines `listen AF_INET` and `listen AF_UNIX`
  bind a socket (127.0.0.1 port 0; a file of mode 0600 in the temporary
  directory, and on Linux an abstract name), listen once with a backlog of
  1, accept nothing and close it at once; each says what the bind and the
  listen did, and which listeners of podssh can or cannot listen here (`-L`
  and `-D` on a port or a path, `pipe tcp-listen:` and `unix-listen:`, the
  control socket of `-M`, `podssh agent` and `podssh session`). A refusal is
  `ok`: no road needs a listener. With `PODSSH_LISTEN=no` no listen is
  tried, and the line says so. Proxy credentials and tokens are never shown.
- The line `shell` (Unix, T-222) names the shell that `podssh serve` would
  run, found as serve finds it (`SHELL`, then `/bin/sh` and the list after
  it, each checked and run with `-c 'exit 0'`), and each candidate passed
  over with its reason. No shell is `ok` too, a fact: serve then starts with
  `--no-shell` alone.
- `sshd` (T-590, GitHub #116), in the section `this host`: where this host
  has the sshd of a roost, looked for as the roost looks (above), and one
  dial of `127.0.0.1:22`, the roost's default TARGET, with its version line
  within 2 s, judged by the roost's own rule: `present at /usr/sbin/sshd;
  127.0.0.1:22 answers SSH-2.0-...`; `nothing listens at 127.0.0.1:22`,
  with what a roost needs; another first line; or `absent (...)`, with the
  command that installs one. Each form is `ok`: a host with no roost needs
  no sshd, so the line is a note, never a failure. The dial is of the
  loopback, so no proxy carries it and `PODSSH_OFFLINE` does not stop it.
- **Names and addresses** (T-366). Each road of the release binaries asks
  the proxy for a name, so a proxy of an allowlist of names and one that
  takes any public address answer those probes alike. Through a proxy, the
  line `IP CONNECT` asks for an address, the first resolver of DNS over
  HTTPS, sampled as each probe is, then does its TLS for that address, so
  that a `200` which carries nothing is named; the line `egress takes`
  names the case: names and addresses, names only (a road to an address,
  `--direct` to one, WARP's endpoint or Tor's first hops, cannot leave),
  addresses only, or neither. With no proxy, it comes of `direct TCP` and of
  DNS over HTTPS, which reaches its resolvers by their addresses.
- **A reset, a timeout, and the diagnosis** (T-487, GitHub #99). The dial
  and the TLS of `podssh-ws` keep the kind of the error that ended them
  (`podssh_ws::Cut`: reset, refused, timed out, closed with nothing,
  other), read from its `std::io::ErrorKind`, never from the system's
  words, which differ between systems (Windows says os error 10054 for a
  reset). The line `TLS reference` makes TLS with `github.com` on port 443
  by its name, its certificate checked, with doctor's trust: straight out
  with no proxy (one connection), else over the first `CONNECT` that the
  proxy took for `github.com:443` (no new connection); it is `ok` with what
  it met, a handshake, a reset or a timeout, as the other reference probes
  are. A reset and a close with nothing before the handshake ended are both
  the far end's, and read as a reset. After the counts, a line
  `diagnosis:` names a case that the handshakes of the roads (each relay
  host's `/health`, each DERP server's probe, each resolver of DNS over
  HTTPS that the check `DNS over HTTPS` asked, and each relay of n0's in a
  build with iroh, T-604) show beside the reference, and it counts as
  nothing: each relay host reset, none of the roads by a name timed out (a
  resolver is asked by its address, with no name, so its timeout says
  nothing of names), and `github.com`'s completed is an egress that resets TLS for each
  name that it does not list (`tls-names`: each road through the relay's
  name stays closed until the name is listed, and a road through a listed
  name serves: `--forwarder`, `--via`, a relay of your own), with each name
  whose handshake completed as evidence; each reset, `github.com`'s too, is
  an egress that resets each TLS handshake on port 443 (`tls-reset`); each
  timed out, `github.com`'s too, is a path that drops them and resets none
  (`tls-dropped`). Through a proxy the same cases read the TLS after its
  `CONNECT`; the resolvers, which `doctor` asks only with no proxy and
  straight at their addresses, count only beside a reference that went with
  no proxy.
- **The line `ipv6`** (T-253), in the section `relay`, after the relay
  hosts: whether an IPv6 target can be reached, with no connection of its
  own beyond one request. Through the first relay host that answered, by
  its `/relays.json`: `podssh relay serve` says in `egress.ipv6` whether
  its host routes IPv6 out (yes; none, and it refuses an IPv6 target before
  the upgrade; or `null`, it cannot tell), and in `known_by` how it knows
  ([relay.md](relay.md), "IPv6 targets"). The default relay says nothing
  of it, and the line gives its egress when last measured, on 2026-11-03:
  none, as each IPv6 target upgraded and then closed with `1011`. Direct,
  by this host's own probes, which send nothing: where a proxy takes a
  public IPv6 address, the proxy's way out decides and the line names the
  proxy by its address; else an IPv6 socket made and closed (a kernel with
  no IPv6 refuses it), then the table of IPv6 routes that Linux gives as a
  file, as the role reads it. It is `ok`, a fact; `????` when no relay host
  answered or its `/relays.json` cannot be read.
- **`--exit NAME`** (T-458) checks the exit NAME of the user's net in a
  section `exit`, among the roads that a run names (so with `--quick` too),
  as `podssh proxy --exit NAME` reaches it. `exit net`: what the net held
  says, that NAME is a member with the role `exit` and which rule of its
  policy lets this client (`--client-key FILE`, else `client.key` in the
  cache, as `proxy --exit` takes it) reach `exit:NAME`; `????` when this
  host holds no net, as the exit's own net decides. `exit pair`: the pair
  kept under NAME, its relay host and its expiry. `exit`: one session from
  the exit to `--exit-target HOST:PORT` (default `github.com:22`, identified
  by its published host key; another target by its first bytes, or none in
  5 s), over the pair's road, with the time to the node's verdict. A
  refusal says whose it is, by the words that each writes: the road (the
  relay, or the pair), the channel (the exit let this key not in), the net's
  policy, the exit's check of an address, or its dial. `--exit-target` and
  `--client-key` with no `--exit` are 64.
- **The line `cleartext`** (T-326, GitHub #56), in the section `relay`,
  after `ipv6`: what a request with no TLS meets on the way to the first
  relay host that answered, else to the first host, at its port and at port
  80 beside 443, as the cleartext road would meet it once the TLS road
  failed: the `CONNECT` that the proxy takes, then `GET /health` with no
  token and no target, and what came back, named (a reset or a close with
  no answer, as a hop that expects TLS cuts cleartext; a record of TLS; the
  edge's refusal, a `400` that says a request of plain HTTP went to its
  HTTPS port; a refusal by policy, `403`; a redirect; or an answer, the
  relay's own `/health` named), then whether the road reaches the relay.
  One probe after another, 10 s each. It is `ok`, a fact, as a reset is no
  fault where TLS answers; `????` when the proxy setting cannot be read.
  With `--forwarder`, the section of the forwarders has the same line for
  each one's host, at 443 and 80, and says whether a `ws://` form of it can
  pass.
- **The line `http2`** (T-321), in the section `relay`, after `cleartext`:
  what the same host offers the WebSocket over HTTP/2, with nothing sent but
  HTTP/2's preface, its SETTINGS and a PING: the protocol that its TLS chose
  when podssh offered `h2` then `http/1.1`, and on `h2` whether its SETTINGS
  offer extended CONNECT, with its streams at once; then whether the
  sessions of a run share one connection to it, by `PODSSH_H2`. `--h2-shape WORD`
  (`existing`, `browser` or `firefox`; default: `PODSSH_H2_SHAPE`, else
  `existing`) sets the shape that `podssh-ws`'s `h2_road` sends, on `ssh`,
  `proxy` and `doctor`, and a line `http2 shape` names its SETTINGS and window
  when it is set, and says `existing` when it is not (the road of each
  session sends `pod-ws`'s own SETTINGS); `PRIORITY` frames and padded `DATA` are recorded in the
  shape and are not sent through h2 0.4, which the line says. A word that is
  not one refuses the run (64). The default session road is the WebSocket
  upgrade of HTTP/1.1, which does not read it; the relay role's road is
  `pod-ws`'s at v0.79.0 and takes its own shape. The setting therefore
  changes no session that the CLI opens today: the `h2_road`'s session path
  is driven by `podssh-relay`'s `relay_serve_h2` and `h2_fallback` tests. It is `ok`,
  a fact; `????` when the host was not reached; `FAIL` for a word of
  `PODSSH_H2` that is not `auto`, `yes` or `no`. With `--forwarder`, the
  section of the forwarders has the line for each `wss://` one, whose road
  keeps the upgrade of HTTP/1.1. The line `forward` names the road that
  carried its session.
- **The line `ech`** (T-642), in the section `relay`, after `http2`: what
  Encrypted Client Hello did for the same host at the connection of its
  `/health`, read from what the run kept, with no connection of its own.
  It names the run's choice (`auto` by default, `yes`, `no` or `strict`)
  and whether the host publishes a list in its `HTTPS` record (T-1173);
  then the name went sealed, and whether with the server's retry configs;
  or why its hello named it (no list, a read that failed or that `auto` did
  not make, a refusal, or the 5 minutes after one). It is `ok`, a
  fact; `????` when no connection to the host was made; `FAIL` when
  `PODSSH_ECH=strict` sent no plain hello.
- **The section `burst`** (T-747, the block "satmux 7" of PodUtils/podnet#438),
  after the relay's checks in their part, in `--quick` too: 6 TLS handshakes
  with the first relay host at once, and 6 one after another 125 ms apart, in
  the order burst, control, control, burst, a pause of 125 ms before each so
  that what came before has closed, all within 10 s. Its line `concurrency`:
  `ok` "no concurrency limit seen up to 6"; `FAIL` "concurrency limit: k/6
  handshakes succeed together, 6/6 one at a time", with the failures by kind
  (`reset`, `timeout`, `refused`, `closed`, `refused by the proxy`, never by
  their words), the worse burst's count; `????` "not shown to be a
  concurrency limit" where the control failed too (GitHub #99's case). Through
  a proxy it says that it measures the proxy's limit. `--json` carries `k`,
  `burst_ok`, `control_ok` and each round's counts under `samples`.
- `--full` adds the check `login` (GitHub #13): a login to `github.com` as
  `git` through the relay, with an Ed25519 key made for the check, kept in
  memory and never written. GitHub refuses it, which is `ok`: the handshake,
  the host key (equal to the one that `forward` identified) and the
  authentication path work. Another host key, or a broken link, is `FAIL`.
  No pty request is tested (GitHub refuses the key before a channel), and
  the binary runs no OpenSSH: `scripts/sandbox-check.sh` keeps that step,
  and calls `doctor --full`.
- `--hop [USER@]HOST[:PORT]` (T-371) checks this host and a first hop of
  `-J` alone, as `--direct` reaches it: `hop`, the connection through
  `HTTPS_PROXY` (or straight out with none), sampled as the other probes,
  and the server's banner, as T-317 reads it; `hop key`, the host key that
  it presents; `hop login`, a login as USER (or `podssh-doctor`) with a key
  made for the check, whose refusal names the methods that the server
  offers. A proxy that takes the CONNECT and then waits for TLS carries no
  SSH: the line says so, and names the relay as the road for SSH over
  HTTPS. A password of a hop comes from `SSH_ASKPASS` or the terminal,
  never from the command line. A value that does not read is 64. With
  `--policy FILE` (T-838), `hop policy` judges the hop's algorithms; see
  "An algorithm policy".
- `UDP out` (T-359) says whether `podssh node --quick-tunnel` takes QUIC:
  with a proxy set, nothing is sent, as the node then takes HTTP/2; with
  none, `--full` sends the node's probe of UDP (T-400), then, answered,
  a QUIC handshake with the quick tunnel's edge (Cloudflare's), each region
  at once, closed with nothing registered. A run without `--full`, or with `--quick`
  (which wins over `--full`), reaches no server of Cloudflare's, and says so. In a build with the feature `iroh`,
  `iroh UDP out` gives the iroh road's own answer: whether a QUIC address
  discovery to its home relay came back.
- `edge road` (T-374) says, with `--full`, which road over TCP reaches the
  quick tunnel's edge, as `podssh node --quick-tunnel` tries them: TLS with
  the edge on port 7844 directly or through the proxy; else, in a build with
  the feature `warp` and with a device of WARP kept in the cache, inside
  WARP's tunnel (`warp://`, above); doctor registers no device. TLS closes
  at once, with nothing registered. A run without `--full` says so. `edge relay leg` (T-1158), in the section `relay` after `burst`, says with `--full` whether the relay opens the edge's port 7844 and the edge answers TLS inside it, and in what time, as the node's relay leg does; `--quick` leaves it out, and nothing is registered.
- **The line `nat`** (T-641, GitHub #139), in the section `egress`, after
  `edge road`: whether the NAT in front of this host keeps one mapping for a
  local port whatever the destination, which decides whether a peer can
  reach this host with no relay. One UDP socket of port 0 asks two STUN
  servers in turn for the address that each saw: a Binding Request of
  RFC 8489 (the codec is `podssh_ws::stun`, which the TURN road of T-621
  builds on), 3 tries of 1 s with the same transaction id, an answer taken
  only from the address asked and with that id, `XOR-MAPPED-ADDRESS` read
  with each length checked (`MAPPED-ADDRESS` of an older server where it is
  alone). The socket is not connected while it asks, so that one local port
  asks both; at the end it is connected to the first server that answered,
  which sends nothing and names this host's own address on that route. By
  default, and unasked (the operator's call to confirm, Q86):
  `stun.cloudflare.com:3478`, which Cloudflare's Realtime TURN
  documentation names, then `stun.l.google.com:19302`, which WebRTC's
  samples name. Both saw this host's own address: `no NAT`; both saw one:
  `one mapping for all destinations` (hole punching can work); two: `a
  mapping for each destination` (it will not; the relays carry each
  session). Each is `ok`, a fact. Fewer than two mapped addresses, each
  server named with what it did (silent, an error, no address), or no UDP
  socket that binds: `????`, never `FAIL`. UDP goes straight out, as no
  proxy carries it, whether a proxy is set or not, as the iroh road's probe
  sends it. `PODSSH_STUN=HOST[:PORT],HOST[:PORT]` (2 to 4, asked in turn
  until two answered) names other servers, `no` turns the line off (`????`,
  nothing sent), and another value is 78 before any probe; offline it is
  `????` and nothing is sent; `--quick` leaves it out.
- `tor` (T-353), in a build with the feature `tor`, says with `--full`
  whether Arti bootstraps here as a `tor://` destination makes it: through
  the proxy, its first hops on the ports of `PODSSH_TOR_PORTS`, or the
  bridges of `PODSSH_TOR_BRIDGES` and their transports (T-385), in the
  network of `PODSSH_TOR_NETWORK` when one is named; and in how long. It
  opens no stream. A first bootstrap fetches Tor's directory, a few MiB, so
  a run without `--full` tries none, and says so.
- The section `derp` (T-379) asks `/derp/probe` of each DERP server of the
  list (`PODSSH_DERP_SERVER`, else Tailscale's tailcat fleet), in order,
  through the proxy, 5 s at most each, as `node --derp` finds its home: a
  line for each server; then of Tailscale's main fleet, unless
  `PODSSH_DERP_MAIN=no` (T-534), in order until one answers, in one line
  that names it and the misses before it; `FAIL` for one that does not answer, as it is a
  fallback that does not work here, and `DERP home server`, the first that
  answered.
- `--json` writes the same report as one JSON object, when every check has
  run (GitHub #9): `schema` (1), `podssh`, `os`, `arch`, `checks` (each
  with `section`, `check`, `status` and `detail`; `status` is `ok`, `FAIL`
  or `unknown`), `counts`, and `diagnosis` (each case after the counts, with
  `kind`, `detail` and `evidence`; empty when none, T-487). `diagnosis` holds
  those cases of the handshakes alone: a check that failed is in `checks`, with
  the `status` `FAIL`, and `diagnosis` can be empty beside it (T-1033). The exit code does not change. `--json` is
  for a report that ends; `--jsonl` stays for the events of a long run.
- Each probe that connects (each `CONNECT`, and `direct TCP`) is tried nine
  times, 125 ms apart (GitHub #54, T-324): one time cannot tell a path that
  refuses from one that was slow, nor a steady path from a lossy one. The
  line gives the best time (the floor), the median, the 95th percentile, the
  jitter (the median change from one try to the next) and the loss, the
  timeouts and the other breaks counted apart; a refusal is an answer, not a
  loss. `--json` gives the same as `samples`. A first try that timed out is
  not repeated, a later try waits four times the first try's time (3 s to
  8 s), and none starts that could end more than 10 s after the first: a path
  that does not answer never holds `doctor` for minutes. Only the probes of
  TCP are sampled: the relay's `/health`, its upgrade and the SSH handshake
  stay one each, as each is a request to the relay's Worker and a session
  to GitHub.
- A forward session whose upgrade fails names one of three failures, each
  with its own way out: an answer other than `101` (its status and its text:
  the relay or a hop refused), a `101` whose `Sec-WebSocket-Accept` is not
  the one of the request's key (something between answered in the relay's
  place), and a valid `101` after which the connection ends with no Close
  (something between drops the stream after the upgrade). A Close from the
  relay is the relay's own end, with its code and its reason.
- **What the path does to a stream** (T-325, GitHub #54). `--stream URL`
  checks this host, then the section `stream` alone, one connection at a
  time, as `--hop` checks a hop alone: URL is `https://HOST[:PORT][/PATH]`
  (TLS checked with doctor's trust) or `http://...`, through `HTTPS_PROXY`
  as each road dials, its probes under PATH, `/v1/probe` by default, where
  `podssh relay serve` and the quick tunnel of `podssh node --relay` serve
  them; go-httpbin serves the same paths with `-prefix /v1/probe`. A URL
  with a user, a password or a query is 64. The lines: `stream server`, the
  server's own limits from `limits.probe` of its `/relays.json` (the role's,
  or, behind a quick tunnel's node, the node's, which takes a body whole,
  32 KiB at most, and ends an answer quiet for 60 s), so that what is met
  below them is the path's, and a server that names none is said so;
  `response`, 5 bytes over 2 s, which come as they are sent, at once after
  the last (held until its end) or in parts; `request body`, 4 pieces of 1
  KiB half a second apart, which the server says came over 1.5 s or at once;
  `body cap`, bodies from 64 KiB, twice as big each time, to 8 MiB or the
  server's own cap, until one does not pass, with the sizes between which
  the cap lies and the status that refused it; `quiet stream`, a response
  whose second byte comes `--stream-idle SECONDS` after its first (1 to
  600, 130 by default, past Cloudflare's 125 s), and when and how it ended.
  A size or a time that is a product's documented default gets "looks like"
  and the product (the table of `crates/podssh-cli/src/doctor/stream/prints.rs`),
  never a claim that it is. A path that holds a stream is `ok`, as podssh
  works with it; a server that cannot be reached is `FAIL`; a probe that the
  server does not serve, `????`. With `--full` (not `--quick`), the section
  runs last among the others: the four probes at the relay that the user
  named, and at the default relay, which serves none, a socket of its
  reverse road alone, for a pair made for the check and stopped after it,
  held quiet after the relay's hello; an end before the hold is the path's,
  or the relay's own drop of a node's socket, and the line says both; a run
  of `--full` so lasts its hold at least, and its other sections' lines come
  first. With `--json`, each probe's line gives its numbers in `samples`,
  which the HTTP road of T-319 is to read.
- **A resolver and the user's zone** (T-875, the owner's ruling Q107).
  `--dns-zone ZONE` asks whether a resolver passes a TXT query for a zone of
  the user's own, as the DNS road of `--carrier dns:FILE` needs. The resolver
  is `--dns-server ADDR` (`IP`, `IP:PORT` or `[IPv6]:PORT`), else the first
  nameserver of `/etc/resolv.conf`; a name is refused, as it would need the
  resolver that it names. The line `dns resolver` opens a UDP socket toward
  it, which sends nothing: a host that refuses UDP gets `FAIL` and nothing is
  sent. Then `dns edns0` and `dns no edns0`, one query each for a random name
  under ZONE (so no cache answers), with an OPT record of 1232 bytes and with
  none, 3 s each: the RCODE, the time, the size, TC, what became of the OPT
  record, and each record of another type in the answer by its type (`A`,
  `AAAA`, `CNAME`, else the number), with `no TXT record, and instead` where
  no TXT came. NOERROR and NXDOMAIN are `ok`; SERVFAIL, REFUSED, silence and an
  address (a portal that answers each name itself, or a resolver that rewrites
  the answer) are `FAIL`. A datagram that answers another query is not
  taken, and is counted. `--dns-server` with no `--dns-zone`, a zone that
  leaves no room for the probe's label, and a resolver that is not an
  address are 64. Nothing is sent without `--dns-zone`, and offline nothing.

## `podssh status`

`podssh status [--relay-host HOSTS] [--relay-addr HOST=IP] [--net] [--keys] [[user@]host]`
writes one line of JSON and exits 0 (GitHub #11). It is the cheap call
before anything else; `podssh doctor` is the report that measures.

- The line: `schema`, `podssh`, `relays` and `relays_from`, `deployments`
  (each deployment of the list, with its hosts and its signed list, or
  `false` for the default's pool and null for a list that you named, and
  each list kept that does not hold, with why; T-346), `settings`
  (the path of podssh's settings file, or null), `pool`,
  `token` (its source: `lease`, `PODSSH_RELAY_TOKEN`, `cache` or `none`, the relay that it is for, its expiry, whether it can
  be used), `proxy` (the variable, `HOST:PORT` and the kind, `http` or
  `socks5`), `offline`, `attachment`, `stdin_tty`, `stdout_tty`,
  and `host` for a destination (its name in `known_hosts`, whether a key is
  recorded, the key types), read as `podssh ssh` reads it, its ssh_config
  blocks included: `HostName`, `Port` and `HostKeyAlias` give the name, and
  `UserKnownHostsFile` and `GlobalKnownHostsFile` the files (T-1132); `exits`, each exit node of this host by its `label`, as it last wrote its file, with `at_ms` and its `callers`: each one's `key` (a fingerprint), `connects`, `refusals`, `bytes_up`, `bytes_down` and `last_ms`, an empty list with none (T-721); `session_log` (T-056) and `relay_failures`, the
  relay hosts that each run tries last now, with `ago_s`, the `reason` and the `road` (T-059), and
  `relay_opened`, those that opened lately, with `ago_s` and `opens` (T-563); `relay_rank`, the rank kept of `github.com:22`, else the newest, with `age_s`, `this_egress`, `holds`, `named`, `target`, `source` (`relay rank`, or `background` for a session's, T-608), `partial`, `first`, `hosts` and `targets` (how many targets have a rank), null with none (T-606); `relay_rank_auto`, whether a setting asks for a rank in a session's background and which (`asked`, `by`), and when the last was made (`last_ms`, `last_age_s`) and whether it is `partial` (T-608); `open_files`, the limit of open files: podssh raises its soft limit at start to the hard one, at most 65,536 (on macOS within `kern.maxfilesperproc`, then `OPEN_MAX` if the host refuses more), and gives the `soft` limit, the `hard` one (null for none), the soft one `at_start`, whether it was `raised` and the host's `refused` answer, a line at `-v` ("open file limit: 256 -> 10240") and the limit after an error of too many open files; null on Windows (T-564); `pairs`, each stored pair's `label`, `expires_ms`, whether it
  `expired`, and `next_now`, whether `relay pair LABEL` makes its next pair
  now, in its last 24 hours (T-395); and `renews`, whether its relay renews it, as its node last learned (`true` after a renewal that took, `false` after a relay that renews none or refused the stop token, null when no node learned it of the pair stored now; T-710).
- It never holds a token: it reads the cache entry without its token field
  (`cache::peek`). It shows no proxy credentials, opens no connection, asks
  no DNS and writes nothing; it reads the signed lists kept, and checks each
  again.
- A bad flag or destination is 64, a bad variable or a line of ssh_config that cannot be used 78, as for `doctor` and `podssh ssh`. `--keys` (T-716, `crates/podssh-cli/src/status/keys.rs`) adds `keys`, one row for each key that podssh keeps here: `role` (`client`, `node` with its `label`, `acme` with the CA's directory as `label`, `warp`, and `net_owner` when a net is held), `path`, `type`, `public`, `fingerprint`, `iroh` (an Ed25519 key in iroh's hex) and `state` (`present`, `absent`, or `unreadable` with `error`). It reads each key with `existing`, never `load`, so it makes none; a key file is read only to derive its public half. With a destination it is refused (64); without it, `keys` is null.

## `podssh ping`

`podssh ping [OPTIONS] [[user@]host]` is a short check of the path (T-053,
GitHub #23): the time of each step, the round trip, and the throughput.

- With no destination, the relay leg of each relay host: the token (from
  `PODSSH_RELAY_TOKEN`, the cache, or minted), DNS and TCP or CONNECT
  through the proxy, TLS, and the WebSocket upgrade, which the relay
  answers once it reached the target, each with its time; then `--count`
  WebSocket pings (10 by default, at most 100), each with its sequence and
  its send time in its payload and matched to its pong, as the minimum,
  p50, p95 and maximum. A ping with no pong in 5 s is lost; a leg with no
  pong at all fails.
- The leg's target is `--target HOST:PORT`, else `github.com:22`, the
  reference that `podssh doctor` reaches too. It is never the destination:
  its server would see a connection that sends no SSH bytes, and OpenSSH's
  `PerSourcePenalties` (9.8 and later) count those against the relay's
  address, which other users share.
- With a destination, the run is resolved as `podssh ssh` resolves it
  (`ssh_config`, `-J`, `-i`, `-o`, `--direct`). Through the relay, the legs
  come first; then the time to log in (through the pool and the failover of
  `ssh`, with the relay's steps to the destination), the echo of one byte
  at a time through `cat`, `--count` times after one that is not counted
  (the first can wait for the shell to start `cat`), and the throughput
  down with `head -c SIZE /dev/zero` and up with `cat > /dev/null`, each
  line naming its command. These programs are an assumption about the host, so they
  run only for a destination.
- `--size` is 8 MiB each way by default, and at most 30 MiB, so that both
  ways stay under the relay's 64 MiB for one session (`docs/relay.md`).
- What a user feels (T-660), with a destination: `--under-load` types 40
  keys 150 ms apart through `cat`, idle, then from 3 s into a download of
  60 MiB (`head -c`) on a second channel of the same connection, and gives
  the echo's p50 and p95 of each; it takes the place of the plain echo and
  rates, and refuses `--count` and `--size` (64). `--connect-runs N` (1 to
  20) times N cold connects, each to the exit status of `true`. A node is
  measured as a host with either flag. `--json` carries each raw sample. `--load-apart` (T-666) puts the download on a second SSH connection: to `node://NAME` over the iroh road, a second QUIC stream of the same iroh connection, below the keys' stream (`apart` in the JSON says which); `--iroh-ticket` gives the node its iroh road.
  `scripts/feel-matrix.py` runs each road through the four links of
  `scripts/fake_shape.py` (`profile:far`, `cellular`, `wifi` and `slow`).
- Each step has a limit: 20 s for a step to the relay, 60 s for a wait of a
  measure, and 600 s for the whole run. A program that the host lacks ends
  the run with its status (127), never with a hang, also when the status
  comes before the server's reply to the command.
- `--json` writes one JSON object when the run ends, in the shape of
  `doctor --json`: `schema` (1), `podssh`, `count`, `size`, `relays` (each
  with its steps in milliseconds, `pings` with `min_ms`, `p50_ms`, `p95_ms`
  and `max_ms`, `pings_lost` and `error`), `destination` and `exit`.
- 0 when the path works: a relay host gave its measures, or each measure
  through the destination has its number. 64 for a bad flag, before
  anything connects, and for `--direct` with no destination (T-865: it
  has no relay leg to measure), as for `--iroh-ticket`, `-p`, `-l`, `-i`
  and `-J` with none (T-1124: each would be dropped in silence); 70 for
  an `iroh:TICKET` destination or `--iroh-ticket` in a build with no iroh
  road, before anything else, as `podssh ssh` gives it; 69 when no relay
  host answered, or with `PODSSH_OFFLINE`. With a destination: 255 as `podssh ssh` gives it when
  it cannot be reached or logged in to (64 for a target that the relay
  cannot carry), with one line of the cause on stdout, or of where it is
  said (`not reached; each try is said on stderr`, for a road that logged
  each try); the status of a remote program that failed, and 255 for a
  measure that broke.
- A list of nodes (T-717): `--nodes NAME,NAME,...` (or `node://NAME`),
  or `--net`, each member of the net held with the role `node`, in place
  of a destination. Each node is measured as `ping node://NAME` measures
  one, at most `--parallel` (8, at most 64) at once, each within
  `--timeout` (else `PODSSH_TIMEOUT`, else 60 s, at most 600 s), the run
  within its 600 s. A node that does not answer delays no other past its
  bound. `--json` gives `schema`, `podssh`, `nodes` and `exit`; each node
  has the fields of `node` of one node (`name`, `roads`, `won`, `won_ms`),
  then `code` (0, 69 when no road answered, 75 past its bound, or its
  refusal's code) and `error`. The exit is 0 when each node answered, 1
  when some did not, 69 when none did. A destination, `--size`,
  `--count`, `--target`, `--under-load`, `--connect-runs`, `--load-apart` and `--iroh-ticket` are refused
  with a list (64), as are `--parallel` and `--timeout` without one, and a
  name of `--nodes` that no node can have (`Lab`, `lab:22`), in the words
  of `node://NAME`, before any node is measured (T-1124); `--net`
  with no net held, or no member with the role `node`, is 78
  (`crates/podssh-cli/src/ping/nodes.rs`).

## `podssh health`

`podssh health [OPTIONS] [user@]host` gives the facts of the far host
(T-189): its load and CPUs, the busy share of the CPUs, its memory and
swap, its uptime, the bytes of each network interface, the use of its
disks, and its processes; in a container, the CPUs and the memory that its
cgroup leaves it (T-480). It only reads: it never stops or changes a
process.

- The host is resolved, reached and logged in to as `podssh ssh` does it
  (`ssh_config`, `-J`, `-i`, `-o`, the relay or `--direct`). Then one exec
  runs a fixed script, as `sh -c 'SCRIPT' sh`, so that a login shell of
  fish or csh only starts `sh`. No text of the user goes into the script.
- The script reads `loadavg`, `uptime`, `meminfo`, `stat` and `net/dev` of
  `/proc` with the shell's `read`, and counts the processes with a glob of
  the shell. It runs `sleep 1` and a second read of `stat`, `uptime` and
  `net/dev` only where `command -v` finds `sleep`, and `df -P -k` of the
  root and the home only where it finds `df`: a host with neither gives no
  rate, no busy share and no disk, and the other facts.
- The available memory is the kernel's `MemAvailable`. A kernel before
  3.14 has none: then the free memory, the buffers and the cache stand for
  it, and the line and the JSON say that it is an estimate. The rates are
  the difference of two samples over the seconds between them, by the
  host's own `/proc/uptime`. A name that the host gives (an interface, a
  mount, a file system) has the controls of a terminal taken out.
- A host with no `/proc` gives the name that `uname -s` prints (when it has
  `uname`) and "no facts for this system", with exit 0.
- The kernel gives `/proc/stat`, `/proc/meminfo` and `/proc/loadavg` for
  the whole host, also inside a container (proc(5)), so a container of 4
  CPUs and 4 GiB on a host of 48 CPUs read 48 there (GitHub #88). The
  script also reads the cgroup of its own shell: `/proc/self/cgroup`, then
  that cgroup's files under `/sys/fs/cgroup`, at the mount's root where a
  cgroup namespace shows the container's own cgroup as `/`, and each
  parent's limits up to that root. Of cgroup v2: `memory.max`,
  `memory.current`, `memory.swap.max`, the `inactive_file` of
  `memory.stat`, `cpu.max`, `cpuset.cpus.effective`, `cpu.stat` before and
  after the second, `io.max`, `pids.max`, `pids.current`, `cpu.pressure`
  and `memory.pressure`; of v1: `memory.limit_in_bytes`,
  `memory.usage_in_bytes`, `total_inactive_file` and
  `hierarchical_memory_limit` of `memory.stat`, `cpu.cfs_quota_us` and
  `cpu.cfs_period_us`, `cpuset.effective_cpus`, `pids.max` and
  `cpuacct.usage` before and after (the kernel's `cgroup-v2.rst`,
  `cgroup-v1/memory.rst`, `cgroup-v1/cpusets.rst`, `sched-bwc.rst` and
  `psi.rst`).
- The effective facts: the CPUs are the least of the quota over its period
  (`max` and -1 are none), the CPUs of the effective cpuset, and the
  host's; the memory is the least limit below the host's memory, and the
  available memory the limit less the working set (the use less the
  inactive file cache, which the kernel takes back before its killer runs,
  as `docker stats` counts it), at each level that limits, never more
  than the host's `MemAvailable`. A limit at or above the host's memory
  limits nothing: cgroup v1 writes its "none" as a huge number, and LXCFS
  gives a container its own `/proc/meminfo`, so nothing is counted twice.
  A host that hides `/sys/fs/cgroup` gives the host's facts, with the
  source `host`: a fact that the answer lacks is absent, never a guess.
- Where a cgroup limits the CPUs or the memory, the lines say so beside the
  host's: `cpus 4 (cgroup v2 cpu.max), 48 on the host`; `memory 3.1 GiB
  available of 4.0 GiB (78 %, cgroup v2 memory.max); the host: ...`; the
  load line ends with "the whole host's"; the line of the CPUs adds the
  cgroup's share of its CPUs over the second and the periods in which it
  was throttled; the cgroup's pressure (PSI, the share of the last 10 s
  that its tasks waited) is a line of its own, and so is each line of
  `io.max` and a `pids.max` that is not `max`. With no limit the lines are
  those of before.
- One line for each fact on stdout; with `--json`, one JSON object, also
  after a failure, in the shape of `doctor --json`: `schema` (1),
  `podssh`, `destination`, `system`, `load`, `cpus`, `cpu_busy_percent`,
  `interval_s`, `memory` (in KiB, with `available_estimated`), `uptime_s`,
  `network` (each `interface` with `rx_bytes`, `tx_bytes`, `rx_per_s` and
  `tx_per_s`), `disks`, `processes`, `error` and `exit`. Each of these
  keeps its meaning, the host's. `effective` holds the facts to plan from
  on any host: `cpus` (4.0 or 1.5), `cpus_from` (`cgroup v2 cpu.max`,
  `cgroup v2 cpu.max of a parent`, `cgroup v2 cpuset`, `cgroup v1
  cfs_quota_us`, `cgroup v1 cpuset` or `host`), `memory_total_kib`,
  `memory_available_kib`, `memory_from`, and the cgroup's `cpu_used`,
  `cpu_busy_percent`, `throttled_periods` and `periods`. `cgroup`, where
  one was read, holds its `version`, its `path`, each value as read in
  `values`, and `cpu_usage_usec`, `pids_current`, `pids_max`, `io_max` and
  the pressure's `avg10`s.
- The exit codes of `podssh ssh`: 0 with the facts; 255 when the host
  cannot be reached or logged in to, has no `sh`, or gave none of the
  script's lines; 64 and 78 before anything connects. The script has 30 s,
  and the whole run 120 s.

### `health --preflight`

`--preflight` (T-482, GitHub #92) asks, after the facts and on the same
login, what the far server allows of what a long command needs later.
Each of a server's answers showed before only when the command that needed
it failed, often late and in the words of a dead link: the server of #92
ended each idle session at a keepalive's reply (#83), refused
`tcpip-forward` (#85), opened no `direct-tcpip` (#86) and named no
`copy-data` (#87). `doctor` checks this host and the road, and its `--hop`
reaches a hop as `--direct` does; neither reports the far server, and
`doctor` takes no option of `ssh`, where `health` logs in with each of them.

- A section `preflight` follows the facts, in `doctor`'s lines: `ok`,
  `FAIL` or `????`, the check's name, and what was found; then the counts.
  Each probe asks once, within 10 s of its own, so that a server that never
  answers fails that probe alone; the run has 70 s more.
- `login`: the user, the hops of `-J`, the method that let the user in, and
  the server's version line. `road`: the relay host and its limits on a
  session, 64 MiB both ways, 180 s with no payload and 12 h, from its
  `/relays.json` where one was read (T-342), else podssh's own; or the road
  that is not the relay, which has none of them.
- `sftp`: the subsystem, its sizes of a read and of a write, its
  extensions, and what `cp` does without `copy-data`,
  `posix-rename@openssh.com`, `hardlink@openssh.com` and
  `limits@openssh.com`. No subsystem is `ok`: `cp` then copies by exec. A
  subsystem that does not answer, or breaks SFTP, is `FAIL`, as `cp` fails
  there too.
- `remote forward`: `tcpip-forward` for the server's `127.0.0.1`, port 0,
  so that the server chooses a port, then `cancel-tcpip-forward` at once. A
  refusal, or no answer, is `FAIL`: `-R` cannot work there (OpenSSH with
  `AllowTcpForwarding no`, Dropbear with `-k`). This host binds nothing:
  the far server listens for a moment on its own loopback, which the user
  asks for with `--preflight` (the operator, Q83); `health` alone only
  reads.
- `jump`: a `direct-tcpip` channel to the server's own `127.0.0.1`, port
  22, as no port of the far side is known, closed at once. RFC 4254
  (section 5.1) tells `connect failed` from `administratively prohibited`:
  a channel that opened, or one refused as `connect failed`, is `ok`, as
  the server opens such channels and the target was a guess;
  `administratively prohibited`, an unknown channel type, or no answer is
  `FAIL`: `-J`, `-L`, `-D` and `-W` through this host cannot work (OpenSSH
  with `AllowTcpForwarding no`, Dropbear with `-j`). A resource shortage is
  `????`.
- `exec tools`: one exec of `sh -c 'SCRIPT' sh tmux`, one line with no
  single quote and no backslash, as each far script of podssh, names each
  tool on `PATH` of the copy by exec, of `job`, of `cp --delta` (`dd`) and
  of `ping` through the host (`head`). A host whose login runs no `sh`, or
  one that lacks `cat`, `mv`, `rm`, `mkdir`, `sleep` or `wc`, is `FAIL`;
  each other tool that is missing is named with what it stops, and no
  `sha256sum`, `shasum` or `openssl` means a check by a second read.
- `tmux`, from the same exec: missing, it is `FAIL`, as `ssh --persist`
  cannot work and `job` needs `--no-tmux`; the line names what could
  install it, from T-481's probe, which the same `sh` runs at the end.
- `cgroup`: the CPUs and the memory to plan from (T-480), from the facts.
- `keepalive`, last: one `keepalive@openssh.com` with a reply wanted. A
  reply, a success or a failure, is `ok` (OpenSSH's sshd answers with a
  failure); no reply, or a connection that ends at it, is `FAIL`, with `-o
  ServerAliveInterval=0` as the way round. It goes last, as a reply that
  cannot be read ends the connection, once each other probe has run. A
  probe after the connection ended is `????`, and asks nothing.
- The exit, once the login is done, is `doctor`'s: 1 when a check failed
  or the facts did not come, else 0. A login that fails is 255, as without
  `--preflight`, and the section holds its one line, `FAIL`. With `--json`,
  `preflight` holds `checks` (each with `section`, `check`, `status` and
  `detail`, as `doctor --json` gives them) and `counts` (`ok`, `fail`,
  `unknown`); without `--preflight` it is `null`.
- A flag of `health`, not of `doctor`: the far host's answer needs the
  login of `ssh`, with each of its options. `doctor --via HOST`, as the
  issue wrote it, names T-439's second proxy.

### An algorithm policy: `--policy FILE` (T-838)

`podssh ssh --policy FILE`, `podssh health --policy FILE` and
`podssh doctor --hop HOST --policy FILE` judge what the server offered in its KEXINIT against a named policy file. `Ciphers`,
`KexAlgorithms` and the like restrict what podssh offers (T-505); a policy
judges what the peer offers.

- **The file** is ssh-audit's grammar, read so that its files load
  unchanged: `KEY = VALUE` lines, `#` comments; `name` and `version` are
  required; `banner`, `header`, `compressions`, `host keys`, `optional
  host keys`, `key exchanges`, `ciphers`, `macs`; `host_key_sizes` and
  `dh_modulus_sizes` as JSON, and the older `hostkey_size_ALG`,
  `cakey_size_ALG` and `dh_modulus_size_KEX` lines; `client policy`,
  `allow_algorithm_subset_and_reordering`, `allow_larger_keys` and
  `allow_hostkey_subset_and_reordering` as `true` or `false`. A field that
  podssh does not know, a field given twice, or a value that does not read
  is refused with its line before anything connects (78), never ignored.
  ssh-audit's built-in database of policies is not shipped: a user brings
  a file.
- **The verdict** is a total, I/O-free function (`podssh_ssh::policy::evaluate`)
  of the policy and an observation: the server's version line, the first
  line before it, its four name-lists and its compressions in the
  direction it sends, and the host key that came. Lists are compared in
  order and whole, or as a subset in any order where the policy allows it.
  A host key's size is read on the type of the key that actually came; a
  key of another type than the one the exchange agreed is a mismatch, and
  its size counts for nothing (ssh-audit credits it). A size must be
  equal, or at least as large with `allow_larger_keys`, as in ssh-audit. A
  size of a type that the exchange did not agree, and a group-exchange
  modulus, cannot be measured by one exchange: they are listed as
  `unmeasured`, never passed. `ext-info-s` and `kex-strict-s-v00@openssh.com`
  are judged only by a policy that names one of them, as ssh-audit's own do.
- **The JSON** on stdout: `schema` (1), `policy`, `version`, `verdict`
  (`pass`, `mismatch`, `unmeasured` or `no reading`), `exit`, `mismatches`
  (each with ssh-audit's four fields: `field`, `expected`, `optional`,
  `actual`), `unmeasured`, and `why` with no reading.
- **`podssh ssh --policy FILE`** judges the destination at its host key,
  before `known_hosts` is read and before any login. A mismatch, or a
  KEXINIT that does not read, ends the run: the verdict goes to stdout, the
  line to stderr, and the exit is 78 or 69 (`--result-file`'s `failure` is
  `policy`). A pass goes on, and `-v` says the verdict; stdout stays the
  session's. A `-J` hop is not judged. `--policy` refuses `--persist`,
  `--upgrade`, `-M`, `-S` and `-O` (64), whose connections are not this
  run's one handshake; `ControlPath` of a file has no effect with it.
- **`podssh health --policy FILE`** is a probe: no facts and no login. The
  handshake runs to the server's host key, the policy judges it, and the
  connection ends; no credential is needed for the destination, and
  `known_hosts` is not read. The verdict is on stdout with or without
  `--json`. Exit 0 pass, 78 a mismatch, 69 no reading (no connection, a
  KEXINIT that does not read, or a check that one exchange cannot make).
  It refuses `--preflight` (64).
- **`podssh serve --policy FILE`** judges each client's first KEXINIT
  before authentication (`crates/podssh-ssh/src/server/policy_gate.rs`).
  The file must say `client policy = true`; a policy of a server would
  find a mismatch on each client, so it is refused at the start (78). The
  client's bytes pass through the same reader of a handshake as the
  client side's record (`handshake_side.rs`, 64 KiB at most), and the
  verdict falls in the read that brings the KEXINIT's last byte, before
  russh reads a message after it. A mismatch, or a KEXINIT that does not
  read (or none before NEWKEYS), ends the connection as a reload's revoke
  does (T-842): a disconnect with the reason `podssh serve: this client's
  algorithms do not meet the policy "NAME"`, and no key logs in on it
  (`handler.rs`). One line on stderr names the client's address (`with no
  address (a pipe)` for `serve NAME` and a ProxyCommand) and each
  mismatch: `podssh serve: client ADDR: refused before authentication:
  the policy "NAME" found N mismatch(es): FIELD: expected A,B, got C; ...`,
  each mismatch in doctor's words, its field once (T-869).
  A client offers no host key, so a size rule is unmeasured there and
  never refuses. `ext-info-c` and `kex-strict-c-v00@openssh.com` are
  markers, judged only by a policy that names one, as on a server.
  Tested against OpenSSH's client (`tests/serve_policy_openssh.rs`).
- **`podssh doctor --hop HOST --policy FILE`** gives one line of doctor's
  report, `hop policy`, after `hop key`: one more connection runs the
  handshake to the hop's host key, the policy judges it, and the connection
  ends (`podssh_ssh::probe::algorithm_policy`, the same judge as `ssh` and
  `health`). The line is `ok` with the policy's name on a pass; `FAIL` on a
  mismatch, naming each as `FIELD: expected A,B, got C`; `????` with no
  reading, or with a size that one exchange cannot measure. Doctor's own
  exit rule holds: a `FAIL` makes the exit 1, a `????` never fails the run;
  the JSON verdict and the exits 78 and 69 are `health --policy`'s. When a
  probe before it ended the hop's section (no banner, no host key), the
  line is `????` and says so. `--policy` without `--hop` is 64; a file that
  cannot be used is 78, before any probe.

## `podssh verify-access`

`podssh verify-access [OPTIONS] TARGET` checks each road of TARGET from end
to end (T-1077, GitHub #371), one road after the other, as `podssh ssh`
would take that road alone: the road, the end-to-end channel where the road
runs it, the SSH login, and `true` run there, whose exit status must be 0.
It answers, from one command, whether a node is reachable and lets its
operator in on each of its roads.

- TARGET is resolved as `podssh ssh` resolves it (`ssh_config`, `-J`, `-i`,
  `-o`). The roads of a node (`node://NAME`, or the name alone of a member
  of the net) are those of the race of `podssh ssh`, in its order, read as
  `podssh ping node://NAME` reads them, so each road that starts opens its
  one connection once more before its check. The word of a node's road is
  the word of `--road`: `pair`, `iroh`, `derp`, `opentunnel`, `transit`,
  `piping`, `member`, `frp`, `record-iroh`, and the others of the race. A
  host has the road `relay`, and `direct` after it where no relay was named
  (the fallback of `podssh ssh`), or `direct` alone with `--direct`; a
  road of a server of the user's (`--via`, `--vless`, ...), a ticket and a
  node over a carrier have one road each.
- Each road is checked with the code that the copies and `ping` connect
  with: the road reached alone, the layer above it where it runs one, the
  channel's check of the node's key (against `--node-key`, its ticket, the
  net or the pins, as `podssh ssh` checks it), the login, and `true` on a
  channel of its own, as `ping --connect-runs` runs it. A node's race keeps
  the chosen road alone (`crates/podssh-cli/src/ssh/road_only.rs`); the
  relay road of a host goes without its direct fallback, and the direct road
  without the relay.
- A road that starts with the race is required. A fallback, which starts
  only when each road before it failed (a DERP ticket kept, the transit
  relay, the Piping Server road that nobody asked for, the direct road after
  the relay), is listed and not checked, so that a check costs its third
  party nothing (Q50, Q65, Q76). `--road ROAD` (repeatable, or
  `ROAD,ROAD`) checks the roads that it names, and each is required. A word
  that names no road is refused before anything connects (64); a road that
  the target does not have, once its roads are read (64).
- Each road has the bound of `--timeout`, else `PODSSH_TIMEOUT`, else 60 s,
  10 minutes at most; past it, its row names the step that waited (75).
- The lines on stdout: one for each road (its word, its words in the race,
  each step with its time from the road's start, the node's key), then
  whether each required road passed. `--json` gives one object, also after
  a failure: `schema` (1), `podssh`, `target`, `roads`, `error` (when no
  road could be listed) and `exit`. Each road has `road`, `name`,
  `required`, `checked`, `ok`, `step` (`reach`, `channel`, `login` or
  `exec`; null when not checked), `ms` (`reach`, `channel`, `login` and
  `exec`, each null when not reached), `peer` (the node's key, as
  `SHA256:...`, or null), `method` (the way that SSH let the user in),
  `error` and `code`.
- The exit is 0 when each required road passed; else the code of the first
  required road that failed, in sysexits: 69 a road not reached, `true`
  refused or not 0, or `PODSSH_OFFLINE`; 70 an end-to-end channel that
  failed; 75 the bound of a road; 77 the node's key refused, the node
  refused this client's key, or the server refused the host key or the
  login; 78 a setting or a pair that cannot be used, as for `podssh ssh`
  (`crates/podssh-cli/src/verify_access/`).

## `podssh keygen`

`podssh man keygen` gives the flags. The rules behind them:

- The `ssh-keygen` of OpenSSH does not run without a user database entry,
  so podssh makes keys itself, in the formats of OpenSSH.
- A new key is never written over an existing file: `FILE` and `FILE.pub`
  (a link too) each refuse a new key, before any question (T-970). An
  empty `-f` is a usage error (64) before any line.
- A key, a certificate and a signature file are read within 1 MiB
  (`podssh_ssh::key_text`, T-966): `-l -f /dev/zero` is refused at once,
  where it once read until the memory ran out. A file that is not text, or
  that a library cannot read, is said in podssh's words ("its base64 text
  is cut or damaged"), not the library's (T-974).
- `-q` prints nothing but a failure, for `-R` and `-H` too; `-H` still
  warns of the names that `FILE.old` holds (T-971). `-U` with no agent says
  that no agent runs, as `-s -U` does, not that the agent lacks the key.
- Only its owner may open the private key: mode 0600, and on Windows an
  access list of its own for the user, SYSTEM and the Administrators, with
  nothing from the directory above, as OpenSSH's `ssh-keygen` makes it;
  OpenSSH for Windows refuses a key that others may open. Each may read
  `FILE.pub`, and only its owner may change it (mode 0644 under any umask,
  set again once the file is open, T-970; on Windows, Everyone reads it).
  The missing `~/.ssh` of the default file is made private (T-288); a
  missing directory of `-f` is refused (73, `no such directory: DIR`)
  before any line, as `ssh-keygen` refuses it, and nothing is made
  (T-1040).
- `-p` changes the passphrase of the key in `-f FILE`, and `-c` its comment,
  in the key and in `FILE.pub` (T-018). The file is replaced only with the
  same key: the new text goes to a new private file beside it, which is
  read back, opened with the new passphrase and compared by its public
  key, and only then renamed over the file. No copy of the old file is
  kept: it holds the key under the passphrase that the user wants gone.
- `-p` and `-c` read each format that `podssh ssh -i` reads, and write the
  format of OpenSSH, as `ssh-keygen -p` does. Measured with keys that
  OpenSSH's `ssh-keygen -m` made: PEM (RSA, also encrypted, and ECDSA) and
  PKCS#8 became keys of OpenSSH with the same public key, and so did the
  keys of PuTTY. An encrypted key of each format is asked for (T-287).
- A passphrase given with `-N` or `-P` is refused (exit 64), because each
  process on the host can read a command line. `-N ''` and `-P ''` are
  accepted. With no terminal and no `SSH_ASKPASS`, podssh refuses at once
  and names `-N ''` (and `-P ''` for `-p` and `-c`, also when the old key
  needs no passphrase and the new one is asked, T-971); it does not wait.
- `-F HOST`, `-R HOST` and `-H` find, remove and hash the lines of a
  `known_hosts` file (`-f FILE`, else `~/.ssh/known_hosts`), with the lines
  and the messages of OpenSSH's `ssh-keygen` (T-019); a host on another port
  than 22 is `[HOST]:PORT`. `-R` and `-H` keep the old text in `FILE.old`
  (a private file), and put the new one in place whole, with the file's
  mode (`pod_core::files::replace`), under the lock of `podssh ssh`: a run
  that waited for it meanwhile writes its line to the new file. Each line
  that is not changed stays byte for byte. Two calls differ from OpenSSH's,
  so that nothing is lost: `-R` keeps a line that names the host through a
  wildcard, as its key is for other hosts too, and says so; and a line that
  is no line of a host key stays as it is, where OpenSSH refuses to rewrite
  the file.
- `-Y sign`, `verify`, `check-novalidate`, `find-principals` and
  `match-principals` make and check SSH signatures (PROTOCOL.sshsig) as
  `ssh-keygen -Y` does, with its lines and messages (T-020); git's signing
  with SSH keys calls them. `sign` signs each FILE to `FILE.sig`, never over
  one, or standard input to standard output; the agent signs when it holds
  the key of `-f` (with `-U`, the agent alone), else the private key in
  `-f`. An RSA key signs with SHA-512 through aws-lc-rs. `verify` reads an
  allowed-signers file with its `namespaces=`, `valid-after=` and
  `valid-before=`, and a failure exits 1 where OpenSSH exits 255; `-r`, a
  revocation list, is refused.
- `-Y sign -f KEY-cert.pub` signs with a certificate, as OpenSSH's does:
  the private key is KEY (the path without `-cert.pub`, or `.pub`), or the
  agent's, and the signature carries the certificate (T-289). `-f KEY`
  signs with the plain key even when `KEY-cert.pub` is beside it, as
  OpenSSH reads `KEY.pub` there. A `cert-authority` line of the allowed
  signers allows such a signature when its key is the certificate's CA and
  the certificate is a user certificate, valid at the time (or
  `-O verify-time=`), that lists the principal of `-I` (with no wildcard);
  a refusal says OpenSSH's `FILE:N: certificate not authorized: REASON`.
  A plain line of the key does not allow it, and a `cert-authority` line
  allows no plain signature, as OpenSSH compares the types.
  `find-principals` prints the principals of the certificate that the
  line's patterns match, `check-novalidate` and `verify` name the key
  `ED25519-CERT` (or the type's), and `-O print-pubkey` prints the
  certificate. As in OpenSSH, the critical options of the certificate are
  not read: they restrict a login, not a signature.
- `-s CA -I ID` certifies each FILE, a public key, into `FILE-cert.pub`
  (PROTOCOL.certkeys), and `-L` prints a certificate, with the lines and the
  messages of `ssh-keygen` (T-021): `-n` the principals, `-V` the validity
  (`+52w`, or FROM:TO of `+TIME`, `-TIME`, `YYYYMMDD[HHMM[SS]][Z]`, `always`
  and `forever`), `-z` the serial, `-h` a host certificate, `-O` its
  options (`clear`, the `permit-` and `no-` flags, `force-command=`,
  `source-address=`, `verify-required`, `extension:` and `critical:`), `-U`
  a CA in the agent, and `-t rsa-sha2-256` the signature of an RSA CA
  (SHA-512 by default, through aws-lc-rs). As OpenSSH does, a certificate
  replaces the one that is there, whole and with its mode: it is public, and
  made again at each renewal; a new one is 0644, as `ssh-keygen` makes it.
  A failure exits 1 where OpenSSH exits 255; `-D` (PKCS#11) is refused.
- `-e` prints a public key in the format of `-m`: RFC4716 (the default),
  PKCS8 or PEM; `-i` reads one and prints it as a line of OpenSSH; `-m PEM`
  or `-m PKCS8` with a new key or `-p` writes the private key in that format,
  encrypted as OpenSSH encrypts it (T-022). An Ed25519 key has a form of
  RFC 4716 only: `-e` refuses the others by name, and a new key or `-p`
  keeps OpenSSH's format and says so, as `ssh-keygen` writes it. `-i`
  imports public keys only: podssh never prints a private key. `-y` and
  `-l` read a key in each format that `podssh ssh -i` reads, and ask for its
  passphrase.
- `-t ed25519-sk` and `-t ecdsa-sk` make a key in a security key (FIDO2),
  as OpenSSH's `ssh-keygen` does (T-229). The device keeps the key; the
  file holds the device's handle of it, the application and the flags, in
  the format of OpenSSH (PROTOCOL.u2f), and needs the device for each
  signature. `-O resident`, `-O verify-required` (the device's PIN at each
  use), `-O no-touch-required`, `-O application=ssh:NAME` and
  `-O user=NAME` are those of `ssh-keygen`; `-O device=PATH` names a
  device on Linux. `-O challenge=` and `-O write-attestation=` are
  refused: podssh keeps no attestation of the device. The probe comes
  first: with no device that podssh may reach, `keygen` names the reason
  and exits 1, before it asks a passphrase or writes a file. See
  "Security keys" below.
- `-t ecdsa-tpm` makes an ECDSA P-256 key in the machine's TPM 2.0, sealed
  to the PCRs of `-O pcr=LIST` (7 by default); `-O device=PATH` names the
  TPM. With no TPM, `keygen` exits 69 and writes nothing (T-839). See "Keys
  sealed to a TPM" below.
- DSA is refused, because OpenSSH 10 removed it.
- An RSA key is made by aws-lc-rs, whose RSA is constant-time, never by the
  `rsa` crate, whose private-key operations are not (RUSTSEC-2023-0071, the
  Marvin attack): 2048, 3072 (the default), 4096 or 8192 bits, the sizes
  that aws-lc-rs makes (T-257).
- The comment is `USER@HOST`, with the local user's name as `podssh ssh`
  takes it: the variables first, the user database's entry last (T-500).

### Security keys

A key of a security key (`sk-ssh-ed25519@openssh.com`,
`sk-ecdsa-sha2-nistp256@openssh.com`) signs in its FIDO2 device: the key
never leaves it, and each signature needs a touch (T-229). podssh makes
such a key (`podssh keygen`), signs a login with its file (`podssh ssh -i`,
and the default files `id_ecdsa_sk` and `id_ed25519_sk`), and holds one in
`podssh agent`. Each use probes the way to the device first, and never
assumes one:

- On Linux, podssh speaks CTAP2 over the kernel's raw HID devices,
  `/dev/hidraw*`, in its own code: the framing of CTAPHID, CBOR, and the
  PIN protocol one. The probe keeps the devices whose report descriptor is
  a FIDO device's, read in sysfs, else from the device, and that this user
  may open; most systems give that access through a udev rule
  (`TAG+="uaccess"`). A device that speaks U2F only (CTAP1) is refused.
  With several devices, `keygen` asks for one (`-O device=PATH` or
  `PODSSH_SK_DEVICE`), and a signature goes to the device that holds the
  key, which each device tells at once with no touch.
- On Windows, podssh asks the WebAuthn API of the system (`webauthn.dll`,
  of Windows 10 1903 and later), loaded at run time; Windows shows its own
  dialog for the touch and the PIN, and needs no right of an
  administrator. A session with no window for that dialog is refused.
- On each other system (macOS among them) podssh has no way to the device
  and says so; a key that an agent holds (OpenSSH's `ssh-agent`, with its
  own helper) still signs through the agent.
- A device has 30 s for an operation, the touch included; then podssh
  cancels it and says that nobody touched the key. The touch is no
  question: `BatchMode` does not stop it, and forbids only the question of
  the PIN of a key made with `verify-required`. The time of the device
  does not count against `ConnectTimeout`. The server is asked first
  whether it takes the key, so a key that it does not take asks for no
  touch.
- With no device, a login skips the key before the server sees it: `-v`
  says why, and so does the message of a login that fails. A device that
  does not sign (no touch, a wrong PIN) lets the next key go on.
- `PODSSH_SK_DEVICE` names the device on Linux (a path of
  `/dev/hidraw*`); `none` turns security keys off on each system.
- The signature that podssh sends is OpenSSH's (PROTOCOL.u2f): the
  device's signature, then the flags and the counter that the device
  signed. The tests check it against signatures that OpenSSH made, the
  vectors of ssh-key 0.7.0-rc.11.

### Keys sealed to a TPM

`podssh keygen -t ecdsa-tpm` makes an ECDSA P-256 key in the machine's TPM
2.0, sealed to PCRs of the SHA-256 bank (T-839): PCR 7 by default, the
state of Secure Boot, or the list of `-O pcr=LIST`. The key never leaves
the TPM, and the TPM signs with it only while those PCRs hold the values
that they held when the key was made. Each use probes the TPM first:

- The key's `authPolicy` is the digest of one `TPM2_PolicyPCR`, and the key
  has no `userWithAuth`: the TPM takes no password for it, only a policy
  session that ran that command while the PCRs held those values. A boot
  that measured something else (another boot loader, Secure Boot turned
  off) makes the TPM refuse the key; `podssh ssh -i` says so in one line
  and tries the next key.
- The file is a `TSS2 PRIVATE KEY` (the draft of James Bottomley that
  openssl_tpm2_engine, tpm2-openssl and ssh-tpm-agent read); its parent is
  the owner's P-256 storage key of the TCG's H-2 template, which each
  reader makes again from the TPM's seed. A copy of the file on another
  TPM does not load. `FILE.pub` holds the public key, as OpenSSH writes it.
- Before the file is written, podssh reads the policy in a trial session
  of the TPM and compares it with its own digest, and the new key signs
  once and the signature is checked: a key that cannot sign now is never
  written.
- podssh reaches the TPM through `/dev/tpmrm0`, the kernel's resource
  manager, which keeps each connection's handles apart; podssh also
  flushes each handle that it made on each path. `-O device=PATH` or
  `PODSSH_TPM_DEVICE` names another device, or the socket of a TPM in
  software (`swtpm socket --server type=unixio`); `none` turns TPM keys
  off. A command has 30 s.
- With no TPM, as in a container or a sandbox, `keygen` says why and
  writes nothing (exit 69), and a login skips the key before the server
  sees it, with the reason under `-v` and in the message of a login that
  fails.
- On Windows podssh reaches the TPM through the TPM Base Services
  (`tbs.dll`, loaded at run time, which is the probe): `Tbsi_GetDeviceInfo`
  must name a TPM 2.0, and each context's handles are its own, as with
  `/dev/tpmrm0`. Each command runs on a thread of its own for 30 s; past
  that, `Tbsip_Cancel_Commands` cancels it and the context takes no more.
  A device or a socket named there is refused. Windows 10 1607 and later
  set the owner's password at random and keep none (Microsoft's "Change
  the TPM owner password"), so the owner's storage key cannot be made: a
  key is then made under the storage key that the TPM keeps at
  `0x81000001`, and its file names that parent, which other readers of the
  draft load as is. This holds on any TPM whose owner has a password.
- `podssh agent` holds a key sealed to a TPM: `podssh agent add FILE`
  sends the extension `tpm-add-key` in the layout of ssh-tpm-agent's
  `ssh-tpm-add` (the code 17, `TPMKEY`, the file in PEM, an empty
  certificate, the constraints), so `ssh-tpm-add` works with podssh's
  agent too, and OpenSSH's agent refuses it. The agent keeps the file only
  once the key signed a fresh challenge in the TPM; it lists the key after
  russh's keys and the security keys, signs each request in the TPM (one
  operation at a time, on a thread that may wait), and removes it. A
  certificate, a confirmation of each use and an unknown constraint are
  refused; a locked agent signs and lists none. It never holds a private
  scalar: the file's private part loads only in that TPM.
- `podssh serve --host-key FILE` takes a key file of a TPM. russh's server
  takes its host keys as private keys and asks serve's own signer first
  (podssh's patch 0015 of russh, `Config::host_key_signer`), so russh gets
  a stand-in: the TPM's public key with a private scalar of zeros, which
  p256 refuses to sign with. serve's signer finds the TPM by the public key
  and signs each exchange hash there; a stand-in that no TPM holds is
  refused, never left to russh, and no patch of russh was needed. The key
  must sign at the start, else serve does not start (78). The TPM's
  signature waits on the thread of the exchange: a second or so, once for
  each key exchange.
- The offline update: `-O policy-key=FILE` names an ECDSA P-256 key of
  SSH (`podssh keygen -t ecdsa`), kept off the host. The key's policy is
  then one `TPM2_PolicyAuthorize` that names that key and a policyRef of
  32 random bytes, and the file's `authPolicy` holds the signed policies,
  as the draft of the key files writes them: each a `TPM2_PolicyPCR`,
  then a `TPM2_PolicyAuthorize` whose signature covers the PCR policy's
  digest and the policyRef. The file holds the first, the PCRs of now.
  After a firmware's update moved PCR 7, `podssh keygen -t ecdsa-tpm -O
  add-policy -O policy-key=FILE -f KEY` signs the PCRs of now into `KEY`,
  first, and the key signs again; `-C` names the policy, and `-O pcr=LIST`
  names other PCRs than those of the newest policy. The file is replaced
  whole or not at all, and only once the key signed with the new policy.
  A login tries each signed policy, the newest first: the TPM checks its
  signature (`TPM2_LoadExternal` of the policy key in the owner's
  hierarchy, `TPM2_VerifySignature`), and its ticket lets
  `TPM2_PolicyAuthorize` put the key's digest in the session. A signature
  that the file's writer changed, or one of another key, is refused by the
  TPM's own check. The public area of the policy key is the one that
  openssl_tpm2_engine gives an outside ECC key, so both tools name the
  same key alike.
- What a writer of the same disk can do: replace the key file with one of
  its own key, which the server does not know; or wait for a boot whose
  PCRs match. It cannot make the TPM sign with this key under another
  boot state, nor carry the key to another machine; nor, with the policy
  key off the host, sign a policy for a boot state. A kernel's update
  leaves PCR 7 alone; a firmware's update or a change of Secure Boot's
  keys moves it: a key of PCRs alone is then made again, and a key of a
  policy key takes a new signed policy. Sign a new state only once you
  know why it changed: the key then signs in it, a tampered one too.

## `podssh node`, `podssh operator` and `podssh relay`

`podssh man node`, `podssh man operator` and `podssh man relay` give the
commands. The rules behind them:

- **A pair has a label.** The relay names a pair, and the name changes with
  each new pair. NAME is the user's label for the pair in the cache
  (`pair-NAME.json`, mode 0600), so a script stays the same. A label, a
  route's name and a share's have 1 to 128 lower-case letters, digits, `.`,
  `-` and `_`, and begin with neither `.` nor `-`. Any other is refused
  (64) before any request, by a line that names its cause: its length, its
  first character, or the character not allowed (T-1123).
  `relay pair NAME` makes and keeps one; `node NAME TARGET` serves it;
  `relay status NAME` asks whether its node is online, and `relay status
  --pair-file FILE` the same of an operator's file (T-591); `relay revoke
  NAME` stops it and forgets it. At podssh's relay role, `relay halt NAME
  [--reason TEXT]` keeps its operators out while its node keeps its
  socket, and `relay resume NAME` lets them in again (T-647).
- **A pair expires, and its node goes on (T-395).** A pair lives 72 h at
  most. Where the relay renews one, the node renews its own in its last day
  (T-592). Where the relay renews none, the node says the expiry 24 h, 6 h and
  1 h before it, with the command that makes the next pair. `relay pair
  NAME` refuses a pair with more than 24 h left, and in the last 24 h makes
  the next one, which takes the label's place in the store; the node takes
  it at the expiry, with no new start, and exits 77 when none was made. A
  node stopped on the relay deletes the stored pair only while it is its
  own.
- **A pair's part moves by a short code (T-086).** `relay pair NAME
  --code` gives the pair stored under NAME while it has 10 minutes left
  (else it makes the next one first) and the node's key, by a code of the
  mailbox's nameplate and three words of the PGP list. The code shows on
  the run's terminal alone, stderr when it is one, else the process's
  terminal; a run with none is refused (64) before a pair is made. stdout
  gets one line, `NAME: given to SHA256:...; expires ...`. `relay join
  NAME` reads the code at a prompt, or one line of a pipe, never argv; it
  pins the node's key under NAME (`known-nodes`), gives this host's key
  (`client.key`, `--client-key FILE`), and keeps the part as
  `operator-NAME.json`, which `operator`, `ssh node://`, `proxy node://`,
  `pipe`'s `node:` and `relay status NAME` read where no pair is stored
  under NAME; a whole pair under NAME refuses the join (78). `--allow FILE`
  of the giver adds the operator's key to the node's allowlist. The ends
  meet at magic-wormhole's public mailbox, then Least Authority's (Q65), or
  at those of `--pair-mailbox URLS` or `PODSSH_PAIR_MAILBOX` (`no` turns the
  pairing off, 78; the flag's `no`, 64), such as `relay serve`'s
  `wss://HOST/v1/mailbox`. A wrong code, a code that nobody holds (it
  expired, it was used) and a node's key that differs from the pin are 77;
  nobody within the code's 10 minutes and no mailbox reached are 69.
- **`relay spec` checks the relay, not a pair.** It reads the relay's
  `/health` and `/llms-full.txt`, or the file of `--document`, and checks
  the document against the facts that podssh was built with: exit 0 when
  each holds, 1 when one does not (the relay changed), 69 when the relay
  could not be read (T-060).
- **`relay conform` checks a relay by using it (T-713).** `--relay-host
  HOST[:PORT]` is needed, one host, so the default relay is checked only
  when a person names it. Each check is an object, `id`, `clause` (the
  head of a section of [relay.md](relay.md)), `verdict` (`pass`, `fail`,
  `skip`), `detail` and `ms`; a line each, or `--json`. Forward: `/health`,
  `/relays.json`, the mint and the token's form, an upgrade with no token
  and with a forged one (403), a token of one session in the query string
  (taken, as the contract's form for a client that sets no header; skipped
  where the relay mints none),
  `?dial=lazy`, a Ping, the Close before the dial (1000), and
  `169.254.169.254:80` refused (403). With `--target HOST:PORT`: bytes each
  way, the Close after them (1000), and on a quiet session beside the
  others the keepalive and the idle cut of `idle_timeout_ms` (1001), up to
  300 s. `--reverse`: a pair of the check's own, the node's `hello`, `open`
  and `ready`, a byte each way, `close {id}`, the status, a wrong stop token
  (403), `ext.renew` and `ext.halt` from the relay's offers, then the stop
  (always, after a failure too) and its tokens refused. Exit 0, 1 for a
  fail, 69 when the host did not answer, 64 for a bad flag; no token is
  printed.
- **The relay's own state, with nothing but the binary (T-058).**
  `relay status` with no NAME asks each relay host for its `/health`, one
  after the other, a line for each as it answers (the code that `doctor`
  uses, in `podssh-relay`): 0 when a host answered, 69 when none did.
  `relay rank` measures each host from this host, one at a time (T-606):
  the default host and each host of its pool, or the hosts of
  `--relay-host`; `--rounds N` rounds (3) of a session to `github.com:22`
  (`--target HOST:PORT`) each, in a new random order, 250 ms apart, within
  10 minutes; the dial, TLS and the upgrade timed, the token's time left
  out, and `--count N` pings (5). The order: the share of failed probes,
  then both legs (T-1176; else the median time to open), then the p95, a tie
  within 50 ms or 10 % kept in the order given. The rank goes to stdout (`--json`, one object)
  and into the cache, `relay-rank.json`, private, with no token and the
  egress as a digest of the proxy's host and port or `direct`; it holds
  4 h for that egress, a rank for each target. `--cached` prints one (`--target`) and `--forget` removes each,
  neither connecting. Exit 0 when a host opened, 69 when none did or with
  `PODSSH_OFFLINE`, 64 for a bad flag. While a rank holds for this
  egress, the default list takes it (T-607): the default host and the best
  three other hosts of the pool, the default host at its place in the rank;
  the times of each run's own race order the pool where none holds;
  `PODSSH_RELAY_RANK=no` or `RelayRank no` turns both off (a variable that
  is set wins over the file), and `status`'s `relay_order`, `doctor`'s
  line `rank` and `relay info` say which order a run takes. With `RelayRank auto` or
  `PODSSH_RELAY_RANK=auto` alone, never by default (Q89, T-608), a session
  of `ssh` on the default list ranks in its background when no rank of `github.com:22` holds
  for this egress: the default host and its pool, 8 hosts in a day, one at
  a time, the first after 60 s, then one each 10 s at most, none during a
  race, none past the session's end, each a session to `github.com:22` with
  `?dial=lazy` and three pings that dials no target; kept after each probe,
  source `background`, and gone on with by the next session of the day when
  the first ended before it. `status` gives `relay_rank_auto` and the
  rank's `source`, and `doctor`'s line `rank` the setting and the last
  background rank's age.
  `relay info [HOST PORT]` reads the first host's `/relays.json`: the edge
  that this host reaches, the pool in the relay's order, the limits, and
  with a target the URL that the relay chooses for it. The relay ranks the
  pool from the edge that served the request, so the line says so, names
  the edge, and points to `relay rank` (each host of the pool),
  `relay status` and `ping --relay-host HOST`, which measure from this
  host; a document that names no edge and scores no host above 0, as
  `relay serve`'s, reads "the relay gives no estimate of a round trip".
  The next line names the order that a run from this host takes, in the
  words of `doctor`'s line `rank`, with the list in that order, read from
  the cache with no connection. `--json` keeps the relay's fields and adds
  `pool_order` (`by`, `edge`, `measured_here`) (T-610, GitHub #125),
  `relay_order` (`status`'s word, or `named` for a list that the user
  named) and `relay_list` (each `host` and `port`, in that order) (T-618). `relay trace HOST PORT`
  asks the first host to dial the target and read its first line: the
  verdict, the address dialed, the times and the banner, cleaned to one
  line. The token goes in `X-Relay-Token`, never in the URL, and a cached
  token that the relay refuses is minted again once. The target is checked
  first, so no text can add a query parameter. 0 when the trace ran, 69
  when the relay would not dial the target (a blocked range, a name with
  no address), 77 when it refused the token. On the relay's VPC road a
  closed port also connects, so the verdict (`live`, or
  `silent-or-unreachable` for a target that sent nothing) is the answer,
  not the connection. The caller's address and place, which `/trace` also
  sends, are never shown. `--json` gives each answer as one object: each
  host, the relay's `/relays.json` as it came, or its view of the target.
- **`relay serve` renews its certificate with no restart (T-447).** It reads
  `--cert` and `--key` again on SIGHUP, and when either file changes (it
  looks each minute, the one way on Windows, which has no SIGHUP): the next
  handshakes take the new pair, each open session keeps its own, and a pair
  that does not load, or whose key is not its leaf's, is said on stderr
  while the old one stays. `--acme NAME` takes the certificate from an ACME
  CA instead: Let's Encrypt, or the directory of `--acme-directory URL`,
  checked against `--ca-file`. The CA validates NAME by TLS-ALPN-01 on the
  role's own listener, so NAME must resolve to the host and its port 443
  reach `--listen`; nothing else listens. The account's key and the
  certificate, with its own key, are kept in the cache (`acme/HOST-DIGEST/`:
  `account.key` and `NAME.pem`, mode 0600), so a restart serves the one kept;
  the role renews it 30 days before its end (a third of its life, for a
  shorter one), with a new key, and asks again after 5 minutes, doubling to
  6 hours, when a renewal fails, keeping the old one. A first order that
  fails stops the role with the CA's reason (69); `--acme` beside `--cert`,
  a name that is no DNS name of two labels, and `--ca-file` with files are
  usage errors (64). `scripts/interop-acme.sh` runs it against Pebble, Let's
  Encrypt's server for tests (`.github/workflows/acme-interop.yml`).
- **`relay serve` takes the cleartext road beside TLS (T-326).** Its
  listener peeks at the first byte of each connection: a record of TLS's
  handshake goes to TLS, as before; another is served with no TLS, for a
  client whose proxy cuts TLS, and only with what a session needs with a
  token of one session: `GET /health`; `POST /v1/mint?once=1`, for whom
  `--mint` names and under the same brake, a token that lives 5 minutes,
  with `"once": true`; and `/connect/HOST/PORT` with that token, which its
  upgrade spends, whatever its end. A token of 72 h, its mint, the reverse
  road, the documents and the probes get `403` there. `--cleartext no`
  serves TLS alone; another word is a usage error (64). The first line says
  which ([relay.md](relay.md), "The cleartext road").
- **A signed list of deployments (T-346).** A relay host outside the
  default's domain joins the default list from a list that `/relays.json`
  carries, signed by a key that this binary trusts ([relay.md](relay.md),
  "A signed list of deployments"): after the default host and three hosts of
  its pool, at most four hosts of the other deployments, each minting its
  own token; never in a list that the user names, nor with
  `PODSSH_RELAY_TOKEN`. The keys: those compiled in, `PODSSH_RELAY_KEYS`
  and the settings file's `RelayKeys` (`SHA256:...` or 64 hex digits, by
  commas; `none` trusts no key), and the members of the net with the role
  `relay`; a bad word is 78. `relay info` names the first host's list (the
  key, whence it is trusted, the serial, the end, each deployment) or why it
  is not used, and keeps a list that holds (`--json`: `signed_list`); `relay
  status`, `status` (`deployments`) and `doctor` (`deployments`) name each
  deployment of the list, and whether its list was signed. `relay serve
  --deployment NAME=HOST[:PORT][,...]`, repeatable, signs a list of those
  deployments in its `/relays.json` with the key of `--list-key FILE`
  (`relay-list.key` in the cache, made when it is missing), whose
  fingerprint its first line names; `--list-key` with no `--deployment`,
  two deployments of one name and a bad host are usage errors (64).
- **The net's relay members (T-617).** A member of the net with the role
  `relay` whose host the net's document names (`podssh net add NAME KEY
  --roles relay --relay-host HOST[:PORT]`) is asked for its list with no
  `--relay-host`: before the race of a session on the default list, and
  before `relay status` asks its hosts, a run asks that host's
  `/relays.json`, once a day for each member whatever it answered, 5 s for
  each and 8 s in all, with no token; the list is taken only when the
  member's key signed it, and its deployments follow the default list in
  that run. None is asked with `PODSSH_RELAY_TOKEN`, a list that you name,
  or no cache; the asks are kept as `relay-members.json`. `relay status`
  names each relay member, its host, and its list taken (its serial) or
  why not, and when it was asked; `--json` adds `members`.
- **`relay serve` offers HTTP/2 with extended CONNECT (T-321).** Its TLS
  offers `h2` before `http/1.1`; a client that chooses it gets SETTINGS that
  offer extended CONNECT (RFC 8441), 16 streams at once and windows of 1
  MiB for each and 16 MiB for the connection. A `CONNECT` with `:protocol
  websocket` is the upgrade of its path, with its token, its checks and its
  brake, answered `200`; `/health`, `/relays.json`, `/trace`,
  `/llms-full.txt` and the mint answer there too, and each other request is
  reset with `HTTP_1_1_REQUIRED`, which a client of HTTP/2 follows over
  HTTP/1.1. Its stdout says `h2` for each such connection. `--http2 no`
  offers `http/1.1` alone, as before; another word is a usage error (64).
  The first line says which ([relay.md](relay.md), "The relay role's
  HTTP/2").
- **`relay serve` counts what each key carried (T-636).** With `--mint
  keys:FILE` or `net`, each session of its forward road is charged to its
  token's key at its end, each way apart; `--quota MIB` (1 to 16777216) is
  each key's budget for a day (UTC), past which a session gets `403 forward:
  this key's quota of MIB for today is spent` before its target is dialed,
  and `--usage FILE` keeps each key's totals of today and the day before
  across a restart, a private file written each 2 s while a count moved (a
  file that does not read stops the start, 78). SIGHUP says each key's
  totals on stderr. Either flag with `--mint anyone` or `nobody`, or a quota
  that is no whole number in its bounds, is a usage error (64)
  ([relay.md](relay.md), "What each key carried, and its budget for a
  day").
- **`relay serve --mint keys:https://URL` (T-646).** The list of keys may
  be a URL's, for a role whose image has no writable volume: fetched through
  the host's proxy with the trust of `--ca-file`, before the role takes a
  connection (a fetch that fails stops the start, 69), then each
  `--list-ttl SECONDS` (300); a copy older than that and `--list-stale
  SECONDS` (3600) lets no key mint. An `http://` URL, and `--list-ttl` or
  `--list-stale` with no list of a URL, are usage errors (64); each line
  names the URL by its host alone. `node --quick-tunnel --relay --mint
  keys:https://URL` takes it too ([relay.md](relay.md), "A list of keys at
  a URL").
- **`relay serve --sshd ADDR:PORT` shares its port with an sshd (T-644).**
  A connection of the listener whose first four bytes are `SSH-`, an SSH
  client's version line, goes to the sshd at ADDR:PORT, its bytes peeked
  and never taken, then copied both ways; a record of TLS goes to TLS and
  another start to the cleartext road, as before. The sshd is dialed by the
  role's way out, with no policy of targets, so the loopback goes directly.
  The first line says that the port publishes a shell, behind that sshd's
  own authentication; a line on stdout names each client and the role's
  end of its connection to the sshd, which the sshd's log names in its
  place. An sshd that does not answer gets the client one line that says
  so. A name in place of an address, and `--sshd` with another subcommand,
  are usage errors (64) ([relay.md](relay.md), "SSH on the relay role's
  port").
- **`relay serve --publish NAME=PAIR` and `node --publish-tls TARGET`
  publish a node's HTTPS site by its name (T-649).** Before its own TLS,
  the role peeks at a connection's ClientHello, 10 s and 16 KiB at most:
  NAME, in any case, goes to the node of PAIR, a pair of the role's, its
  bytes untouched, and each other start goes on as before. The node serves
  each session as one connection to TARGET, a TLS service of its host whose
  own certificate answers, with no resumable layer and no end-to-end
  channel; with `--acme SITE` it ends TLS itself with a certificate of
  ACME's TLS-ALPN-01, whose validation the role sends it, and TARGET gets
  the cleartext. Each line names the name, never the bytes. A row out of
  shape, the role's own `--acme` name, `--publish` with another subcommand,
  and a TARGET or a flag of another road, of the layer or of the channel
  beside `--publish-tls`, are usage errors (64) ([relay.md](relay.md), "A
  name published on the relay role's port").
- **A node as a service, with no privilege (T-121).** `node NAME TARGET
  --install` probes for a way that this user may use: a user unit of
  systemd when `systemctl --user` answers, else a LaunchAgent when
  `launchctl` has the user's login session, else two lines of the crontab
  when `crontab -l` answers, and on Windows a task at the user's logon,
  made from XML by `schtasks`, as a logon trigger of a user with no
  privilege must name that user and run with its token; never a Windows
  service. With none, the command to run at login, and 69. The service runs
  the binary by its absolute path with the node's TARGET and flags, and
  `--env-file`: a service starts with none of the shell's variables, and a
  node behind a proxy reaches no relay without them, so the variables that
  the node reads go into `node-NAME.env`, a private file beside the pair.
  No token goes into it or on a command line: the pair's tokens stay in
  `pair-NAME.json`, and `PODSSH_RELAY_TOKEN` and the secrets of Cloudflare
  Access are not carried (a proxy's password is, in the private file, as a
  proxy that asks for one is not reached without it). podssh says whether
  lingering is on, and `node` and `serve` never run `loginctl`; `podssh up
  --service` runs `loginctl enable-linger USER` where lingering is off
  (T-1207; a refusal is one line and the install still ends with 0).
  `--uninstall` removes the
  unit (stopped first), the LaunchAgent (booted out first), the lines of
  the crontab with their mark, or the task, and the files of variables, of
  the lock and of the log: what `--install` and its runs wrote, and nothing
  else. `podssh serve NAME --install` takes the same module.
- **The service is the run that was asked for (T-1412).** Each flag of
  `node` and `serve` reaches the service, or `--install` refuses it by its
  name: a new field of the arguments does not compile until the installer
  names it. `--install` checks what the run checks and refuses with the
  run's code: a road that needs a door with neither `--allow` nor a net
  (64), settings or a file of `PODSSH_NET` that cannot be read (78), a
  variable that no line of the file can hold (78). A variable that names a
  file goes in by its whole path. A note says the service's door, and each
  thing that is left out. The service reads the file of its variables
  first, and then finds its settings (`settings::again`), so `NetUrl` of
  the settings that `PODSSH_SETTINGS` names is the service's net. Where the
  settings name the net, the file names the settings (`PODSSH_SETTINGS`):
  settings that go later stop the service. A run of `--env-file` that ends
  with 64 or 78 while a file that it names, or the cache, cannot be found
  ends with 69 (`later.rs`): a disk that is mounted later in the boot is no
  wrong setting, and a service manager starts again after 69. A first fetch
  of the net that fails is 69 for the same reason; another owner's document
  is 78. A node that took the place of the binary before it (an upgrade)
  goes on where that fetch fails, its net's door shut until one works, as
  its sessions would end with it. So the new binary, asked before an
  upgrade, takes a node whose net's document is not there but has a URL;
  on Linux it reads the node's own flags (`--net-url`, `--net-owner`) for
  that, elsewhere the settings alone. The file's first lines say
  which podssh wrote it. A service whose file has no such line was
  installed by an older podssh, which could leave out flags: it says so at
  each start, and `--install` with all of its flags again ends it.
- **A service that always starts again (T-393).** A server that only the
  tunnel reaches is locked out while the tunnel is down, so each way starts
  the run again whenever it ends, with no limit of starts. The unit has
  `Restart=always`, `RestartSec=5` and `StartLimitIntervalSec=0` (in
  `[Unit]`, and `StartLimitInterval=0` in `[Service]` for a systemd older
  than 230), and `RestartPreventExitStatus=64 78`: a refused command line or
  setting stays down, as no start changes it, but 77 (an expired pair, a
  refusal of the relay) starts again, so that a pair made again with `relay
  pair NAME` is taken at the next start with no new `--install`. A unit
  installed with `--access-host` sets `RestartPreventExitStatus=64 77 78`
  instead, so bad or revoked Cloudflare Access credentials stop restarting
  instead of looping every 5 s. The
  LaunchAgent (`~/Library/LaunchAgents/dev.pod-agent.node.NAME.plist`) has
  `RunAtLoad`, `KeepAlive` and a `ThrottleInterval` of 5 s, and is loaded
  by `launchctl bootstrap gui/UID`, removed by `bootout`; its stderr goes
  to `node-NAME.log` beside the variables, as launchd keeps no journal.
  With no login session at the screen (a Mac reached over SSH alone) the
  crontab's way is taken, whose line at boot needs no login. The crontab
  gets a line each 5 minutes beside `@reboot`, which starts the run when it
  is not running. The Windows task also starts each 5 minutes while the
  user is logged on (a time trigger, with `IgnoreNew` for a running one),
  and a minute after a failure; after a reboot it waits for the logon, and
  its line names the task at boot that only an administrator can make.
  A new `--install` removes what an earlier one made by another way, or under the name before T-1175 (`podssh-VERB-NAME`, `dev.podssh.VERB.NAME`), so
  that two ways never start the same service. Each name is neutral by default (T-1175): the unit `pod-agent-VERB-NAME`, the label `dev.pod-agent.VERB.NAME`, the description `pod-agent VERB NAME` (`crates/podssh-cli/src/node_install/names.rs`); `node` and `serve` take `--unit-name UNIT`, which `--uninstall` needs again, and a name that would hide another's unit of systemd or launchd is refused (78). The mark and the command still name podssh: no disguise.
- **A unit read before it is installed, and a system unit of a named user
  (T-709).** `node NAME ... --print-unit` prints the unit that `--install`
  would write and writes nothing, on any system; `serve NAME ...
  --print-unit` prints the one that `serve NAME --install` writes (T-1076).
  `--install --system --run-as USER` writes
  `/etc/systemd/system/pod-agent-node-NAME.service` and runs `systemctl
  daemon-reload`, `enable` and `restart`. It probes first: root (77),
  `/run/systemd/system` (69), USER's line of `/etc/passwd` (78, read as a
  file: a static binary has no NSS), and USER's cache of podssh (69); USER
  root is refused (64). The unit has `User=USER` and `HOME`,
  `XDG_CACHE_HOME` and `XDG_CONFIG_HOME` of USER's home, so the node reads
  the pair and keys that USER's own runs keep; root reads none of them.
  The file of the variables goes to `/var/lib/pod-agent-node-NAME/` (whatever `--unit-name` says, as root makes it USER's), the
  unit's `StateDirectory`: root makes the directory USER's, then writes a
  new file of mode 0600 with no link followed, gives it to USER by its
  descriptor and renames it into place, so no link of USER's leads a write
  of root's elsewhere; root never writes in USER's home. The installer's
  own places (`XDG_CACHE_HOME`, `XDG_CONFIG_HOME`, `PODSSH_CACHE_DIR`) are
  not carried. The unit holds no secret, as each user may read it. Its
  hardening: `NoNewPrivileges`, an empty `CapabilityBoundingSet`,
  `RestrictSUIDSGID`, `ProtectSystem=strict`, `ProtectHome=tmpfs` with
  USER's cache bound in (and its settings, read-only), `PrivateTmp`,
  `PrivateDevices`, `ProtectKernelTunables`, `-Modules` and `-Logs`,
  `ProtectControlGroups`, `ProtectClock`, `ProtectHostname`,
  `ProtectProc=invisible`, `RestrictNamespaces`, `RestrictRealtime`,
  `LockPersonality`, `MemoryDenyWriteExecute`,
  `SystemCallArchitectures=native`, `SystemCallFilter=@system-service` with
  `EPERM`, `RestrictAddressFamilies=AF_INET AF_INET6 AF_UNIX` and
  `UMask=0077`. The directory of each file that a flag or a carried variable
  names is bound in where `ProtectHome` hides it, or made writable where the
  run writes the file (`--key`, `--pairs`, and `PODSSH_NET` in a directory
  of USER's). A variable that
  names a file in root's home is refused (78), and so are root's own
  settings when their `NetUrl` names the net, as the unit reads USER's. `--exit`, `--routes` and `--iroh` add `AF_NETLINK`, as the
  host's own addresses come by netlink, and the unit's comment says so; a
  roost (`--sshd`) dials an sshd of this host and relaxes nothing. serve's
  system unit leaves out each line that would change what a session may do
  (sudo, its home, any program), each named in a comment. The user unit
  keeps no hardening: a user manager may have no namespaces to give.
  `--uninstall --system` (root) removes the unit, stopped first, and the
  file of the variables, its lock and their directory.
- **serve NAME's roads at once (T-1075, GitHub #371).** `serve NAME` takes
  rows of `node`'s table (`flags::FROM_NODE`) and holds several roads under
  one keeper of the resumable layer and one end of the channel: the pair's
  road, `--derp` beside it (`node_derp_roads.rs`), `--iroh` with the pair's
  road and `--derp` (`node_iroh.rs` with `node_serve_iroh.rs`, its TARGET
  serve's pipes), and a tunnel of Cloudflare's (`--quick-tunnel` or
  `--tunnel-token-file`) beside the pair's road and `--derp`
  (`node_serve_roads.rs`, the tunnel's road `node_tunnel_road.rs`). Each
  road keeps its own loop of reconnection, so a session resumes on another
  road while one connects again. A tunnel beside `--iroh` is refused (64):
  the iroh road's node is its own. Each road's state goes to `podssh status`
  (`roads`: `pair`, `derp`, `tunnel`, `iroh`), from the road's own lines;
  the iroh road's from its endpoint's status of its home relays
  (`node_iroh_health.rs`), with its path in `via`. A test reaches the
  tunnel's road with no Cloudflare: `PODSSH_TEST_TUNNEL_EDGE` and
  `PODSSH_TEST_TUNNEL_EDGE_CA` (`quick/edge.rs`, `for_tests`) point the
  tunnel at podssh-relay's `quick::stand_in` (feature `quick-standin`)
  behind the test's TLS server (`tests/serve_tunnel_roads.rs`).
- **serve NAME as a service (T-1076, GitHub #371).** `serve NAME --install`
  and `--uninstall` take the installer of `node` above
  (`crates/podssh-cli/src/node_install/serve.rs`), not a second one: a user
  unit, a LaunchAgent or the crontab, and with `--system --run-as USER` the
  system unit of serve. The unit runs `serve NAME` with the flags of the
  run (`print.rs`, `serve_words`: `--privsep` only when given) and
  `--env-file`, the private file `serve-NAME.env` of the variables, in the
  cache, or `/var/lib/pod-agent-serve-NAME/` for a system unit; serve applies
  it first and holds `FILE.lock`, as a node does. The system unit writes
  `XDG_RUNTIME_DIR=/run/user/UID` with USER's number from `/etc/passwd`: in
  a system unit `%U` is the manager's, root's. OpenRC and runit get no unit
  until `pod-unit` renders them (PodUtils/podcrates#277); there, serve NAME
  runs under `--detach --restart`. `serve NAME --detach` is `node
  --detach`'s path (`detach::start`): this binary again with
  `--detach-child`, ready at the node's line `online`; `--restart` puts the
  supervisor of T-390 between, whose waits grow from 1 s to 30 s
  (`pod_core::backoff`), each restart one line in the log, and `podssh
  detached stop NAME` ends it. A detached serve holds its name's lock as a
  node does (`detach::lock::enter_child` takes `serve`). As PID 1, or with
  `--reap`, serve runs as the child of a reaper (`serve_reap.rs`): this
  binary again with the same words and `PODSSH_SERVE_REAPER` set to the
  reaper's pid, in a process group of its own. The reaper waits with
  `waitpid(-1, WNOHANG)` after each SIGCHLD or each 250 ms, passes SIGTERM,
  SIGINT, SIGHUP, SIGQUIT, SIGUSR1 and SIGUSR2 to serve alone, and exits
  with serve's code (128 and the signal for a signal). A reaper in serve's
  own process would take the statuses of the sessions that serve waits for;
  in two processes, serve's children stay serve's, and only orphans come to
  the reaper (as PID 1 by the kernel, with `--reap` on Linux as a
  subreaper, `PR_SET_CHILD_SUBREAPER`). `podssh serve reload NAME` finds
  the serve NAME that runs by `serve/NAME.lock` in the cache, which serve
  takes once its SIGHUP is caught (`serve_reload.rs`), and sends it
  SIGHUP: 0, else 69 when none runs, 77 when the signal is refused. Apart
  from that lock, serve NAME holds `serve/NAME.run` from before its first
  road (`serve_reload::claim`), so a second serve NAME of the same user ends
  at once with 75 and the first's pid, not after the relay's 409. The
  reload reads what SIGHUP reads (the keys, the CAs, the revoked keys, the
  routes), and then each road's setting that can change while it runs
  (`serve_cycle.rs`): the pair (`--pair-file`'s, or the one stored under
  NAME, told apart by its name and relay, so a renewal or a rotation of its
  tokens is the same pair, compared with the pair that the renewal holds,
  which an expiry's repair moves too) and the tunnel of
  `--tunnel-token-file` (its id, its account and a digest of its secret,
  as the edge takes the secret at each registration; no line says the
  secret). A road whose setting changed cycles: the pair's run of
  `reverse::run` is dropped, as a lost socket ends it, and runs again on
  the new pair with the same handler and keeper (`serve_cycle_runs.rs`); a
  stop would send each session's `close` and end it for good. The node's
  stop is made once, before the first run, so a stop or a handover that
  lands with a cycle is not lost. The renewal and the rotation of the pair
  (T-592, T-615) follow the new pair (`Held::move_to`), so the pair before
  is renewed no more. A new pair or tunnel that ends within a minute of its
  cycle, as nobody asked, gives way to the one before, once, with one line.
  The tunnel's road ends its keep and keeps the new tunnel. A road that
  ended for good is said as ended, and no reload cycles it. The sessions of
  the resumable layer are the keeper's, so they outlive a cycle; `--plain`'s
  end with their link. Each other road keeps its link. The door
  (`--allow`, the net's document) is read at each login, so it cycles no
  road; the reload says who may come in, as the start did: `--allow`'s
  keys, else the net that names the node's key, else the pair's connect
  token. Each road's runner (the relay's, DERP's, iroh's, the
  tunnel's beside them in `node_serve_roads.rs`) catches SIGHUP and takes
  the lock: before, only the relay road's did, and SIGHUP's default action
  ended serve NAME on the others. The node's other settings stay as they
  started.
- **The journal's priorities (T-640, T-674, GitHub #138).** systemd files each
  line of a unit's stderr at one priority, `info`, so `journalctl -p
  warning -u UNIT` showed nothing that the node said. Where stderr is the
  journal's own stream (`JOURNAL_STREAM` holds its device and inode, and
  they are descriptor 2's: a program that inherited the variable has
  another stderr, and a detached run's log is a file), each error line
  also goes to the journal's socket beside that stream (`socket` beside
  its `stdout`, `/run/systemd/journal/socket` by default) as one entry of
  the journal's native protocol: `PRIORITY` (3, and 2 for a fatal one),
  `SYSLOG_IDENTIFIER=podssh`, then `MESSAGE`, a message of many lines in
  the binary form, so that it stays one entry. Each line stays on stderr
  first, as before: the stream keeps the order and the unit, which the
  journal reads from the sending process and can miss when it ended at
  once. A line at `info` or below gets no copy, as the stream gives it
  that priority already, and a copy would show it twice. The lines copied
  are a refusal of each command (`Refusal`), the end of a node by a fault,
  and a retired variable ("Variables that a release stopped reading",
  below), and, since T-674, the lines of the SSH client's log (`Log`):
  `podssh ssh`, a tunnel's session (`-N -L`, `-N -R`) and the connection
  of each other command. Its error lines go at 3, and its warnings at 4:
  a remote forward that the server refused (`-R`, also by `~C`), a channel
  of agent or X11 forwarding that the server opened unasked, and the
  warnings of the settings (an agent that is not there, a
  `ServerAliveInterval` that the relay's idle cut would pass). OpenSSH has
  no level of warnings, and shows its "Warning:" lines at INFO; podssh
  shows them there too, so `-q` and `-o LogLevel=ERROR` hide them and send
  nothing, and only their copy says more. "Warning: Permanently added"
  stays at `info`: it tells of a host key recorded as asked, which is no
  fault. A log in a file (`-E LOGFILE`) sends nothing: the user named where
  its lines go, and the stream has none of them. The socket binds nothing
  and does not block, and a send that fails is dropped, never an exit
  code: a unit stops for good on 64 and 78.
  This is no outbound connection (rule 2 of `AGENTS.md`) and no helper,
  as the copy reaches the service that each line of the stream reaches,
  on the host (the call of Q86). `-y` stays refused: this is not syslog,
  and no flag turns it on or off.
- **One run of a service at a time (T-393).** A run with `--env-file FILE`
  holds an exclusive lock on `FILE.lock` (`flock`, `LockFileEx`) for its
  life, with its pid in the file. A second run with the same FILE (the
  crontab's each 5 minutes, a person, a way that an earlier install left)
  ends at once with 0, and says so only on a terminal, so that cron mails
  nothing; a second node would meet the first at the relay, and a second
  tunnel would ask the server for a port that the first holds. The kernel
  lets the lock go when the run ends, however it ends, so no stale file
  keeps a service down, as a file of a pid can. A file system that takes
  no lock is said, and the run goes on without one: a service that does
  not start is worse than two.
- **A pipe as a service (T-726).** `podssh pipe --install NAME A B` makes
  the same service of a pipe (`pod-agent-pipe-NAME.service`,
  `dev.pod-agent.pipe.NAME`, the crontab's lines, or the task
  `pod-agent-pipe-NAME`), for a local forward (`tcp-listen:PORT` to a road) or
  a gateway that outlives the shell. It runs the words that the user typed
  but `--install NAME`, in the directory where they were typed; after the
  verb come `-o BatchMode=yes`, `--env-file` with `pipe-NAME.env`, and
  `--keep-listening` where a side listens and the words lack it. A side of
  `stdio` or `fd:` is refused (a service has neither), and so is a URL with
  a user and a password, which would sit in the unit's command line; the
  refusal of such a URL shows its user part as `<not shown>`. `--uninstall
  NAME` and `--env-file FILE` are as for `ssh`.
- **A tunnel of `podssh ssh` as a service (T-393).** `podssh ssh --install
  NAME -N -R ... --persist DEST` makes the same service of a reverse
  tunnel to a standard sshd (`pod-agent-ssh-NAME.service`,
  `dev.pod-agent.ssh.NAME`, the crontab's lines, or the task
  `pod-agent-ssh-NAME`). It runs the words that the user typed but
  `--install NAME`, in the directory where they were typed, so that each
  flag and each relative path means what it meant, with no second list of
  ssh's flags to keep in step; after the verb come `-o BatchMode=yes`,
  `-o ForkAfterAuthentication=no`, `-o ControlPath=none` and
  `-o ExitOnForwardFailure=yes`, which win over the user's words and over
  ssh_config, as OpenSSH keeps the first value, then `--env-file` with
  `ssh-NAME.env`, and `--persist-forever` (T-391) unless the words hold it,
  so that an outage of the relay never ends the tunnel between two starts.
  The command line is resolved before anything is written,
  so that a service is never made of one that each start would refuse; a
  shell, a command, `-W`, `-f`, `-G`, `-O`, `--attach`, `--upgrade`,
  `--snippet`, no `--persist`, or no forward is refused (64). `podssh ssh
  --uninstall NAME` removes it.
- **No token in the output.** `relay pair` prints the label and the expiry.
  The operator's part, the connect token alone, goes to the new private
  file of `--operator-file`; the node's token and the stop token stay in
  the store.
- **The expiry, on each host of a pair** (T-591, GitHub #117). `relay pair`
  keeps its one line on stdout, which scripts read, and says on stderr the
  way past the expiry: in its last 24 h, `podssh relay pair NAME
  --operator-file NEW` makes the next pair, which the node takes at the
  expiry, and NEW goes to each operator. `relay status --pair-file FILE
  [NAME]` asks the relay for the pair in FILE, or for its operator's part,
  which the relay answers to the connect token, so an operator's host,
  which stores no pair, sees the node online or offline and the expiry;
  NAME is then the label shown (else FILE), and takes a label's form all
  the same (T-1123). In the last 24 h the expiry
  says how long is left (`expires in 5 h, at ...`), on both hosts. `--json`
  goes with `status NAME` and `--pair-file` too: one object, `schema`,
  `podssh`, `label`, `online`, `sessions`, `expires` (RFC 3339) and
  `seconds_left`. `--pair-file` with another subcommand is refused (64).
  `pair::status` takes the operator's part (`OperatorPart`), of a stored
  pair or of a file.
- **A connect token of one upgrade, on podssh's relay role** (T-226).
  `relay pair NAME --once` asks `POST /v1/pair?once=1`: the role's answer
  says `"once": true`, and its connect token takes the first operator's
  upgrade alone, then is refused, the status too, so that one session uses
  it (`PodUtils/podcrates:crates/pod-relay/src/pair/once.rs`), which resumes on the tokens
  of one leg that its node gives (T-615, below), and else has no resume. A
  relay that makes none (the default relay's contract has no such pair)
  gives a pair with no `once`, which is stopped, exit 69. `--once` with
  another subcommand, or with `--renew`, is refused (64).
- **A token for each leg, and a stop token that the node rotates, on
  podssh's relay role** (T-615; [reverse.md](reverse.md), "Tokens of one
  leg"). Where the node's socket heard the role's offer, each session that
  the end-to-end channel lets in above the layer gets the seed of its
  tokens of one leg in the node's verdict, and the node registers their
  digests at the role (`PodUtils/podcrates:crates/pod-e2e/src/legs.rs`). `operator`,
  `proxy node://`, `ssh node://`, `pipe`'s `node:` side and each command
  that rides them open each leg after the first with the session's next
  token, by `podssh_relay::reverse::legs::start`
  (`crates/podssh-relay/src/reverse/legs.rs`), from `crate::layered` and the
  race of `ssh node://`'s roads; a refused token is tried once more, then
  the next, and after eight refusals in a row the pair's token. With no
  seed (a relay of the contract, a node of before, `--plain`, `--no-e2e`),
  each leg takes the pair's token as before. The node rotates its stop
  token at its first socket that heard the role's offer and each day
  after (`crates/podssh-cli/src/node_rotate.rs`): `POST /v1/rotate/<name>`
  with the digest of the next one, the store's copy rewritten, then the
  new one's first use; its lines say each rotation, and its renewal takes
  the token now. A pair of `--pair-file` keeps its stop token, and the node
  says so once. The next pair that the node goes on with at an expiry is rotated and renewed so too (T-620).
- **A renewal of a pair** (T-592, GitHub #117). `relay pair
  --renew NAME` renews the pair stored under NAME at the relay that made
  it (`crates/podssh-cli/src/relay_renew.rs`): `POST /v1/renew/<name>` with
  the stop token, 72 h from then with the same tokens, so that each
  operator's file holds and the node goes on with no next pair; one line on
  stdout, `NAME: expires AT`, and the store keeps the new end. The default
  relay renews too (measured 2026-12-29). A relay that renews none (`404` or
  `405` at the path) is said so with the way of the next pair, exit 69; a
  refused stop token (403) is a pair that was stopped or ended, 77; an
  expired stored pair, 77; `--operator-file` and `--relay-host` with it,
  64. A node renews its own pair the same way at the start of its last
  24 h, then each hour until it took, and says each renewal
  (`crates/podssh-cli/src/node_expiry.rs`); where the relay renews none, it
  says the lines of T-395. An operator's file is never touched: past the
  end that it names, the operator asks its relay's status once
  (`renewed` of `crates/podssh-cli/src/pairs.rs`), takes the later end that
  podssh's role names, and refuses the part as expired (77) as before
  where the relay names none, refuses it, or is offline. `relay status`
  shows the end that the relay names, else the file's.
- **A standard sshd's session outlives a drop, through podssh's relay role**
  (T-173). `relay serve` serves `/v1/layer/HOST/PORT` beside the contract,
  and offers it in `/relays.json` as `forward.layer: true`: the role is the
  far end of the resumable layer for a target that speaks none, as a node is
  for its TARGET (`crates/podssh-relay/src/serve/layer.rs`). Each WebSocket
  is one link; the role dials the target once, after a new session's
  handshake, and keeps it while the client's link is lost, until a resume on
  a new link carries the session on or the layer's 10 minutes pass. The
  token, the upgrade and the policy are checked as on `/connect/`, with the
  same refusals; the layer's secret never crosses the role (each resume
  proves it) and the path names the target alone. The sessions hold 256 MiB
  of replay buffers at most, 4 MiB each, and one whose link is lost is kept
  10 minutes: `relay serve --resume-budget MIB` (4 to 16384, or 0 for none,
  which offers no road) and `--resume-deadline TIME` (1 minute to 72 h, a
  node's words) change them, and the first line says them
  (`crates/podssh-cli/src/relay_serve/resumes.rs`). A new session past the
  budget is refused in the layer's handshake, a `REFUSE` (busy) that says
  what holds the budget, before its client sent a byte of it. Where several
  processes serve one name, `--resume-host HOST[:PORT]` names this one in
  `/relays.json` (`forward.host`), and the client sends each link of a
  session there. `podssh proxy HOST PORT` and `podssh ssh` take the road
  where the first relay host offers it (T-173): with `PODSSH_RELAY_LAYER=yes`
  each reads that host's `/relays.json` at each run, and says each case;
  unset, each takes the offer that the host made within a day, kept in the
  cache (`PodUtils/podcrates:crates/pod-relay/src/forward_layer/kept.rs`), with no line
  where there is none, and reads it once, 1 s at most, for a relay that the
  user named whose offer is not kept (the default relay's comes with its
  pool's refresh), so that a silent first host costs its failover that
  second once a day; a kept offer whose host answers 404 for the layer's path
  is forgotten, with one line, and the contract's road carries the session;
  `no` takes the contract's road alone. Where the road is taken, each sends
  each link of the session to the process that the offer names, of its
  deployment, else to that host alone
  (`crates/podssh-cli/src/relay_layer.rs`), each loss and resume a line on
  stderr; OpenSSH's SIGHUP at its exit ends the whole session, so the role
  forgets it at once. The end of stdin is the layer's `END` where the role
  takes it (T-632, `crates/podssh-cli/src/relay_layer/half.rs`): the role
  half-closes its connection to the target, a target that reads to the end
  of its input still answers (`echo QUERY | podssh proxy HOST PORT`), and
  the target's end ends stdin too, so the session ends with the target, as
  before; with a role that takes no `END`, the end of stdin stops sending
  and keeps receiving until the target closes, as on the contract's road,
  as the layer's `CLOSE` would end the whole session and lose a reply on
  its way. `podssh ssh` runs the layer on a thread
  of its own beside SSH (`crates/podssh-cli/src/relay_layer/ssh.rs`), holds
  `-4` and `-6` on each link, and sends no SSH keepalive unless
  `ServerAliveInterval` is given; the copies, `run`, `each` and `job`, which
  log in as it does, take the road too, and `--no-resume` takes the
  contract's road. A host that offers none, that refused a new session for
  its budget, or whose first link fails as another host may not, takes the
  contract's road with one line; a refusal that the contract's road would
  get too ends the run with its code. `no` is the contract's road with no
  request more, and another word is refused (78). A role
  without a listener, behind a quick tunnel (`node --relay`), serves the
  same path.
- **One pair for each label.** A pair that has not expired is not replaced:
  a second pair would leave the first with no holder, for up to 72 hours.
  When a new pair cannot be stored, or its operator file cannot be written,
  it is stopped at once. A relay that cannot be reached keeps the stored
  copy at `revoke`: its stop token is the one way to stop the pair before
  it expires.
- **`relay` has no `--timeout`.** Each request has a bound: 30 s for the
  pairs, 10 s for `/health` and `/relays.json` and 30 s for a trace, and
  `status`, `info` and `trace` 120 s in all, so a script needs no
  `--timeout` (T-058's decision). `status` asks each host of
  `--relay-host`; `pair`, `info` and `trace` use the first, the control
  host.
- **Routes (T-089).** `node NAME [TARGET] ROUTE=TARGET...` offers each
  TARGET under its ROUTE, with one pair and one node: a route has the form
  of a pair's name, and a TARGET with no route is the one of an operator
  that names none. The operator names one as `NAME/ROUTE`: `podssh operator
  lab/web`, `podssh ssh node://user@lab/web`, `podssh ssh
  user@iroh:TICKET/web`. The route travels in the end-to-end channel, in
  the operator's encrypted proof of its key, so the relay never sees it,
  and `--no-e2e` offers none (64). With `--allow FILE`, a key reaches a
  route only when its line says so, after the key: `SHA256:... routes=web,db
  laptop`, or `routes=*` for each; a line with no `routes=` reaches the
  TARGET with no route alone, as before, and a list that is not one makes
  its line a bad one. A line of `routes=web,db` reaches those routes alone,
  not the TARGET with no route; `routes=*` reaches both, and two lines of
  one key give it what each gives (T-945). The node checks the route after the key, before it
  dials: a route that it does not have, and one that the key may not use,
  are refused with the same words, so that an operator learns no route
  that it may not use. With no allowlist, each operator with the pair's
  connect token may use each route. The known hosts keep a route's host key
  under `node://NAME/ROUTE`. `pipe`'s `node:` and `iroh:` addresses name no
  route.
- **A node dials TARGET first,** once, and exits 69 when it cannot; else
  each operator would get a `reject`. With routes, each TARGET is dialled
  once. It says `online` once the relay has
  its socket, and `online again` after a loss: an operator reaches it from
  that line on, not from the first (T-271). It runs until Ctrl-C or SIGTERM
  (exit 0). Its stdout stays empty.
- **A roost is `node --sshd`** (T-166): a node in front of a standard
  sshd, TARGET, or `127.0.0.1:22` when none is given, so that a normal
  server gets the resumable layer and, with `--iroh`, the iroh road. Before
  it goes online, it dials each TARGET and reads its first lines, which must
  hold SSH's version line (`SSH-2.0-`, or `SSH-1.99-`) within 10 s and 4 KiB;
  the lines before it, which RFC 4253 (section 4.2) lets a server send, are
  skipped, as on the direct road (T-702). Else it exits, and names TARGET
  and what came back: 78 for
  another service, 69 for no line or a close. The node's first line gives
  each version line. Each session's connection to sshd, made after the
  layer's handshake, is checked the same way: a session whose TARGET no
  longer answers as sshd ends at once with the reason. The check peeks and
  takes no byte, so the client reads sshd's line itself. `ssh node://NAME`
  keeps sshd's host key under `node://NAME`, the name that the user gives,
  as OpenSSH keeps a host's behind a `ProxyCommand`; not under the address
  of sshd behind the roost, which each roost shares (`127.0.0.1`).
- **A roost's sshd runs already** (T-590, GitHub #116): podssh brings
  none. When each address of a TARGET on the loopback refuses the dial, the
  roost exits 69 and, after the dial's words, says whether this host has an
  sshd: `sshd` on `PATH`, then in `/usr/sbin`, `/usr/local/sbin` and
  `/sbin` (on Windows, `System32\OpenSSH`). One found: "an sshd is
  installed at /usr/sbin/sshd, and nothing listens at 127.0.0.1:2222: start
  it, or give the port that it listens on". None: "no sshd is installed on
  this host (...); install one, as apt-get install -y openssh-server, and
  start it", from the first package manager on `PATH` (`apk`, `apt-get`,
  `dnf`, `yum`, `zypper`, `pacman`, `brew`, `pkg`), with `sudo` first where
  the user is not root, does not own the manager's file, and has `sudo` on
  `PATH`, else `(as root)`; Homebrew never takes `sudo`. The table is
  `crates/podssh-cli/src/install_hint.rs`, for T-481's tmux too. podssh
  names the command and runs none. A TARGET off the loopback, and a dial
  that timed out, keep the dial's words alone. `doctor`'s line `sshd` says
  the same before a roost starts.
- **`node --temporary KEY` is the far end of `ssh --upgrade`** (T-167),
  which starts it in its own SSH session on the server: a roost in front of
  the sshd of `SSH_CONNECTION` (on the loopback first, then at the server's
  address), or of TARGET; a pair made on the relay of `PODSSH_RELAY`, else
  the default, and kept in no file; a key for this run only; and the client
  key KEY alone let in. Its one line on stdout, `podssh-upgrade/1` and
  JSON, goes out once the relay takes the pair's sessions. It ends with
  its last session, or 10 minutes after its start with none, and stops its
  pair. With it, `--iroh`, `--pair-file`, `--plain`, `--no-e2e`, the flags
  of the node's key and a route are usage errors (64).
- **`node --plain`** carries each session's bytes as they are, with no
  resumable layer, for an operator that does not speak it (T-263): a lost
  link ends the session, as before T-153. The node's first line names its
  mode. The iroh road always runs the layer, so `--plain` with `--iroh` is
  refused (64).
- **`node --resume-deadline TIME`** keeps a session whose link is lost for
  TIME in place of 10 minutes (T-306), on each road: `90s`, `30m`, `8h` or
  `3d`, from 1 minute to 72 h, the longest life of a pair; a bad TIME, or
  one with `--plain` or `--temporary`, is refused (64). The node names the
  time to each operator in the layer's `GREETING`, and its first line says
  it. An operator waits as long; with `--resume-deadline` of its own
  (`ssh`, `operator`), at most that. A session kept longer holds its replay
  buffers longer; the node's bound of 64 MiB holds.
- **`node --spares N`** (T-650, GitHub #148; [reverse.md](reverse.md),
  "Sessions readied ahead") asks the pair's relay to keep up to N sessions,
  0 to 16, open and readied ahead for the node's operators, where the relay
  is podssh's role, whose `hello` offers it: a leg then takes one with no
  `open` and `ready` to wait for, so a run of short connections waits for
  none. Each spare is a session at rest on the node, drawn again each 15 to
  20 s; with `--plain --no-e2e` it is a connection to TARGET, which an sshd
  counts among those that have not logged in (`MaxStartups`). The node's
  line says once whether its relay keeps them. A number past 16, or the flag
  with `--iroh`, `--derp`, `--opentunnel`, `--quick-tunnel`, `--carrier`,
  `--temporary` or `PODSSH_PIPING`'s road, is refused (64); `--install`
  writes it into the service.
- **`node NAME udp:HOST:PORT` offers a UDP service** (T-168), on a host that
  allows UDP: the relay carries TCP only, so the datagrams leave from the
  node. Each session is one flow, a UDP socket from the node's host to
  HOST:PORT, with each datagram after its length (two bytes, big-endian) in
  the session's bytes; the flow ends with its session, or after 60 s with
  no datagram either way. Before it registers, the node opens a UDP socket
  to TARGET and closes it, with nothing sent: a host that refuses UDP (a
  sandbox's EPERM) exits 78, a name with no address 69. A UDP TARGET is the
  node's only one: a second TARGET, a route of UDP and `--iroh` are usage
  errors (64). The client is `pipe`'s `udp:node:NAME`; `operator` carries
  the same framing on stdin and stdout.
- **`node NAME TARGET --quick-tunnel` serves TARGET at
  `https://NAME.trycloudflare.com`** (T-300), a quick tunnel of
  Cloudflare's that podssh makes itself: no pair, no account and no
  `cloudflared`. The name is new each run, and the one line on stdout. The
  node asks `api.trycloudflare.com` for the tunnel (through `HTTPS_PROXY`
  when it is set), then races its roads to the edge's port 7844 (T-400),
  each 2 s after the one before or at once when it failed, and keeps the
  first that the edge registers: QUIC where no proxy is set and a probe of
  UDP (one QUIC packet) got its answer within 300 ms, as cloudflared does
  (T-301); HTTP/2 on TCP, directly or through a proxy that allows it; and,
  with the feature `warp` (T-374), HTTP/2 inside WARP's tunnel with the
  device of `warp://` (above), as a cage whose proxy allows port 443 alone
  reaches the edge so. `--warp` puts WARP's tunnel first (70 without the
  feature). Last comes HTTP/2 through the relay (T-1158), for a host whose egress is TCP 80 and 443 alone: a forward session to the edge's port 7844 with the relay hosts, token and failover of `ssh` (`PODSSH_RELAY`, or `RelayHost` of the settings file), whose relay must reach Cloudflare's addresses (a relay's direct road refuses them). The leg counts its bytes and its age: before the relay's caps of a session (60 MiB or 11 h 30 min on the default relay) the node makes a new connection under the other index of its pair, and ends the old one after its visitors' 90 s. The node exits 69 when no road reaches the edge. The
  API's refusal for now (429, or a 5xx) is asked again for up to 5 minutes,
  after its `Retry-After` or a growing wait (T-401); a wait past them ends
  the node with 75, and its line names the wait and its end; each text of
  the API and of the edge is shown on one line, with no control character.
  It registers its connection on the first stream; its line of the
  registration names the road and its race's time; each visitor's WebSocket is
  one link of the resumable layer. The name is public, so `--allow FILE` is
  needed: only an operator whose key is in FILE reaches TARGET, through
  the end-to-end channel. It keeps two connections to the edge, each to its own region first, so that one stays while the other is made again (T-414; rule 2's exception of Q62); on the edge's GOAWAY its visitors go on for up to 90 s while a new connection takes the new ones (T-402). A lost connection is made again with
  the same name, and Ctrl-C unregisters each. `--iroh`, `--plain`,
  `--no-e2e`, `--pair-file`, a route and a UDP TARGET are refused with it
  (64). The client is `podssh ssh cf://NAME.trycloudflare.com`, or `cp`,
  `each` and the other commands of a destination on that road: it tells the
  node apart by the layer's greeting (`cf://[user@]HOST`, above). The node
  prints its key as it starts, for the client's `--node-key`.
- **`node NAME [TARGET] --quick-tunnel --relay` is its owner's relay too,
  with no listener** (T-428): behind its quick tunnel it serves the relay
  role of `relay serve` (T-169, T-427), each request of the edge a pipe in
  the process. The paths of the relay (`/health`, `/v1/mint`,
  `/connect/HOST/PORT`, `/relays.json`, `/trace`, `/llms-full.txt` and each
  path under `/v1/`) go to the role, over HTTP/2 and over QUIC, where a
  request that is no visitor's WebSocket got 404; the request goes to it as
  cloudflared sends one to an origin, and its answer back as cloudflared's.
  The line on stdout is the relay host: `--relay-host
  https://NAME.trycloudflare.com` reaches the relay as any other does. With
  no TARGET the node is the relay alone, and each path is the role's, whose
  404 answers the others. It mints, and makes pairs, for the keys of
  `--allow` by default, each by its signature of the role's challenge
  (T-448), and a signed request must name the tunnel, which stands for the
  name that a TLS asks for; `--mint keys:FILE`, `net`, `net,keys:FILE`,
  `anyone` and `nobody` are `relay serve`'s words, and `--mint net` mints
  for the members of the node's net as its policy lets them reach
  `relay:NAME`, the node's name in the net, or `relay:*` (T-455; a net that
  this host does not hold, or that ended, stops the start, 78). `--pairs
  FILE`, `--allow-private` and `--routes RANGES` (T-635) are `relay
  serve`'s too, and its keepalive is the default, an empty frame each 25 s.
  The role's events are lines on stderr, and Ctrl-C or SIGTERM
  closes each socket of its reverse road with `1012` before the tunnel
  unregisters. `--mint`, `--pairs` and `--allow-private` without `--relay`,
  `--routes` without `--relay` or `--exit`, `--routes` beside
  `--allow-private`, and `--relay` without `--quick-tunnel`, are usage
  errors (64); a list of
  `--mint keys:FILE` that cannot be read stops the start (78). The role
  dials each target from this host, as `relay serve` does: through the
  host's `HTTPS_PROXY` when one is set, by each checked address, or by the
  name with `--allow-private`; a proxy's refusal is its `502` with the
  proxy's status (T-457, [relay.md](relay.md), "The relay role's way out").
- **The exit codes follow the faults of E24**
  (`crates/podssh-cli/src/exitmap.rs`): 69 for a relay or TARGET out of
  reach, a stopped pair, or a pair that another node serves; 77 for a
  refused or expired pair, a node key that differs from its pin or from
  `--node-key`, and an operator key that the node's allowlist refuses; 78
  for no stored pair, a node that cannot connect as it is set up, or a
  roost whose TARGET is another service; 70 for
  a fault of the node that the relay closed (`1003`, `1009`), or a failure
  of the end-to-end channel; 75 for a quick tunnel's API that refuses for
  now past 5 minutes.
- **Each session runs the end-to-end channel** (T-088): Noise XX above the
  resumable layer, on both roads, in which each end proves its key
  (T-087). The node's key is `node-NAME.key` in the cache, or the file of
  `--key`; `--ephemeral-key` keeps none. The node says its fingerprint as it
  starts, and `--allow FILE` lets in only the operator keys of FILE, read
  again for each session. Each place that takes a key (`--allow`,
  `relay serve --mint keys:FILE`, `--grant-to`, `--temporary`, `--node-key`)
  reads one grammar (T-938): the line that `podssh keygen -y` prints
  (`ssh-ed25519 BASE64`, then a comment), 64 hex digits, base32, or a
  fingerprint `SHA256:...` where a name of a key is enough; a refusal names
  these forms. `--grant-to FILE` refuses a file of 64 hex digits alone (78):
  that is podssh's private key file, and its `keygen -y` line is the key to
  give. A client's key is `client.key`, or the file of
  `--client-key`. The operator pins the node's key at its first sight in
  `known-nodes`, and refuses a changed key with both fingerprints; `--node-key
  KEY` names the key instead, and reads and writes no pin. `--no-e2e`,
  given at both ends, carries the bytes with no channel. A conflict of these
  flags (`--key` with `--iroh-key`, `--node-key` with `--no-e2e`) is a usage
  error (64), before anything is read.
- **A grant used once** (T-226, GitHub #35; [reverse.md](reverse.md),
  "Grants used once") lets one operator's key in, once, also a key that no
  `--allow` names: an OpenSSH user certificate of that key, signed by the
  node's key or by a key of `--allow` (or a member of the net) for what it
  may reach itself, with the principal `node:SHA256:...` (and `/ROUTE`), a
  window and the critical option `once@podssh`. `podssh node NAME
  --grant-to KEY` prints one on stdout and serves nothing: the node's key
  signs it, read and never made, for KEY (`ssh-ed25519 BASE64`, 64 hex
  digits, or a file of one line), `--grant-route ROUTE` (or `+exit`, the
  node's exit, T-721, "The exit of the net") and `--grant-for
  TIME` (1 minute to 30 days, 1 h by default); `ssh-keygen -s` of OpenSSH
  makes one with an issuer's key. The operator gives it with `--grant FILE`
  on `operator`, `proxy node://`, `ssh node://` and `pipe`'s `node:` side:
  the channel carries it, encrypted, to the node whose key it checked, for
  the run's first session alone. A URL in place of FILE, or `--no-e2e`
  beside it, is a usage error (64), and a file that is no Ed25519
  certificate 78. The node checks the grant before it dials, records it in
  `grants-NAME` of the cache, synced, then lets the session in; a second
  use, another key, another node or route, a window that is not now, an
  unknown critical option and a revoked serial (`--revoked FILE`) are
  refused, and the operator exits 77, the reasons in the node's log. A node
  with no `--allow` and no net says, as it starts, that the pair's token
  alone is its door.
- **A bearer in a grant's place** (T-834, GitHub #317; [design.md](design.md),
  section 5, "A bearer in `OPEN`") lets in a key that no `--allow` names,
  with no certificate: `--bearer SIGNER` on the same commands as `--grant`.
  SIGNER is a podssh key file (read as `client.key` is read, never made),
  `agent` (the first Ed25519 key of the SSH agent at `SSH_AUTH_SOCK`; on
  Windows also OpenSSH's pipe, then Pageant) or `agent:SHA256:...` (that key
  of the agent). The client checks it before anything connects: a URL,
  `--grant` or `--no-e2e` beside it is 64; a key file that cannot be read,
  no agent, or no such Ed25519 key in it is 78. Once the channel checked the
  node's key, the client mints the bearer for that channel alone
  (`pod-relay`'s `grant::bearer`, 221 bytes): SIGNER's key, this client's
  operator key, `iat` now and `exp` 30 s later, a fresh nonce, and a `jti`
  that is HMAC-SHA-256 of the nonce under the channel's binding (the Noise
  handshake hash, `pod-e2e`'s `Binding`), signed by SIGNER. It rides where
  a grant rides, in the operator's proof, for the run's first session
  alone; an agent that does not sign within 20 s is said, and the channel
  then carries none. The node's door for grants tells it apart by its first
  bytes and checks it before it dials (`Bearers::verify`): its form, the
  operator key that the channel proved, a signer that may grant what was
  asked (the node's key, a key of `--allow` or a member of the net, for what
  that key may reach itself, the exit's issuers for an exit's target), the
  signature, a life of at most 30 s with 10 s of skew, the binding of this
  channel, and a `jti` not seen before, kept in memory for its life. A
  refusal is 77 at the operator, and the node's line names the check
  (`a bearer refused (binding): ...`); a bearer let in is named on the
  node's line with its signer.
- **`podssh node NAME --ask`** (T-638, GitHub #136; [reverse.md](reverse.md),
  "A person at the node") asks a person at the node's terminal of each
  operator key that the door (`--allow`, the net) or a grant lets through, on
  each road: the question on stderr names the key's fingerprint, its name in
  the net, what it asks and whether a grant brought it, and `y` or `n` comes
  on stdin, 100 s at most, no answer a no. A key that the door refuses raises
  no question. One question for each key at a time, which each session of the
  key waits for; a yes lets the key in while one of its sessions is open and
  120 s after its last; a no stands 15 s, before the door, so that it spends
  no grant. The operator hears only that its key is not let in (77); the
  node's line of each session says by what it came in. stdin and stderr must
  each be a terminal (else 78); `--detach`, `--install`, `--uninstall`,
  `--temporary`, `--no-e2e` and `--carrier stdio` are refused with it (64).
  An operator waits 130 s for a node's verdict, one of before 30 s.
- **`--pair-file FILE`** uses a pair of the store's form, which must be a
  regular file of the user that nobody else can read, as ssh reads a key.
  The store is not used. For `operator` and `ssh node://NAME`, the operator's
  file of `relay pair --operator-file` will do.
- **`operator` is a byte pipe**, as `proxy` is: stdout carries the node's
  bytes and nothing else, and it exits 0 only when the node took the
  session. Its codes are those of `node`. `ssh node://NAME` runs the SSH
  client over the same leg, and keeps the codes of OpenSSH (255).
- **`proxy node://NAME[/ROUTE]` is `operator NAME[/ROUTE]`** (T-587, GitHub
  #113): one function carries both, with the pair stored under NAME or that
  of `--pair-file`, the channel's `--client-key`, `--node-key` and
  `--no-e2e`, `--resume-deadline`, `--no-resume`, and the same codes, so that a
  ProxyCommand names a node in the form that `ssh` and `cp` take: `ssh -o
  ProxyCommand='podssh proxy node://lab' user@lab`. The node's TARGET or
  route names the service, so a PORT is refused (64), as `cf://HOST` takes
  none; so are `--relay-host` and `--relay-failover`, as the pair names its
  relay, and `--forwarder`, `--shadowsocks`, `--via`, `--vless`,
  `--wstunnel`, `--exit` and `--idle-warn`, each a road in the relay's place
  or a word of its forward road. `--relay-addr` and `--ca-file` reach the
  pair's relay. A flag of a node beside another target is refused (64). A
  word that starts with `node:` and is no `node://NAME` (`node:lab`, as
  `pipe` writes a node) is refused with the three forms of a node's
  ProxyCommand: `proxy node://NAME`, `operator NAME` and `pipe - node:NAME`;
  `node:22`, one word, stays the host `node` and its port.
- **`--ConnectTimeout SECONDS` of `operator` and `proxy`** (T-589, GitHub
  #115), `ssh`'s flag, its meaning taken to a pipe: one bound, 1 to 86400 s,
  on the time from the start to the session's open, never on the bytes after
  it. For `proxy`, the relay's answer (each host's dial, TLS, the upgrade,
  the relay's dial of the target) or that of the road in its place; for
  `operator` and `node://`, the relay's answer, the node's `ready`, its first
  bytes, and the handshakes of the layer and of the channel. Each step keeps
  its own limit too, and the first limit to pass ends the wait. A watch on a
  thread of its own ends the run past the bound: one line names the step
  that waited (`no relay host answered within 25 s (--ConnectTimeout)`), and
  the exit is 69; a session that opened is never cut, as the road says its
  open first. 0 is refused (64), and so is `-o ConnectTimeout=N`, as these
  verbs take no `-o`; with none, each wait is as before.
- **`--timeout DURATION` and `PODSSH_TIMEOUT` are other names of that
  bound** (T-613, the operator's ruling Q90), on `operator`, `proxy` and
  `pipe`'s remote sides: the time to the session's open, never the bytes
  after it. They take the duration of the other commands' `--timeout`
  (`30s`, `2m`, `1h`, `500ms`), in whole seconds rounded up; the flag takes
  a day at most, as `--ConnectTimeout` does (64 past it, and for 0, `2d` or
  a typo, also beside `--ConnectTimeout`), and the variable, which bounds
  whole runs of other commands, counts a longer value as a day (78 for a bad one).
  `--ConnectTimeout` wins over `--timeout`, and either over the variable;
  the line past the bound names the one that set it (`within 25 s
  (--timeout)`). None of them is ever required, with no terminal either.
- **`--no-resume`** (T-612, the operator's ruling Q90) of `operator`,
  `proxy node://NAME`, `pipe`'s `node:`, `udp:node:` and `iroh:` sides, and
  of `ssh`, `cp`, `mv`, `scp` and `sftp` to a node: a session that ends with
  its link. The client names `once.v1` in the layer's `OPEN`; a node that
  knows the ask names it in its `GREETING`, and with both names it forgets
  the session and shuts its connection to TARGET as the link ends, whatever
  the end, so that its budget of replay buffers holds nothing of it. The
  client carries the session on its first link alone: no resume, no move
  before the relay's limits and no spare link, so a lost link, or the
  relay's limits, end the session, as on a node of `--plain`; a line says
  so, and the exit is that of the leg's end. A node of an earlier podssh
  ignores the name, as each name that it does not know, and keeps the
  session for its deadline; a line says so too, and the client still does
  not resume. `ssh` and the copies refuse the flag with a destination that
  is no node (64), and so does a `pipe` with no side of a node.
- **A node starts with the roads that answer** (T-1377). `node` and
  `serve NAME` start their roads together: the pair's, `--derp`, `--iroh`,
  and serve's tunnel. The line `starting ...` comes first, and names the
  roads that the node tries. The first road that stands readies the node,
  and only then the line `serving ...` comes: a client can reach the node
  from there on, and a start that no road carries never says it. One line
  `ready:` then names each road, `online`, `connecting` or `ended`, with a
  reason for each that is down. A script waits for `serving`, for `ready:`
  or for a line `online ...`. A node of its pair's road alone says `serving`
  as it starts, before its line `online`, and waits for that road for as
  long as it runs.
  Online means that the relay registered the node. The door is the same on
  each road, whenever it comes up: it is read at each login.
- **A road that is down is tried again** by itself, first after 1 to 2 s,
  then twice as long each time, to 150 to 300 s, with a new draw for each
  road and round. While no road stands, it waits 45 s at most. A failed
  login at a DERP server waits 150 s at least. The pair's road keeps its own
  pace, 45 s at most, but for a relay that refuses it for load (429, or 503
  for a minute): that one is left alone for 60 to 120 s, or until a reload
  gives the road another pair. One keeper holds the sessions of all, so a
  session goes on over a road that came up later. A road gives one line at
  its first failure or its loss (`derp lost: ...`) and its own line `online
  ...` when it stands. Its tries say nothing; `last_failure` of `podssh
  status` has the last reason, also once the road stands again.
- **A node ends at its start** only when the first attempt of each road
  failed: `no road came online`, with each reason, and 69, also when the
  pair was refused, so that a supervisor tries the other roads again. A
  first attempt is 30 s for the pair, one sweep of the list for DERP, and
  one round of its relays for iroh. For the tunnel it is the request to the
  API, then 25 s for the edge. A temporary refusal of the API for a tunnel
  alone gives 75. In `v1.1.0-beta.5`, `serve NAME` with a pair and
  `--tunnel-token-file` waited for its pair's relay for ever at such a
  start; it needs a supervisor now, as each other node of several roads
  does. A flag that cannot be used gives 64. A setting that the iroh road
  cannot use gives 78: a CA file that does not read, or a proxy that no
  relay of its list goes with. After the first registration the node stays,
  also when it loses all of its roads; so does a node that an upgrade in
  place started. A pair that was stopped, expired or refused ends its own
  road, with one line. A pair that another node holds (`409`) is tried
  again.
- **Three ends of a start have another exit code** than in
  `v1.1.0-beta.5`, each 69 now, for a supervisor or a unit file that reads
  75 or 78. A proxy whose name does not resolve, on the iroh road: 78 before.
  A tunnel that the API refuses for now, beside another road: 75 before
  (still 75 for a tunnel alone). A tunnel of `serve` that never reached the
  edge, or that the edge refused beside a pair that was refused too: 0
  before.
- **The last fallbacks** (transit and croc) start once the pair and DERP had
  their first attempt. They have 30 s for a session, which readies the node.
  Neither is in the line `ready:` or in `podssh status` as a road that is
  down. **A final refusal of the edge** ends the tunnel's road. With that
  road alone serve exits 0, and a new start reads the token's file again. A
  `Retry-After` of the API is kept whole; a wait that the edge asks for is
  kept to 5 minutes.
- **The iroh road's relays.** The node takes the first relay of the list that
  answers `/ping` and takes the upgrade. One that refuses the upgrade (401,
  403, 404, or the version) is passed over. One whose upgrade did not tell
  is dialed after those, the fastest ping first. Then the relays with no
  `/ping` are tried in one endpoint. The first round says each relay that it
  passes over. A fallback that the proxy setting rules out is said with
  `node -v` alone.
- **`node --iroh` needs no pair** (T-163, a build with the feature
  `iroh`). Its key is the node's key of each road (`--iroh-key` and
  `--iroh-ephemeral` are `--key` and `--ephemeral-key` by their earlier
  names). The node prints its key's fingerprint and its ticket on stderr. A
  client's key gets in only from the file of `--allow` (or `--iroh-allow`);
  with no such file, none does. `ssh iroh:TICKET` dials the ticket with this
  user's key (`client.key`, or `--client-key`), prints its fingerprint when
  it is new and when a node refuses it, and records the host key under
  `iroh:` and the node's key in hex. `--iroh-relay` with no `--iroh`, and
  the flags of the channel with a destination that is no podssh end, are
  usage errors (64); in a build without the feature, `--iroh` and an iroh
  destination exit 70 and name the feature.
- **`node --iroh` with a pair serves both roads** (T-164), with one keeper,
  and `ssh node://NAME --iroh-ticket TICKET` races them: the iroh road
  first, the pair's road after 250 ms or when the iroh road fails, the first
  far end that speaks wins, again at each resume. `--iroh-ticket` with
  another destination is a usage error (64).
- **`node --derp` serves the DERP road** (T-379), in each build: DERP over a
  WebSocket through `HTTPS_PROXY` to Tailscale's servers for tailcat, then
  to Tailscale's main fleet unless `PODSSH_DERP_MAIN=no` (T-534, Q74), or to
  those of `--derp-server` or `PODSSH_DERP_SERVER`, under the resumable
  layer ([design.md](design.md), section 8). The home is the first server
  whose `/derp/probe` answers and whose handshake takes the node's key (a
  server that closes after the client's info sends it to the next); the
  node's line names the home's fleet; the node's key there is derived from its
  identity, so the ticket (`derp:...`, on stderr) stays while the home does.
  After 3 failed connections in a row to its home, the node calls the next
  server of its list home that takes one, and prints the new ticket. It keeps
  serving there while it tests its first home. When that server answers
  again the node reports that it returned and prints its ticket. A DERP
  server lets any key send, so `--derp` needs the end-to-end channel and a
  door for it: `--no-e2e`, `--plain` and a `udp:` TARGET are refused (64),
  and so is `--derp` with `--quick-tunnel` or `--temporary`. With a pair,
  and with `--iroh`, the node serves each road with one keeper.
- **The DERP road's door** (T-452) is `--allow`, or, where the node's key,
  as it is already kept, is a member of the net held here and in force, the
  net's members alone, as its policy lets (`podssh net`): the first line
  then ends `with no --allow, the members of the net NAME are its door`, no
  line of an allowlist follows, and the admission of each road of the node
  takes the members alone, so that a node that leaves its net, or whose
  document goes, lets nobody in rather than each key
  (`crates/podssh-cli/src/net/admit.rs`, `members_only`). A node with
  neither is refused before its key is made (64), with the net's reason: no
  key made, `PODSSH_NET=no`, no net held, a net that does not name the key,
  or one that ended.
- **A node with no pair serves the DERP road unasked** (the operator's
  ruling Q50, [decisions.md](decisions.md)): with no pair stored under NAME
  (or an expired one), a door (an allowlist, or a net that names its key),
  and no `--iroh`, `--plain` or `--pair-file`, its first line says so.
  `PODSSH_DERP=no` turns that off, and the node refuses as before (78).
- **`ssh derp:TICKET`** uses `--derp-server`, else `PODSSH_DERP_SERVER`,
  else the fleet. It asks the ticket server first if listed, alongside the
  last winner if known. The others start after 1.5 s or sooner on a miss,
  then at 350 ms intervals. This client's key on
  the servers is new for each run; the node lets in the key that the
  end-to-end channel proves (`client.key`, or `--client-key`), so
  `--no-e2e` is refused (64). The host key is recorded under `derp:` and
  the node's key in hex. A `NOT_HERE` rules out just that server. The
  node may have moved. Up to 12 servers get overlapping waits. An offline
  node usually takes 11 to 12 s on the default fleet (exit 255). The limit
  is 15 s or a shorter `ConnectTimeout`. `-v` names each miss and its cause.
- **`ssh node://NAME --derp-ticket TICKET`** races the DERP road third:
  after the iroh road of `--iroh-ticket` and the pair's road, 250 ms after
  the one before it, or at once when the roads before it failed. The two
  tickets must name one node (64). The ticket is kept under NAME
  (`derp-NAME.ticket` in the cache), and a later `ssh node://NAME` that
  gives none dials it only once the roads before it failed, or alone when
  no pair is stored: the fallback of Q50, which `PODSSH_DERP=no` turns off.
  `--derp-ticket` with another destination, and `--derp-server` with a
  destination that is no node, are usage errors (64). The same search and time
  limit apply even when the home server reports `NOT_HERE`.
- **`node --opentunnel` serves the OpenTunnel road** (T-531, drafted
  2026-11-03), in each build: a blind TLS tunnel of `opentunnel.xyz` with
  no account, or of the service of `PODSSH_OPENTUNNEL`
  ([carriers.md](carriers.md), the reverse road, item 6). The node makes one
  tunnel and keeps it, its token and its key in a private file of the cache
  (`opentunnel-HOST-NAME.json`) before the service orders its certificate,
  so that each start keeps its name and binds no new CSR; its key and its
  CSR are made as the ACME client makes them. Its name, `ROUTE.ID.DOMAIN`,
  a route of 26 random letters under the tunnel, is its line `name`, with
  the command of a client; its bridge is a WebSocket through `HTTPS_PROXY`,
  again after each loss, and TLS ends at the node. Anyone may connect to a
  tunnel's name, so the road needs the end-to-end channel and a door, as
  the DERP road does: `--allow`, or the net's members; `--plain`,
  `--no-e2e`, `--exit`, a `udp:` TARGET, `--derp` and `--iroh` beside it are
  refused (64), and with no door it is refused before any tunnel is made.
  With a pair, the node serves the pair's road beside it with one keeper.
- **A node with no other road serves it unasked** (the operator's ruling
  Q76, [decisions.md](decisions.md)): no pair stored under NAME (or an
  expired one), a door, and the DERP road turned off (`PODSSH_DERP=no`); its
  first line says so. `PODSSH_OPENTUNNEL=no` turns the road off; another
  word there is 78. A node whose DERP servers do not answer names
  `--opentunnel` in its refusal (69).
- **`ssh node://NAME --opentunnel-name HOST`** races the OpenTunnel road
  250 ms after the DERP road: TCP to HOST on port 443 through `HTTPS_PROXY`,
  then TLS by HOST, checked with the host's trust for a name of
  `opentunnel.xyz` and with `--ca-file`'s for another service's, with no
  WebSocket upgrade. The name is kept under NAME (`opentunnel-NAME.name` in
  the cache), and a later run that gives none dials it only once each road
  before it failed (Q76). The node's key is the pins' of NAME, or
  `--node-key`; `--no-e2e` with the flag is 64, and the flag with another
  destination too.
- **`node --pinggy` serves the Pinggy road** (T-548, 2026-11-09), in each
  build, a last fallback of the operator's ruling Q78: a TLS tunnel of
  Pinggy's free tier with no account, or of the server of `PODSSH_PINGGY`
  (`HOST[:PORT]`). The node's leg is SSH to Pinggy's server on port 443
  (`pod-services`' `pinggy`, endpoint `ssh`), through `HTTPS_PROXY`, as user
  `tls`, with one remote forward of port 0: raw SSH first, and where that
  fails before SSH's version line (a proxy that passes TLS alone), SSH
  inside TLS that the trust of `--ca-file`, `SSL_CERT_FILE` or podssh's
  roots verifies, as for a relay host; a line says which way carries. The
  tunnel's name comes from Pinggy's `GET /urls` at port 4300 of its end, or
  from the session's text, and is its line `name NAME pin SHA256:...`, with
  a client's `--pinggy-name NAME#PIN`, kept under NAME (`pinggy-NAME.name`).
  Pinggy routes each visitor's TLS by SNI and never ends it: TLS ends at the
  node with a certificate of its own key, which no CA signs, as a free
  tunnel's name changes each hour. The node keeps that key in a private
  file beside its own key (`KEY.pinggy-tls.pem`), so the pin stays across
  its names and its starts; with `--ephemeral-key`, or a file that cannot be
  used, the key is for the run, and the line says so. Pinggy's host key is
  pinned where `pod-services` names it (the fact `host-key-sha256`), else
  taken and said. A free tunnel ends at 60 minutes: the node opens the next,
  under a new name, and says it. In a build with the iroh road, the node
  puts each tunnel's address (`NAME#PIN`) in its record of pkarr (T-445),
  at n0's server or the one of `PODSSH_IROH_PKARR`, in the place of the last
  (T-548's step 3, 2026-11-10). Each visitor's end has a line, with why it
  ended and its bytes each way; `PODSSH_PINGGY_TRACE=1` adds one each 5 s
  while it lives, and one for each link of a client with `-v`. The door and the refused flags are the
  OpenTunnel road's, and `--opentunnel` beside it is 64. A node with no
  pair, a door, `PODSSH_DERP=no` and the OpenTunnel road off, or with no
  service reached, serves it unasked; its lines name the third party.
  `PODSSH_PINGGY=no` turns the road off, and so does `PODSSH_LAST_RESORT=no`,
  the one switch of each last fallback of Q78.
- **`ssh node://NAME --pinggy-name HOST#PIN`** races the Pinggy road 250 ms
  after the road before it. With none given, the address of the node's
  record of pkarr, where the net names NAME by its key and the record is
  asked, else the one kept under NAME, is dialled last, once each road
  before it failed; the record is signed by the node's key, so its pin is
  the node's word, and `-v` says where the address came from (2026-11-10). HOST is the tunnel's name and PIN the
  SHA-256 of the node's TLS key (`SHA256:` and base64, the node's line
  says both); a name with no pin is 64, and a kept name with none is not
  raced. Each link is TCP to HOST on port 443 through `HTTPS_PROXY`, then
  TLS by HOST with no upgrade, which takes only a certificate of the pinned
  key, and refuses another with the key it showed (a stranger at the name,
  or a proxy that ends TLS). The end-to-end channel then checks the node's
  own key, by the pins of NAME or `--node-key`. A line says before the first
  link that Pinggy, a third party that nobody vouches for, carries the
  session. `--no-e2e` with the flag is 64, and the flag with another
  destination too. `podssh ping node://NAME` measures it only when named.
- **`node --serveo` serves the Serveo road** (T-549, 2026-11-10), in each
  build, a last fallback of the operator's ruling Q78: a private alias at
  Serveo with no account, at the server of `pod-services`' `serveo`, or of
  `PODSSH_SERVEO` (`HOST[:PORT]`); where `pod-services` names none, only the
  variable gives the road a server, and `--serveo` without it is 64. The
  node's leg is raw SSH on port 443, then 22, through `HTTPS_PROXY`, as user
  `anonymous`, with one remote forward of its alias on port 22, as `ssh -R
  ALIAS:22:localhost:22 serveo.net` asks it (Serveo documents no SSH inside
  TLS). The alias is `p` and the hex of the first 20 bytes of SHA-256 over
  `podssh serveo alias v1`, a NUL, the node key's fingerprint and the place
  in a series of four (`crates/podssh-relay/src/serveo/alias.rs`), so a
  client that holds the key computes it; where another tunnel holds it, as
  Serveo holds a lost tunnel's a while, the node takes the next, and its line
  `alias ALIAS of its key ...` says the one it holds. Each client's channel
  carries the resumable layer with no TLS of the node's: SSH keeps the
  bytes from the network, the end-to-end channel from Serveo. The host key
  is pinned where `pod-services` names it (the fact `host-key-sha256`),
  else taken and said. The tunnel is opened again after each end, with the
  first alias first. The door and the refused flags are the Pinggy road's,
  and `--pinggy` or `--ssh-j` beside it is 64. A node that would serve the
  Pinggy road unasked serves this one unasked after it reached no server, or
  in its place where `PODSSH_PINGGY=no`, before the ssh-j road and the
  roads after it. `PODSSH_SERVEO=no` turns the road off, and so does
  `PODSSH_LAST_RESORT=no`.
- **`ssh node://NAME` races the Serveo road** last but the ssh-j road, once
  each road before it failed, where the road has a server and a key of the node is
  known: `--node-key`, else the key that the net names for NAME, else the
  pins of NAME. Each link is raw SSH to the server, then a `direct-tcpip`
  channel to the alias, as `ssh -J` jumps, the aliases of the series in
  their order; nothing is given or kept. The end-to-end channel checks the
  node's key, so a stranger at the alias is refused; `--no-e2e` leaves the
  road out. A line says before the first link that Serveo, a third party
  that nobody vouches for, carries the session; `-v` says which alias.
  `podssh ping node://NAME` never measures it.
- **`node --ssh-j` serves the ssh-j road** (T-570, 2026-11-10), a last
  fallback of Q78, after the Pinggy road and Serveo's, before the
  localhost.run, localtunnel and bore roads: `ssh-j.com`, a
  public SSH jump and forwarding server with no account on port 22, where
  `pod-services` names it (the service `ssh-j`, endpoint `ssh`, asked of
  podcrates), or the server of `PODSSH_SSH_J` (`HOST[:PORT]`); with neither,
  `--ssh-j` is 78. The node's leg is SSH to the server, directly or through
  `HTTPS_PROXY`'s CONNECT, as a user that its key gives (`podssh-` and 16
  hex digits of SHA-256 over a label of the road and the key's
  fingerprint), with one remote forward of a name that the key gives too
  (`n` and 16 more), on port 22, as `ssh -R NAME:22:...` asks it there; its
  line `ssh-j name USER@NAME` gives a client's command (`--node-key`). The
  server ends that SSH and sees the layer's bytes, which the end-to-end
  channel keeps; its host key is pinned where `pod-services` names it
  (`host-key-sha256`), else taken and said. A leg that ends is opened again
  with a wait that doubles from 1 s to 60 s, under the same name. The road
  is served alone: a pair is not served beside it, and a line says so. The
  door and the refused flags are the Pinggy road's, and `--opentunnel`,
  `--pinggy` or `--serveo` beside it is 64. A node that would serve the
  OpenTunnel road, the Pinggy road or Serveo's unasked serves this one when
  none of them reached a service, or when each is off. `PODSSH_SSH_J=no` or `PODSSH_LAST_RESORT=no` turns
  it off.
- **`ssh node://NAME` races the ssh-j road** last, after the Serveo road
  and before the localhost.run, localtunnel and bore roads, once each road before it failed, where the road has a server and podssh holds the node's
  key (`--node-key`, else the net's key of NAME, else the pins of NAME), from
  which it derives the node's name. Each link is SSH to the server on port
  22, directly or through `HTTPS_PROXY`'s CONNECT, else through the
  forwarders that the binary names (Q56; `PODSSH_FORWARDER_FALLBACK=no`
  keeps them out), then a `direct-tcpip` channel to the name, as `ssh -J`
  takes it, under the layer and the end-to-end channel. A line says before
  the first link that the server, a third party that nobody vouches for,
  carries the session. Never with `--no-e2e`, and never in `podssh ping`.
- **`node --localhost-run` serves the localhost.run road** (T-565, partial;
  merged 2026-11-10), a last fallback of Q78, after the ssh-j road: a
  tunnel of HTTP made by `ssh -R` with no account, at localhost.run where
  `pod-services` names it (the service `localhost-run`, endpoint `ssh`,
  asked of podcrates), or at the server of `PODSSH_LOCALHOST_RUN`
  (`HOST[:PORT]`); with neither, `--localhost-run` is 78. The node's leg is
  SSH to the server on port 22, directly or through `HTTPS_PROXY`'s CONNECT,
  as the user `nokey`, with the remote forward `localhost:80`, as `ssh -R
  80:localhost:PORT nokey@localhost.run` asks it; the server's line that
  says `tunneled` names the tunnel's HTTPS name, which the node says in its
  line `tunnel https://NAME` with a client's command, keeps under NAME in
  the cache and puts in its record (the key `tunnel` of `_podssh`). Each
  visitor's channel is plain HTTP that the service's edge sends down after
  it ended TLS: a WebSocket at `/` is a link of the layer under the
  end-to-end channel, a path of the relay role goes to the role with
  `--relay` (as behind a quick tunnel, T-428; TARGET may then be left out),
  and each other request gets 404. A new name of the tunnel is said and put
  in the cache and the record; a tunnel that ends is opened again with a
  wait that doubles from 1 s to 60 s. The road is served alone. The door is
  the Pinggy road's; `--plain`, `--no-e2e`, `--exit`, a `udp:` TARGET and
  each other road's flag are 64. A node that would serve the ssh-j road
  unasked serves this one when it reached no service, or when it is off.
  `PODSSH_LOCALHOST_RUN=no` or `PODSSH_LAST_RESORT=no` turns it off.
- **`ssh node://NAME --tunnel-url https://HOST` races the localhost.run
  road** 250 ms after the road before it; with no URL, the name kept under
  NAME or the one of the node's record, last, after the ssh-j road.
  Each link is a WebSocket at `/` of HOST on port 443 through
  `HTTPS_PROXY`, whose TLS the host's trust verifies, under the layer and
  the end-to-end channel, as the quick tunnel of a record is taken. A line
  says before the first link that localhost.run, a third party that nobody
  vouches for, carries the session. Never with `--no-e2e` (64 with the
  URL); `podssh ping` measures it only with the URL.
- **`node --sandhole` serves the same road at Sandhole's public server**
  (T-743), after the localhost.run road: `demo.sandhole.com.br` where
  `pod-services` names it (the service `sandhole`, endpoints `ssh-443` and
  `ssh`, facts `host-key-sha256` and `tunnel-zone`), or the server of
  `PODSSH_SANDHOLE`. The leg is raw SSH on port 443, then 22, as the user
  `tunnel`; the server lets any key in but asks for one, so the login of
  the module ends with a key made for that login alone, never the node's.
  The server's line `Starting HTTPS on https://NAME.demo.sandhole.com.br`
  names a random name under its own, new at each connection: so the word
  says that its tunnels are names under its server, and only the server's
  own name is passed over. A node with no other road serves it unasked
  after localhost.run's; a client takes the word whose `tunnel-zone` holds
  the name, for its switch and its line. `PODSSH_SANDHOLE=no` or
  `PODSSH_LAST_RESORT=no` turns it off.
- **`node --srv-us` serves the same road at srv.us** (T-566), after
  Sandhole's: `srv.us` where `pod-services` names it (the service `srv-us`),
  or the server of `PODSSH_SRV_US`. The leg is raw SSH on port 22 as the
  user `nomatch` (so srv.us asks neither GitHub nor GitLab about the key),
  logged in with the node's own key (`podssh_ssh::seeded_login_key`), with
  the session opened before the remote forward of port 1: srv.us writes the
  forward's line on the session before it answers the forward. srv.us names
  the tunnel by SHA-256 of the key's wire form, a zero byte and the port, the
  first 16 bytes in base32 (`podssh_relay::ssh_http::srv_us`), under its own
  domain; the node says when the line names another. A client that holds
  the node's whole key (`--node-key` in hex, the net's, or the pins of NAME)
  derives the name and races it last, after the names given, kept or of the
  record, with no record at all (`ssh/road_srv_us.rs`); a fingerprint alone
  derives nothing. srv.us sees the node's public key and logs it for a day.
  `PODSSH_SRV_US=no` or `PODSSH_LAST_RESORT=no` turns it off.
- **`node --tunnl-gg` serves the same road at tunnl.gg** (T-567), after
  srv.us's, the last word: `proxy.tunnl.gg` where `pod-services` names it
  (the service `tunnl-gg`), or the server of `PODSSH_TUNNL_GG`. The leg is
  raw SSH on port 22 as the user `tunnel` with no key, the remote forward
  of port 80, and the command `output=json`, whose first line
  `{"event":"tunnel","url":"https://NAME.tunnl.gg",...}` names a random
  name, new at each connection; the record and the cache carry it, as
  localhost.run's. `PODSSH_TUNNL_GG=no` or `PODSSH_LAST_RESORT=no` turns it
  off.
- **The Bare hop is the last road of `ssh node://NAME`** (T-740): the
  tunnel's name of the road of `ssh -R` (localhost.run's or Sandhole's),
  reached through a Bare v3 node (`podssh_ws::bare`), once each road
  before it failed, bore's too. A proxy on the way sees the node's name
  alone. The node is the first of the kind `bare-node` of `pod-services`
  (`openbare.xyz` now, endpoint `bare`), or the `https://` URL of
  `PODSSH_BARE`. Only that road: its WebSocket carries no credential,
  where a relay's carries a token, which never goes to a third party. A
  line before its first link names the node, says that it sees the
  tunnel's name and that nobody vouches for it; the end-to-end channel
  keeps the bytes. `PODSSH_BARE=no` or `PODSSH_LAST_RESORT=no` turns it
  off; another word of `PODSSH_BARE` is 78.
- **`node --localtunnel` serves the localtunnel road** (T-568, partial;
  merged 2026-11-10), a last fallback of Q78, after the localhost.run road:
  localtunnel's public server, with no account, where `pod-services` names
  it (the service `localtunnel`, endpoint `api` and fact `tunnel-zone`,
  asked of podcrates), or the server of `PODSSH_LOCALTUNNEL` (an `https://`
  URL, or `http://` on the loopback); with neither, `--localtunnel` is 78.
  The node asks the API over HTTPS, through `HTTPS_PROXY`, for the name
  `podssh-` and 16 hex digits of SHA-256 over a label of the road and its
  key's fingerprint (`GET /NAME`), then keeps up to 10 TCP connections to
  the port that the server names, directly or through the proxy's CONNECT:
  the server's system chose that port, so a proxy that lets CONNECT reach
  443 alone refuses it; the node needs an egress that reaches it, its
  clients 443 alone. A connection that ends is opened again at once; three
  refused dials in a row mean the server forgot the tunnel (it does 1 s
  after its last connection), and the node asks again, the wait doubling
  from 1 s to 60 s. Each visitor's WebSocket is a link of the layer, with
  the end-to-end channel above it; with `--relay`, the relay role answers
  its own paths on the same connections, as behind `--quick-tunnel`, and
  TARGET may be left out. The URL is the one line on stdout. The road is
  served alone. Its door and refused flags are the ssh-j road's, and each
  other road's flag beside it is 64. A node that would serve the roads of
  a tunnel before it unasked serves this one when none reached a service,
  or when each is off or has no server. `PODSSH_LOCALTUNNEL=no` or
  `PODSSH_LAST_RESORT=no` turns it off.
- **`ssh node://NAME` races the localtunnel road** last, after the
  localhost.run road and before the bore road, once each road before it failed, where the road has a server
  and podssh holds the node's key (as the ssh-j road takes it), from which
  it derives the node's name. Each link is TLS to `NAME.ZONE` on port 443
  through `HTTPS_PROXY`, then a WebSocket to `/` with the header
  `Bypass-Tunnel-Reminder`, which passes the hosted server's page for
  browsers (511, which the line names), under the layer and the end-to-end
  channel. A line says before the first link that the server, a third party
  that nobody vouches for, carries the session. Never with `--no-e2e`, and
  never in `podssh ping`.
- **`node --bore` serves the bore road** (T-569, partial; merged
  2026-11-10), the last fallback of Q78, after the localtunnel road: bore.pub, a public server of
  bore's protocol that gives a TCP port with no account, where
  `pod-services` names it (the service `bore`, endpoint `control`, asked
  of podcrates), or the server of `PODSSH_BORE` (`HOST[:PORT]`, its control
  port, 7835 where none is named); with neither, `--bore` is 78. The
  node's control connection is raw TCP to port 7835, directly or through
  `HTTPS_PROXY`'s CONNECT; on it, `Hello` asks a port that the node's key
  gives (four in a series, each of SHA-256 over a label of the road, the
  key's fingerprint and a step, in bore's default range 1024 to 65535,
  `crates/podssh-relay/src/bore/ports.rs`), the next where the server
  refuses one; its line `bore port HOST:PORT` gives a client's command
  (`--node-key`). Each `Connection` is taken on a new connection with
  `Accept`, then a hello of 16 bytes of the key, and the stream runs the
  resumable layer and the end-to-end channel. A registration that ends is
  made again, at once after one that lived a minute. The road is served
  alone. The door and the refused flags are the ssh-j road's, and
  each other road's flag beside it is 64. A node that would serve the
  OpenTunnel, Pinggy, Serveo, ssh-j, localhost.run or localtunnel road
  unasked serves this one when none of them reached a service, or when
  each is off. `PODSSH_BORE=no` or `PODSSH_LAST_RESORT=no` turns it off.
- **`ssh node://NAME` races the bore road** last of all, after the
  localtunnel road, once each road before it failed, where the road has a server and
  podssh holds the node's key (as the ssh-j road's), from which it derives
  the ports. Each link is raw TCP to a port, the one that answered last
  first, directly or through `HTTPS_PROXY`'s CONNECT, else through the
  forwarders that the binary names (Q56; `PODSSH_FORWARDER_FALLBACK=no`
  keeps them out), as a proxy that allows 443 alone refuses the port; a
  port whose first bytes are not the node's hello sends the link to the
  next. A line says before the first link that the server, a third party
  that nobody vouches for, carries the session over raw TCP. Never with
  `--no-e2e`, and never in `podssh ping`.
- **croc's relay road of a pair** (T-694, 2026-11-10), a last fallback of
  Q78: a node of the pair's road with the layer and the channel waits in a
  room of the pair at croc's public relay, through croc-web's WebSocket
  bridge (the service `croc` of `pod-services`, or
  `PODSSH_CROC=wss://HOST/ws`), and `ssh node://NAME` meets it there after
  the transit relay, before the Pinggy, Serveo and ssh-j roads, once each
  road before it failed.
  croc's own handshake (its PAKE on SIEC, `pass123` and the room in
  AES-GCM) opens a room; podssh's hello and proof of the pair follow, as on
  the transit road. A line names croc's relays as a third party that nobody
  vouches for. `PODSSH_CROC=no` or `PODSSH_LAST_RESORT=no` turns it off; a
  bad value is 78, not echoed. `podssh ping node://NAME` does not measure it.
- **A carrier: the node's road on a stream that exists already (T-595).**
  For a host whose every road out is closed but that grants one channel,
  as the exec channel of a platform's own SSH: `node NAME TARGET --carrier
  ADDR` and `operator --carrier ADDR NAME`, ADDR in `pipe`'s words, `stdio`
  (or `-`), `fd:N` (Unix) or `exec:CMD`, a program that the end which names
  it starts, with no shell. The stream carries the node's socket of the
  reverse road, its WebSocket frames with no HTTP before them: the node
  runs its own `reverse::serve` on it, and the operator's end serves the
  relay role's side of that socket in its own process, for this one node
  (`crates/podssh-relay/src/serve/reverse/carrier.rs`), each operator's leg
  a pipe to it, so that the layer, the end-to-end channel and the routes are
  the pair's road's. No relay, no pair and no token: the stream is the door,
  NAME a label alone, under which the operator pins the node's key. The
  node dials TARGET, then sends one Ping, its first frame, and the
  operator opens no session before it (60 s at most), as the role ends a
  session that the node does not answer within 15 s. One stream for the
  node's life: it exits 0 after the operator's Close, 69 for a stream that
  failed. A stream of `exec:` that the operator started is started again,
  once for each wait, for the next leg, and the node that it starts knows no
  session of the one before; `stdio` and `fd:N` have one life (410). The
  relay's limits (64 MiB a session, a pair's 72 h) do not hold. `--carrier
  stdio` on a terminal (64), `operator --carrier stdio` (its stdio is the
  session's), a relay's or a pair's flag, `--iroh`, `--derp`,
  `--quick-tunnel`, `--install` and `--detach` with it are usage errors
  (64); `--exit` goes with it (T-596, "The exit of the net", below).
  `ssh --carrier ADDR node://NAME`, and `cp`, `mv`, `scp` and
  `sftp` with it to `node://NAME`, take the same road
  (`crates/podssh-cli/src/ssh/carried.rs`): the command serves the role's
  side, each of its connections a leg of the one stream, which ends with the
  command (the node's Close, then the program of `exec:`); the session runs
  as on the pair's road (`run_on` of `crates/podssh-cli/src/ssh/node.rs`),
  and no other road races it. `stdio`, `--pair-file`, a relay's flag,
  `--direct`, `--iroh-ticket`, `--derp-ticket`, `--derp-server`, a server's
  road and `--upgrade` with it, and `--carrier` with a destination that is
  no node and no `--exit`, are usage errors (64); `--exit NAME` takes the
  stream as its exit's one road (T-614, "The exit of the net", below).
  `proxy --carrier ADDR node://NAME` is the pipe of `operator --carrier`,
  with its checks and codes (`run_as` of `crates/podssh-cli/src/operator.rs`), and
  `--ConnectTimeout` bounds the open of both on a carrier: the node's read
  of the stream, its ready, then the layer and the channel. `pipe`'s
  `node:` and `udp:node:` sides take `--carrier` too
  (`crates/podssh-cli/src/pipe/node.rs`): each node side, and each client of
  a listening side, a leg of the one stream, which ends with the pipe; the
  other side keeps its road and its flags; `stdio`, `--pair-file` and a pipe
  with no node side are usage errors (64). The exit's clients over a carrier
  are `podssh exit NAME --listen ADDR:PORT --carrier ADDR` (T-596), whose
  `stdio` is its own to give, and `ssh`, `proxy` and `pipe` with `--exit
  NAME --carrier ADDR` (T-614).
- **A bucket as the carrier's stream (T-725).** `--carrier s3:FILE`, at
  each end of the carrier, for a host whose one way out is an object store
  of the S3 API. FILE names the endpoint, the bucket, the prefixes `up` and
  `down`, the key files and a secret file (the manual's FILES): no key is in
  argv or in FILE, and no refusal (78) shows a word of one. A name of FILE
  that is no setting is refused, so a key pasted into it is never read. The
  stream is a pipe at once (`crates/podssh-cli/src/carrier_bucket.rs`),
  whose far end a task carries over the road (`podssh_relay::bucket`) once a
  link opens: first a read of a name that no note has, so a wrong key or
  signature is said and the stream ends (69); then the client's hello, or
  the node's wait for one, before its socket starts (a socket would ping
  nobody and end). The client's role pings the node from the start, and
  the node polls its door 10 s apart at most, within the role's 60 s. The
  bucket has one life, as `stdio`: the node serves one stream.
- **The DNS road as the carrier's stream (T-877, the owner's ruling Q107).**
  `--carrier dns:FILE`, at each end, for a host that reaches a recursive
  resolver and nothing else. The road is pod-link's of PodUtils/podcrates
  (feature `dns`): the client's datagrams in base32 names under FILE's
  `zone`, the node's in TXT records, an ARQ, and TLS 1.3 with each end's
  Ed25519 key (`key-file`, a path, its file made private when it does not
  exist) pinned by the other (`peer`). podssh keeps the glue
  (`crates/podssh-cli/src/carrier_dns.rs`, FILE in
  `crates/podssh-cli/src/carrier_dns_file.rs`): FILE is read and checked
  first (78), and each refusal names its line where it has one. Refused: a
  FILE that others can change on Unix (it lists the node's allowlist, as the
  settings file is checked); a name that is no setting, or given twice; a
  `#` after a value (a comment takes a line of its own); a `key-file` of 64
  or 128 hex digits that names no file (a pasted key, never shown); a zone
  of one label, or with a label that is empty or starts or ends with `-`;
  the other end's setting (`listen` in a client's FILE, `resolver` in a
  node's). A BOM at the start is skipped, and a control byte is shown
  escaped (T-906 to T-912).
  The client's `resolver` is an address or `system`, the first nameserver
  of `/etc/resolv.conf`; a UDP socket connected to it, which sends nothing,
  is the probe, and a host that refuses UDP ends with one line and 69, with
  nothing sent.
  A `resolver` of `https://NAME[:PORT]/PATH` (T-900) sends the queries as
  DNS over HTTPS (RFC 8484's GET of the wire form) through `HTTPS_PROXY`
  when it is set, one connection to NAME under podssh's trust
  (`SSL_CERT_FILE`, the settings file's `CaFile`): no UDP, so no probe; a
  `429` pauses the next query for its `Retry-After`. NAME's address comes
  from podssh's resolver, and `--relay-addr` or `PODSSH_RELAY_ADDR` pins it,
  as each carrier of `podssh operator` now reads them. Q107's bound holds: FILE may lower pod-link's 20 queries a
  second and 8 in flight, never raise them (78). The stream is a pipe at
  once, whose far end a task carries once the handshake is done; a handshake
  that fails (a cut answer each time, a key that is not the pin) says why
  and ends the stream (69). The node answers at FILE's `listen`, a listener
  that the user asks for, after `PODSSH_LISTEN` (78) and its key (78), its
  bind the probe: 77 where the host refuses it (as `pipe`'s listeners), 69
  for an address in use or not of this host. It says that it serves only
  once it is bound. It takes the first client whose key is a `peer`, says each failed
  handshake (the first ten, then each 100th), and serves that one stream.
  `doctor --dns-zone` says whether a resolver passes the zone first.
- **A link can drop.** The relay's side ends a socket of the reverse road
  at random, with no Close (T-255). `operator` and `ssh node://NAME` then
  say that the link ended with no Close, or that the node's link ended
  (`1011 node disconnected`), or that the relay is restarting (`1012`,
  which `podssh relay serve` sends before a planned stop), and that a new
  session may work: the node connects again by itself, at once the first
  time, with a line that says how its socket ended. `operator` exits 69. A
  session of the resumable layer resumes on a new leg in each case.
- **A channel cut before its end** (T-753). When the node's TARGET resets
  its connection, the node's carry ends and the end-to-end channel ends
  before its own end. `operator`, and `proxy node://`, exit 74 (69 where no
  byte moved) with pod-e2e's words, "the channel was cut before its end: the last bytes can
  be missing", where they took that end as clean and exited 0 before. A
  signal that ended the session is the user's end, and stays 0.

## `podssh net`

`podssh net` (T-429, milestone M10, [mesh.md](mesh.md)) keeps a net of the
user's own nodes, as a tailnet does with no server to trust: one document
that the owner's key signs, and that each end keeps.

- **The document** is one JSON object: `podssh-net` (its form, 1), `name`,
  `serial`, `issued` and `expires` (seconds since 1970), `owner` (the
  owner's OpenSSH public key, `TYPE BASE64`), `members` (each with `name`,
  `key`, `roles` and `tickets`) and `requires`. A member's name has 1 to
  63 lower-case letters, digits, `-` and `_`, no dot, and no `-` first: it
  is its pair's label (T-1123). `add`, `mint-token` and `invite` refuse an
  upper-case letter (64), and `join` a token that names one (65). A net's
  name and a tag take upper case too. A member that an older podssh named
  in upper case still reads; `podssh ssh NAME` refuses it (64) before any
  road, and its owner names it again in lower case. A name that an earlier
  document held and the one held lacks is refused too (64, T-1163): each
  document taken keeps the names it took out, with its date, in
  `net-gone.json` of the cache (`PODSSH_NET`'s file: `FILE.gone` beside it),
  and `podssh ssh NAME` says "NAME is no longer in the net NET (removed by its
  owner on DATE); remove it from your ssh_config too, or use node://NAME for a
  pair" before any connection; a name that no document held is read as before
  (`crates/podssh-cli/src/net/gone.rs`), and where it then fails to resolve, with no `Host` or
  `HostName` of ssh_config for it, its line adds "; NAME is not a member of the net NET (podssh net
  status lists them)" (T-1180, `crates/podssh-cli/src/ssh/unknown_name.rs`; not for `--direct`). Its key is the Ed25519 key
  that a node says as it starts, as 64 hex digits, iroh's base32 or its
  fingerprint `SHA256:...`; its roles are `node`, `exit`, `relay` and
  `share`; its tickets are `iroh` and `derp`, checked to name its key. A
  field that this podssh does not know stays as it is when the owner signs a
  change; a document whose `requires` names a part that it does not read is
  refused (the policy below takes its own part, `policy`).
- **Which key a member is** (T-1220, unverified): the key of the
  end-to-end channel, never an SSH key. A client's is `client.key` in the
  cache, or the file of `--client-key`; `podssh ssh` makes it at its first
  run and `podssh status --keys` shows it (the row `client`), so the owner
  adds a client with `podssh net add NAME KEY` of that key. The net opens a
  node's door, never its login: `podssh serve` (and so `podssh up`) logs a
  key in only by its authorized keys (`~/.ssh/authorized_keys`,
  `--authorized-keys`), a line of which the SSH key still needs. The node's
  refusal ("it is not a member of the net NET (serial N): ...") and the
  client's ("the node refused this client's key SHA256:... (its podssh key:
  ...)") each name the key and `podssh net add NAME SHA256:...`; serve's
  "not an authorized key" on a node says that the door's key is no login
  and names the keys file; `net add` of one of this host's SSH keys warns,
  and `net mint-token` says whether this host's client key is a member
  (`crates/podssh-cli/src/net/member_key.rs`,
  `crates/podssh-cli/src/channel_said.rs`).
- **A login by a rule `ssh`** (T-1228, unverified; the owner's ruling on
  T-1220): a rule of the policy may hold `"ssh": ["USER", ...]`, the login
  users that its members may take at its nodes with no SSH key, as
  Tailscale SSH's rules do. A word is `*` (each user but root), `root`
  (root alone, never by `*`), or a user's name. `podssh serve` runs each
  session as the account that runs it, so the rule is asked for that
  account (root by uid 0), never for the login name, as a certificate's
  principal (T-1078). The node asks it at each login of a session whose
  end-to-end channel proved the client's key, with the newest document
  held (its signature checked, in force, not closed by `--net-url`'s
  staleness); the client logs in by the method `none`, which `podssh ssh`
  and OpenSSH try first, and `--totp` still asks the code. Each such login
  is one line at the node ("key SHA256:...: logged in with no key, as the
  member NAME of the net NET, by rule N ... (NOTE)") and an audit line
  (method `none`, the member and rule in `reason`). A member that no rule
  lets in is told the rule that would, as the banner of the login (no
  serial, no number or word of another rule, no state of the document;
  T-1279), and the node logs the whole reason in one line ("login with no
  key refused by the net: ..."); a key that serve refuses is also told
  T-1220's remedy at the node. `net policy check FROM USER@NODE` says which rule lets
  FROM log in at NODE as USER (0) or why not (77); `policy diff` and `set`
  count each login that a rule `ssh` names. With a net held, `serve NAME`
  starts with no authorized key. A podssh before T-1228 reads `ssh` as an
  unread field, so that rule lets nothing in there, neither the login nor
  the reach (`crates/podssh-cli/src/net/policy_ssh.rs`,
  `crates/podssh-cli/src/net/login.rs`,
  `crates/podssh-ssh/src/server/handler/auth.rs`).
- **The signature** is OpenSSH's SSHSIG over the document's bytes, in the
  namespace `podssh-net`, with SHA-512: `ssh-keygen -Y verify -f ALLOWED -I
  owner -n podssh-net -s FILE.sig < FILE` checks it, and a document that
  `ssh-keygen -Y sign -n podssh-net` signed is taken. The key that signed
  must be the document's owner. podssh writes the document on one line with
  its keys in order, then the armoured signature, in one file (`net.doc` of
  the cache, or the file of `PODSSH_NET`), replaced whole.
- **The owner's subcommands** each sign a document with a serial one higher
  and a new end (`--days N`, 365 by default, at most 3650): `init NAME`,
  with `--owner-key FILE` or `~/.ssh/id_ed25519`; `add NAME KEY` with
  `--roles`, `--iroh-ticket` and `--derp-ticket`, which also changes a
  member; `rm NAME` or `rm KEY`; `renew`. `add` of a member that the net has
  (T-1116) changes the fields that it names and keeps each other one (roles, tickets,
  routes, relay host, shares, tunnel); an empty value (`--tunnel-host ''`)
  takes a field away, a new `--roles` drops a kept field of a role that it
  leaves out, and a new KEY drops a kept ticket that does not name it. Its
  line says each change and what stayed: `changed the member n1: roles
  node,exit; routes 10.0.0.0/8 (kept: tunnel, iroh ticket)`. A ticket is
  read before it is signed, and one that is no ticket or names another key
  is refused (64); a build with no iroh road reads an iroh ticket's text up
  to its key (iroh-tickets 1.0's form). A change finds the owner's key in
  `--owner-key`, else in the agent, else in `~/.ssh/id_*` by its public
  half; a passphrase is asked once.
- **A relay member's host** (T-617): `add NAME KEY --roles relay
  --relay-host HOST[:PORT]` writes the member's field `relay`, one host as
  `--relay-host` takes it (64 without the role `relay`, or with two hosts);
  each end that holds the net asks it for the role's signed list, with no
  `--relay-host` of its own (see "The net's relay members" under `podssh
  relay`).
- **A node's tunnel** (T-1113): `add NAME KEY --tunnel-host HOST` writes the
  member's field `tunnel`, the DNS name of the node's own tunnel of
  Cloudflare's (`podssh serve NAME --tunnel-token-file FILE`), as `cf://HOST`
  takes it (64 without the role `node`, or with a user, a port or a scheme).
  HOST is a DNS name (T-1116): two labels or more, each 1 to 63 letters,
  digits and `-`, not first or last `-`, 253 at most, a trailing dot taken
  off; an address and `localhost` are refused (64). `cf://HOST` and the
  reader of the member's field take the same check
  (`crate::ssh::cloudflare::dns_name`, `net::lookup::tunnel_name`).
  `podssh ssh node://NAME` races it as the road `tunnel`, after the pair's
  road and the roads of tickets, 250 ms after the road before it, under the
  race's one resumable layer: a session that loses the tunnel resumes on the
  pair's road, and the other way, as serve NAME keeps one keeper for both
  (`crates/podssh-cli/src/ssh/road_tunnel.rs`).
  The end-to-end channel checks the member's key there; `--no-e2e` leaves the
  road out. The credentials of Cloudflare Access go to HOST only where
  `--access-host` or `AccessHost` names it. A copy races it, `podssh ping`
  times it, and `verify-access --road tunnel` takes it alone. A word that
  does not read as a name is kept in the document and never dialled.
- **Each end's subcommands**: `ls` (a line for each member on stdout:
  name, roles, fingerprint, kinds of tickets, apart by tabs; the net in one
  line on stderr), `show` (the document's bytes as signed; `--signature`,
  the armour), `take FILE` (a signed file, or `FILE` with `FILE.sig`).
- **A new device by a short code** (T-616): `invite NAME` on the owner's
  host, with `--roles` (`node` by default), `--owner-key`, `--days` and
  `--pair-mailbox`; `join` on the device, with `--owner KEY`, `--key FILE`
  and `--pair-mailbox`. They run the exchange of `podssh relay pair
  --code` ("Pairing by a short code" in [reverse.md](reverse.md), T-086)
  with words of their own, which its version phase tells apart: a code of
  the other command is refused with the name of the command that takes it.
  The code shows on the owner's run's terminal alone, beside the owner's
  fingerprint (64 with no terminal, before the owner's key is asked or
  anything signed); the owner's key is found, and a passphrase asked,
  before the code is made.
  The offer is the net's name, the owner's public key, NAME and its roles;
  the device's answer is its key, or why it refuses; the owner's host reads
  its document again, adds NAME with the key, signs and keeps the next
  serial as `add` does, then gives the signed document in parts of 6 KiB at
  most, as a mailbox bounds each message. The device takes the code at a
  prompt, or one line of a pipe, never argv, and checks the owner before it
  keeps anything: the owner of `--owner`, else of the net that it holds,
  else the person's `yes` at the terminal of stdin, with the fingerprint
  that the device made from the owner's key; with a pipe and neither, 64
  before the code is read. A refusal of the device is said to the owner's
  host, which signs nothing. Then its key (`--key FILE`, else
  `node-NAME.key` of the cache, made when missing), and the document,
  checked against the offer and the key, taken by the rule of `take`. A
  NAME that is a member already goes to its own key alone, with the
  document held (the way back after a lost last word), another key is
  refused, and `--roles` with it is 64. Each end writes one line on stdout.
  A wrong code, a code that nobody holds, and a refusal at either end are
  77; no mailbox reached, or nobody within 10 minutes, 69.
- **A new device by a token** (T-1079, drafted 2026-12-02), with no person
  at either end and no connection, for cloud-init and an image:
  `mint-token [NAME] --token-file FILE` on the owner's host, with `--ttl
  DURATION` (1m to 720h, 1h by default), `--role ROLE` (one role, `node` by
  default), `--owner-key` and `--days`. It makes the member's key, signs
  NAME (`ROLE-HEX` by default) into the net as `add` does, keeps the serial,
  and writes FILE new with mode 0600 (64 with no `--token-file`, 73 when
  FILE is there). The token is one line of JSON (`podssh-net-token` 1, `id`,
  `net`, `owner`, `member`, `role`, `issued`, `expires`, `key`, the member's
  seed in hex, and `document`, the signed document in base64), then the
  owner's SSHSIG in the namespace `podssh-net-token`, which `ssh-keygen -Y
  sign -n podssh-net-token` makes too. `join --token-file FILE` reads FILE
  as a secret file (78 for a link or a mode open to others). A host with
  no net needs `--owner KEY` (64 before the file is read), as a token
  names its own owner and anyone can sign one; with a net held, the owner
  is that net's. It checks the signature, the document's, and that both
  name one net, owner, member, key and role (65), then the scope:
  `--owner`, the net held (77). A token past its end, or one that this host
  used or joins now, is 77. Then it claims the `id` by a marker made new,
  never over a file (`net-token-ID.used` in the cache, or
  `FILE.token-ID.used` beside the file of `PODSSH_NET`; of two joins at
  once one makes it, and any file of the name refuses the token), puts the
  key in `--key FILE` or `node-NAME.key`, never over another key (78),
  takes the document by the rule of `take`, and removes FILE; a step that
  fails removes the marker. The token is a member's key from the mint on:
  `--ttl` and the marker bound podssh's join alone, and a token that leaks
  or that no device used is removed with `podssh net rm NAME`, which each
  mint prints.
- **The rule of a new document**: the owner's signature, an end still to
  come, and, when a document is held, the same owner and a higher serial;
  the same document again is no change (0). The first document is the one
  that the user takes, and `--owner KEY` checks its owner. Each refusal
  exits 65 with its reason; a host with no net, 78.
- **Two ends of the net** that meet on any road give each other the newer
  document inside the end-to-end channel, only to a key that is a member of
  it: the operator's before the node's verdict, so that it holds for that
  session, the node's after it. A node says each document that it takes.
- **A node whose key is a member** lets in each member of the document
  held, read again for each session, beside the keys of `--allow`; with no
  `--allow`, only the members. A member removed by a newer document is
  refused from then on, with a grant or a bearer too, whoever signed
  it (T-1372, below), and loses the session that is open (T-1319, below). A document that ended, or one that fails its
  check, lets nobody in by the net, and so does a file that `PODSSH_NET`
  names and that is not there, or a `PODSSH_NET` that names no place
  (T-1412). Each fault refuses its own session alone. A node of no net keeps
  its door as before; the net of a node stays its door while the document is
  missing (below). A document that ended keeps the node
  online, as a member brings the newer one there. The node's first lines say its net. A node of the DERP road needs
  no `--allow` when its key is a member (T-452): the members are then its
  whole door, on each of its roads.
- **A node keeps its net as its door.** Beside its key it keeps
  `KEYFILE.net` (`node-NAME.key.net` in the cache), mode 0600: the key
  that it is for, the net's name, its owner's fingerprint, and the serial
  and the SHA-256 of the last document that the node saw
  (`crates/podssh-cli/src/net/latch.rs`). Where the key's directory takes
  no file, the cache keeps `net-door-HEX`, and a line says so; of the
  two, the later one of the net counts. The net stays the door while its
  document is missing: the keys of `--allow` come in, and the first lines
  say what to do. The node stays online on each road; `--exit` in the
  foreground ends with 69.
  - The node reads the last document that it saw, or a later one: of the
    owner and the name in that file, with this node in it (as a member or
    as a removed key), and with the same text where the serial is the
    last one.
  - A member that connects with the net's document brings it, and comes
    in by it. `--net-url` follows the same rule. Where the server does
    not give the last document and no copy is held, the node goes on:
    a key of `--allow` comes in, each fetch asks again, and a member may
    bring the document, which is then read as a copy of that time. A
    gateway of the net has no route then, and ends with 69. `podssh net
    take` on the node's host takes the user's word for another owner's
    net.
  - The serials of two nets of one owner say nothing of each other:
    `podssh net take` alone changes the net.
  - The open sessions go on by the last good document.
  - A damaged document (no whole one with its owner's signature) is as
    one that is missing, for a member and for `--net-url`. Its own serial
    cannot be read, so the highest one of `KEYFILE.net` and of
    `net-url.json` counts (`last_serial`, which a fetch that fails
    keeps). Where neither knows one, the document of `--net-owner` is
    taken as a first one, and the line says that no earlier serial is
    known. A file that cannot be read at all (its rights, a link) is
    replaced by nobody, and `net take` asks the user to move a damaged
    one away.
  - The node's owner who wants no net any more gives the node
    `PODSSH_NET=no`, or stops it, removes `KEYFILE.net` and the net's
    document, and starts it. So does an owner who began the net again
    with lower serials.
  - A `KEYFILE.net` that does not read counts as one that names a net.
    One of another key, as after a new key under the same NAME, counts
    for nothing. A key for one run only (`--ephemeral-key`) has no such
    file.
- **An open session follows the lists** (T-1319). The node reads its net's
  document, the file of `--allow` and that of `--revoked` each 2 s, and the
  document at once when it takes a new one itself. When one changed, it asks
  its door again for each open session, on each road: a key that the lists no
  longer let in, a grant or a bearer whose serial is revoked, whose holder was
  removed or whose issuer lost the right, ends. The node says each with its key
  and the reason; the client sees a lost connection (255) and resumes nothing.
  - The last good list counts for the sessions that are open. A list that is
    gone, empty, damaged, or that cannot be read ends nobody, and lets nobody
    new in by it; the node says it. A document that ended, or a copy of
    `--net-url` that is too old, ends no open session either.
  - A file of `--allow` or `--revoked` counts once it stood unchanged for
    10 s, so that one that is written in parts ends nobody. A signed document
    counts at once. To take a key away now, use `podssh net rm`.
  - After an update in place from an older podssh the new binary asks for each
    session that it took over. A removed key ends. A guest with a grant or a
    bearer goes on only where no list changed since the node started; on
    Windows and macOS each such guest ends once, as that start is not known.
  - A login of `podssh serve` that came in by a rule `ssh` of the net ends
    with its rule. The session of a client of an exit ends with its right to
    the exit, not when a rule of one address changes.
  - Not covered: with `--no-e2e` on the pair's road no key is proved, so no
    list is asked; a login of the `sshd` behind the door is that server's own.
- **A removed key** (T-1372). `rm NAME`, `rm KEY`, and a new KEY of a
  member keep the key that left in the document's field `removed`: an object
  of fingerprints, each with the serial that removed it. A node whose key is
  a member refuses such a key on each road with every credential of somebody
  else: a grant, a bearer, a rule of the policy. A guest who never was a
  member still comes in by a grant. `add` of the key, `invite` or
  `mint-token` takes it back; a key that is a member is never a removed one.
  - A line of `--allow` stands: the owner of the node wrote it, and the net
    rules the net's door, not that list. It gives a removed key what it
    names and no more, and the node says so at each such session. The list
    of the relay role's `--mint net,keys:FILE` stands in the same way.
  - `rm KEY` also takes a key that is no member's, for one that a podssh
    before `v1.1.0-beta.5` removed: that podssh kept no list.
  - The list holds 256 keys. An entry has no end, as a node takes a grant of
    any window that has one: `--grant-for` gives 30 days at most, and
    `ssh-keygen -V` has no such bound. Past 256 the oldest go, and the
    command names each: a grant for it that has not ended counts again.
  - `requires` does not name the list, so that an earlier podssh takes the
    document. A node of it refuses the key alone, as it did, and lets it in
    with somebody's grant. An owner's earlier podssh keeps the list when it
    signs, but its `rm` adds nothing to it: run `rm KEY` with this one after.
  - A node in no net, or with `--no-e2e` (no key is proved), asks no list. A
    document that fails its check, or a file of `PODSSH_NET` that is not there, lets nobody in by a grant.
  - A grant and a bearer are read beside a net's document in
    force: with one that ended, that is missing, or that is a
    copy of `--net-url` past its stale window, they let
    nobody new in, and the node's line says why; the grant is
    not spent. A key of `--allow` comes in as before, and the
    open session of a guest goes on. `podssh net renew`, and
    the document brought to the node, let the guests in
    again.
  - A node whose own key is in the list says so as it starts, and lets nobody
    in by the pair's token: only a key of `--allow`, or a grant of the node's
    own key for a key that the list does not name. `add` takes the node back:
    the next client that holds the newer document brings it, and it counts
    for that session. `take` on the node's host does the same. A document of
    before, with no list, changes nothing for a node that it does not name.
- **The policy** (T-430), as Tailscale's ACLs: who may reach which node,
  route, exit and range. With none, each member reaches each other; once
  the document has one, only what a rule allows. It is the field `policy`:
  `rules`, each `from` (a list of `*`, a member's name or `tag:TAG`), `to`
  (a list of `*`; `NODE`, its TARGET with no route and each route;
  `NODE/ROUTE`, one route, as `node://NODE/ROUTE` reaches it, and so a
  share of T-433; `tag:TAG`, each member of the tag as `NODE`; `exit:NODE`
  and `exit:*`, the egress of T-431; `relay:NODE` and `relay:*`, the
  tokens and pairs of a relay role that mints for the net, the one behind
  NODE's quick tunnel or each one, `relay serve`'s too, which has no name in
  the net (T-455), and no door of NODE; `ADDR/BITS` or one address, the
  routes of T-432) and an optional `note`; and `tags`, each a list of
  members' names. A rule only allows; a word or a field of a rule that
  this podssh does not read allows nothing, so a later podssh's rule never
  lets in more here, and a later part that narrows a rule must be named in
  `requires`. The owner's `policy set FILE` checks the file strictly (each
  field, each form, each tag; a name that no member has is said, not
  refused), signs it in with `policy` in `requires`, so that a podssh of
  before refuses the document and keeps the one before; `policy clear`
  removes it; `policy show` gives it back as a file that `set` takes.
  A rule limits podssh's door, not what a login does behind it: who comes in
  to an SSH server by `NODE/ssh` or a rule's `ssh` has that account's shell,
  and reaches from there what the machine reaches, its other ports too. The
  SSH server sets that limit, for a key with `command=` and `restrict` in
  its line (sshd and `podssh serve`; T-1325).
- **The policy at a node**: the node that is reached checks it for each
  session, with the newest document that it holds, against the route that
  the operator named in the channel (none: its TARGET with no route),
  before it dials; the iroh road's door, before the channel, lets in a
  member that a rule lets reach anything of the node. A refusal is the
  channel's (77 at the operator, 255 at `podssh ssh`), and the node's line
  gives the policy's words: `no rule of the net home's policy (serial 6)
  lets phone reach lab/db`. The keys of `--allow` come in as before: the
  policy rules the net's door, not the node's own list.
- **`policy check FROM TO`** says what the policy lets, with no connection:
  FROM a member's name, key or fingerprint; TO `NODE`, `NODE/ROUTE`,
  `exit:NODE`, `relay:NODE`, `relay:*` (a relay role that is no member) or
  an address. One line on stdout, `allowed` or `refused`, a tab, then the
  rule that lets it or the reason; 0 or 77.
- **`policy test FILE`, `policy diff POLICY`, and `set --expect FILE` and
  `--dry-run`** (T-749, the block "tunnet 1" of PodUtils/podnet#438):
  `test` runs the cases of FILE, `{"expect": [{"from", "to", "want": "allow"
  or "refuse", "note"}]}`, through `policy::check`, a line each (`ok` or
  `FAIL`, the rule or the reason), 65 when one is false. `diff` asks each
  question of the net (each member to each node, route of a share, exit,
  relay role, the first address of each range of routes, and `relay:*`)
  under the policy held and under POLICY, and prints each answer that
  changes, `+` widened then `-` narrowed, and the counts: by the answers, so
  a reordered policy changes nothing; a member that the held document lacks
  is counted apart; `--exit-code` makes a widened pair 65. `set FILE`
  prints the same (20 lines at most) before it signs; with `--expect FILE`
  it signs nothing (65) when a case is false under the new policy, and with
  `--dry-run` it signs nothing at all: `net.doc` and its serial stay.
- **A gateway's routes** (T-902, drafted 2026-11-25, unreleased): the field
  `gateways`, an object keyed by the gateway's name, each `{"routes":
  TEXT}`, TEXT the blocks of a route file of `podssh serve --gateway FILE`
  whose each `ca-key` is the CA's public key, `TYPE BASE64`; the private
  key stays on the gateway's host (`serve --gateway-ca FILE`). The owner's
  `gateway set NAME FILE` reads FILE with the route file's own reader and
  its refusals, and refuses (65) a `ca-key` that is no public key and a FILE
  with no route; `gateway rm NAME` removes the section (64 when there is
  none); each end's `gateway show NAME` prints TEXT, as a file that `set`
  takes again. Only the gateway that a section names reads it, so
  `requires` does not name it and a podssh of before takes the document as
  before (`crates/podssh-cli/src/net/gateway.rs`,
  `crates/podssh-cli/src/net/gateway_cmd.rs`).
- **`podssh ssh [user@]tag:NAME`** (T-750, the block "agentanycast 4" of
  PodUtils/podnet#438) is each member of the net held that the policy's tag
  NAME holds with the role `node`, shuffled, each member that no road
  reached in the last 30 s put last (`net-tag-holds.json` in the cache, by
  name and time). Each is run as `node://[user@]MEMBER` until a race reaches
  one (`crate::net::reached` records it), and a line names each member tried
  and the one used: the run ends at the first member reached, whatever came
  after, so a command never runs on two. With none reached, a line names
  each, and the exit is the last one's; a tag that no member has is 64.
- **A member's name** is a destination: `podssh ssh node://NAME`, and
  `podssh ssh NAME` alone when NAME is a member with the role `node`. The
  net names the member's key, which the channel checks in place of the pins
  of `known-nodes`, and its tickets, which race beside the pair kept under
  NAME when the command line names none: the iroh ticket first, as
  `--iroh-ticket`; the DERP ticket after the roads before it failed, as a
  ticket kept under NAME. A `Host` block that sets `HostName` for a
  member's name is refused, as for `node://NAME`. So is `[user@]NAME:path`
  of `cp`, `mv`, `scp` and `edit`, and `[user@]NAME` of `sftp` (T-453), each
  read by `ssh`'s resolution; a copy races the same roads as `ssh` (T-551),
  the net's tickets among them.
- `PODSSH_NET=no` turns the net off: no name, no door, no document of the
  channel. Exit codes: 64 for the command line, 65 for a document or a
  policy refused, 66 for a file of `take` or `policy set` that is not there,
  69 for a mailbox of `invite` or `join` out of reach, 73 for a document
  that could not be kept, 77 for `policy check` refused and for a code or a
  join refused, 78 for a host with no net, an owner's key that is not
  found, `PODSSH_PAIR_MAILBOX=no`, or a bad `PODSSH_NET`.

## The exit of the net

`podssh node NAME [TARGET] --exit` (T-431, milestone M10,
[mesh.md](mesh.md), section 5) lends the node's egress to the members of
its net, as a Tailscale exit node does: an operator names a target of its
own, and the forward road starts at the node.

- **The node.** It needs a net that it is a member of, whose owner gave it
  the role `exit` (`podssh net add NAME KEY --roles node,exit`); else it
  does not start (78), and a newer document that takes the role away lets
  nobody out at the next session. TARGET is optional: with none, the node
  is an exit alone. `--routes RANGES` (`ADDR/BITS` or one address, apart by
  commas) names the private ranges that it dials too. `--no-e2e`,
  `--temporary` and a `udp:` TARGET are refused with it (64), as the target
  travels in the end-to-end channel; `--routes` with no `--exit` is refused
  too. `--install` keeps both flags. Behind a quick tunnel (`--exit
  --quick-tunnel`, T-459) its visitors go through the exit's routes, and its
  door is the keys of `--allow` or the net's members; `podssh ssh --exit
  cf://HOST` and the copies reach it by the name that it prints, and so do
  `podssh exit cf://HOST --listen`, `proxy --exit cf://HOST` and `pipe
  --exit cf://HOST`: each session is a WebSocket of the tunnel, through
  `HTTPS_PROXY`, in the resumable layer and the end-to-end channel, a new
  WebSocket after each lost one (`crates/podssh-cli/src/exit/tunnel.rs`).
  The tunnel is the exit's one road: `--pair-file`, `--carrier` and a user
  name are refused with it (64); a far end that greets with no layer is no
  podssh node (77).
- **Who.** A member that the net's policy (T-430) lets reach `exit:NODE`,
  `exit:*` or `*`, for a public address; for an address of a range, a rule
  that reaches that address (`ADDR/BITS`). With no policy, each member. A key
  of `--allow`, or an operator of the pair's connect token alone, never
  reaches the exit, whatever it reaches of the node.
- **Which address.** The node resolves the name with podssh's resolver,
  checks each address, and dials those addresses alone, through
  `HTTPS_PROXY` when it is set, with the address in place of the name: a
  name that resolves anew elsewhere reaches nothing that was not checked. A
  public address is one that the relay role dials (`crates/podssh-relay/src/serve/policy.rs`):
  private, loopback, link-local, CGNAT, unique-local, multicast,
  documentation and NAT64 addresses are not, nor the clouds' metadata
  addresses (`169.254.169.254`, `fd00:ec2::254`, `100.100.100.200`, and
  Azure's `168.63.129.16`, T-721); such an address needs a range of
  `--routes`. A name with one address that fails is refused whole. Port 25
  is refused before the name resolves, in the role's words ("HOST:25 not in
  the ALLOW list: port 25 is refused"), as the relay role refuses it: the
  exit and the role share one check
  (`crates/podssh-relay/src/reverse/exit_caller.rs`, T-721).
- **A caller with a grant** (T-721). A key that no member's line names,
  as a Cloudflare Worker's, goes out with a grant used once of the exit:
  `podssh node NAME --grant-to KEY --grant-route +exit` mints it, with the
  principal `node:SHA256:.../+exit`, which no route's name can be (a route
  never holds a `+`), so a grant of a route never opens the exit, nor one of
  the exit a route. Its issuer is the node's own key, or a member that the
  policy lets out through the exit itself; never a key of `--allow`. The
  caller goes to public addresses alone, never to a range of `--routes` nor
  to the node's own host, and a refusal is in the role's words, which name
  no address ("HOST:PORT not in the ALLOW list: this relay dials no address
  of it"). The node must still hold the role `exit` of its net.
- **Each caller's counts** (T-721). The node counts, for each caller's key,
  the targets that its exit opened (`connects`), those that it refused or
  could not reach (`refusals`), and the bytes of those sessions each way,
  counted at the end-to-end channel (its framing included: the target's
  socket stays a `TcpStream`, which the upgrade in place hands on). It
  keeps 1,024 callers, the one seen least recently forgotten first, and
  writes them each 2 s while one moved to `exit-NAME.json` of the cache,
  which `podssh status` shows as `exits`.
- **The node's own host** (T-432). A loopback address (with the
  unspecified one, which reaches the host too), or an address of the
  node's own host, is dialled only when a range of `--routes` names it
  alone (`127.0.0.1`, `ADDR/32`, `ADDR/128`): `10.0.0.0/8` or `::/0` does
  not hand the node's own services to the net by accident. The host's
  addresses are read at each dial from its list of interfaces (`getifaddrs`
  on Unix, `crates/podssh-cli/src/node_exit_own.rs`), before any dial, so
  the refusal is the same whether the port is open; a connection whose two
  ends have one address is the host's own too, and is closed unread, which
  catches what the list missed (Windows, an address added since). Through
  `HTTPS_PROXY` the proxy dials, and that second check does not apply.
- **The net's routes** (T-432). The owner lists an exit's ranges in the
  net's document: `podssh net add gw KEY --roles node,exit --routes
  10.1.0.0/16,fd00:1::/32`, each a range as `--routes` reads it, and only
  with the role `exit` (64); a member's object then has `"routes"`, and one
  with none is written as before. A podssh that reads a word as no range
  keeps it and leaves it unused. The node's `--routes` stays what it
  dials; at its start it says when the document lists other routes for it,
  as `--exit auto` sends a session there by the document's.
- **`--exit auto`** (T-432), in place of NAME, on `ssh`, `cp`, `scp`,
  `sftp`, `proxy`, `pipe`, `exit --listen` and `doctor`: the exit is the
  member with the role `exit` whose route holds the target's address, the
  narrowest route first, then the first member by name, so each end of the
  net picks the same one (`crates/podssh-cli/src/exit/auto.rs`). A line
  says which (`-v` for `ssh`): `--exit auto: 10.1.2.3 is in 10.1.0.0/16, a
  route of the exit lab`, with the other exits whose routes hold it.
  `ssh` picks once the first hop is known, after `HostName`; `exit
  --listen` picks for each connection. The target must be an address: a
  name is refused (64), as the exit resolves a name itself and a private
  name (split DNS) may resolve there otherwise; an address that no route
  holds is refused (78), and so are `--pair-file` and `--carrier` beside it
  (64), as each names one exit. `auto` is no member's name: `net add auto`
  is refused (64).
- **The words of a refusal** go to the operator in the channel, and on the
  node's lines: `github.com:22 resolves to 10.0.0.1, which is not a public
  address, and no range of the exit's --routes holds it`, or the policy's
  `no rule of the net home's policy (serial 6) lets b reach exit:gw`.
- **`--exit NAME`** of `podssh ssh`, `cp`, `scp` and `sftp`: the road to the
  first hop (the destination, or the first host of `-J`, with its
  `HostName` and port) starts at the exit NAME, a member of the net and the
  label of its pair here. `ssh` races the node's roads as for `node://NAME`
  and resumes on any; the copies take the pair's road. The host key is the
  host's, under its own name. It goes with no `node://`, `iroh:`, `derp:`,
  `cf://`, `iap://` or `eice://` destination, no `--direct`, `-4`, `-6` or
  `--no-e2e`, and no road of another server (64).
- **`podssh proxy --exit NAME HOST PORT`** carries the pipe from the exit,
  with no relay host and no other server's road (64); stdout gets no byte
  before the node reached the target. **`podssh pipe --exit NAME`** starts
  each `relay:HOST:PORT`, and each `relay:%h:%p` of `http-listen:`, at the
  exit; with no `relay:` address it is refused (64).
- **`podssh exit NAME --listen ADDR:PORT`**: a local proxy, one port for
  SOCKS5, SOCKS4a and HTTP CONNECT, told apart by the first byte; each
  connection is one session to the exit over its pair's road, and a client
  hears its success only once the node reached its target, else the
  refusal of its protocol (SOCKS 2 or HTTP 403 for a refusal; SOCKS 5 or
  HTTP 502 for a target out of reach; SOCKS 1 or HTTP 502 for a road that
  failed). The listener is one that the user asks for (Q1): on a loopback
  address alone, as its SOCKS takes no credentials; `PODSSH_LISTEN=no`
  refuses it (78), a refused bind is 77. 32 connections at once; `-q`
  drops the line of each. It runs until Ctrl-C or SIGTERM (0). `curl
  --proxy socks5h://127.0.0.1:1080 URL` sends the name, which the exit
  resolves.
- **The exit over a carrier** (T-596, GitHub #124). `podssh node NAME
  --exit --carrier ADDR` lends its egress on T-595's road, a stream that
  exists already, and `podssh exit NAME --listen ADDR:PORT --carrier ADDR`
  is its client at the stream's other end, with no relay and no pair: so a
  host whose one channel is the exec channel of a platform's own SSH gets
  egress through that channel's other end. The issue's case, at the end
  with egress: `podssh node gw --exit --carrier 'exec:ssh -T sandbox podssh
  exit gw --listen 127.0.0.1:1080 --carrier stdio'`, then
  `HTTPS_PROXY=http://127.0.0.1:1080` in the sandbox. The net's rule of the
  exit holds as on each road: a member's key, and a rule to `exit:NAME` or
  a range; the stream is no door to the egress. `exit --carrier` takes
  `stdio` (or `-`), as nothing else of it reads stdin or writes stdout,
  `fd:N` and `exec:CMD`; it starts the stream with the proxy
  (`crates/podssh-cli/src/exit/listen.rs`), as the node drops a stream that
  answers nothing for 30 s, and each connection is a leg of the one stream
  (`crates/podssh-cli/src/exit/open.rs`). A stream of `stdio` or `fd:N` has
  one life: when its node leaves, the proxy says so and ends (0); one of
  `exec:` is started again for the next connection. Ctrl-C closes the
  stream with 1000, which ends the node (0). `--pair-file`, `--relay-addr`
  and `--ca-file` with it, and `stdio` on a terminal, are usage errors
  (64).
- **`--exit NAME --carrier ADDR` of `ssh`, `proxy` and `pipe`** (T-614,
  the operator's ruling Q90). Each takes the exit over a carrier itself, as
  `exit --listen` does: the command starts the stream (`exec:CMD`) or was
  given it (`fd:N`), serves the relay role's side of it, and each of its
  sessions is a leg of that one stream whose channel's word is the target,
  so that the node at the other end dials it from its own host by the net's
  rule; at the end the node hears the Close, and the program of `exec:`
  ends. `stdio` is refused (64), as each one's stdin and stdout are its
  session's or its pipe's; so the closed host of GitHub #124, whose end with
  egress starts the channel, keeps `exit --listen --carrier stdio`, and the
  three serve a host that starts the channel itself, as `podssh ssh --exit
  gw --carrier 'exec:ssh -T gateway podssh node gw --exit --carrier stdio'
  user@host.example`. `ssh` resolves the exit to the node's transport with
  the carrier as its one road (`crates/podssh-cli/src/ssh/exit_road.rs`):
  no other road races it, a flag of another road is refused in the
  carrier's words (64), and the host key is the host's; `cp`, `scp` and
  `sftp` take it too, as they share the resolver. `proxy --exit NAME
  --carrier ADDR HOST PORT` gives the stream to the exit's session
  (`crates/podssh-cli/src/exit/open.rs`), with no `--relay-addr` or
  `--ca-file` (64). `pipe --exit NAME --carrier ADDR` starts each `relay:`
  side, and each `relay:%h:%p` of `http-listen:`, at the node of the
  stream; a `node:` side beside it is refused (64), as one node is at the
  other end of a stream.

## `podssh funnel`

`podssh man funnel` gives the command (T-180): a local HTTP service at a
public `https://` name, through a quick tunnel that podssh makes itself,
whose TLS ends at Cloudflare's edge. The URL is the one line on stdout,
once the edge registered the tunnel.

- **`funnel TARGET --opentunnel` publishes through OpenTunnel** (T-532,
  drafted 2026-11-14), whose TLS ends at this host
  (`crates/podssh-cli/src/funnel_opentunnel.rs`). The funnel's tunnel is
  made and kept as a node's is (T-530), under the label `-funnel`
  (`opentunnel-HOST--funnel.json`), which no node's name can be, as none
  starts with `-`: one tunnel for this host's funnels. Its bridge claims the
  route `@`, the tunnel's own name, so the URL is `https://ID.DOMAIN/`, the
  name that the service gave (`opentunnel.xyz`'s from `pod-services`, or the
  service of `PODSSH_OPENTUNNEL`), on stdout once the bridge attached. Each
  visitor's TLS ends here with the tunnel's certificate, offering
  `http/1.1` alone, as podssh-ws serves no HTTP/2; the connection is then
  T-180's origin on the visitor's own connection
  (`Funnel::on_own_connections`): the request's head to TARGET with
  `Connection: close`, its body as bytes, the answer as TARGET framed it
  (a chunked one in its chunks) with `Connection: close`, and a WebSocket's
  upgrade and its frames untouched. stderr says "TLS ends at this host;
  OpenTunnel sees the names, the times and the sizes." No `--allow`: the
  URL is public. `--opentunnel` with `--tunnel-token-file` or `--warp` is
  64; with `PODSSH_OPENTUNNEL=no` it is 64 too.
- **A funnel that the quick tunnel cannot carry takes it unasked** (the
  operator's ruling Q76): with no token file, when the quick tunnel's API
  does not answer or refuses, or no road reaches port 7844 of the edge, or
  the edge refuses the tunnel, the funnel says why and serves the
  OpenTunnel road, its first tunnel within 20 s. `PODSSH_OPENTUNNEL=no`
  turns that off, and the quick tunnel's refusal stands.

## `podssh pipe`

`podssh man pipe` gives the command (T-174). The rules behind it:

- **No listener unless one side asks for one.** `podssh pipe A B` joins
  two byte streams that exist already: stdin and stdout (`-` or `stdio`), a
  descriptor that the caller opened (`fd:N`, 3 or more, on Unix), a program
  (`exec:CMD`), or a road (T-175): `relay:HOST:PORT`, `tcp:HOST:PORT`,
  `ssh:[USER@]HOP[,HOP...],HOST:PORT`, `node:NAME`, `udp:node:NAME` (T-168)
  and `iroh:TICKET`; or a local socket (T-176), `unix-connect:PATH`; or a
  serial line (T-181), `serial:PATH[,BAUD]`; or, on one side at most, a
  listener (T-177): `unix-listen:PATH` or `tcp-listen:[ADDR:]PORT`, an
  HTTP CONNECT proxy (T-367), `http-listen:`, or a WebSocket server
  (T-368), `ws-listen:`; or a WebSocket by its URL (T-368), `ws://` or
  `wss://`. Both addresses are checked before anything starts; an unknown
  kind is a usage error (64) that lists the kinds, from the one table
  (`KINDS` of `pipe/address.rs`) that `podssh pipe --help` lists under A,
  with the usage `podssh pipe [OPTIONS] A B` (T-916).
- **A signal ends a program's pipe, and the program with it** (T-913). In
  a pipe that does not listen, with an `exec:` side, SIGINT, SIGTERM and
  SIGHUP are taken: the program gets the same signal and 10 s to exit, the
  wait of a program beside `udp:node:`; one still there is killed
  (SIGKILL). One line says which, and podssh exits 128 + N. podssh died of
  the signal before, and left its program running with no parent: a
  service of `--install` that its manager stopped kept its program. On
  Windows the console gives Ctrl-C and Ctrl-Break to the program itself;
  podssh ends it (TerminateProcess) after 10 s, and exits 130. A listening
  side keeps its own rule of signals.
- **A listener only when asked, and only where a probe allows it** (the
  operator's ruling of 2026-10-08). `PODSSH_LISTEN=no` turns listening off:
  a listening address then exits 78 before any bind. The bind itself is
  the probe: a host that refuses it gives 77, and the line names the error
  and the addresses that need no listener; another failure gives 69.
  `unix-listen:PATH` takes the names of `unix-connect:`; a socket's file is
  made mode 0600 (umask 0177, as ssh-agent makes its socket), and a client
  of another user is closed before a byte passes (`SO_PEERCRED`, or on
  Windows the user of the client's process token), which also guards
  `@NAME`, which has no file. `tcp-listen:PORT` listens on 127.0.0.1 and
  `tcp-listen:ADDR:PORT` on an IP address of this host (`[::1]`, or
  `localhost`); a TCP port takes each user of this host, and other hosts
  too when ADDR is not loopback, and podssh says which; port 0 asks the
  system for a free port, and the line names it. The first client is
  joined to a new instance of the other side, which opens only then; the
  listener closes, and its file goes, as soon as the client connects, and
  the pipe ends with that session's status. `--keep-listening` takes each
  client in turn, 8 at once, each with its own instance of the other side
  (a new relay session, a new program), until SIGINT or SIGTERM. A signal
  removes the socket's file, and podssh exits with 128 and its number. A
  path that is a file and not a socket is kept (64); a socket that answers
  is another program's (69); one that nobody serves is replaced. A named
  pipe has no half-close: its listening side closes it at the end of its
  input, and the client reads the rest, then its end.
- **An HTTP CONNECT proxy, for a program that knows only `HTTPS_PROXY`**
  (T-367, GitHub #75). `http-listen:[ADDR:]PORT` listens as `tcp-listen:`
  does, and `http-listen:PATH` (a path with a `/`, or `@NAME`) as
  `unix-listen:` does, by the same rules and the same probe. Its other side
  names its target `%h:%p`, once and last (or none, as the next item says),
  as `ProxyCommand` names the host and the port: `relay:%h:%p`, `tcp:%h:%p` or
  `ssh:[USER@]HOP[,HOP...],%h:%p`; another side exits 64, and so does
  `%h:%p` beside a side that is not a proxy. A proxy takes each client, 32
  at once (a program opens a connection for each host, npm up to 15 at a
  time), and each request opens a road of its own, until SIGINT or SIGTERM;
  its first line names the value of `HTTPS_PROXY`. A request's head is read
  within 16 KiB and 30 s (431 and 408 past them), by the reader of requests
  of podssh-ws (`http::request`), which refuses a head that two readers
  could read two ways (400): a bare CR, a space before a header's colon, a
  folded line. The request is HTTP/1.1 or HTTP/1.0, as many clients send
  CONNECT in HTTP/1.0 (T-915); another version of HTTP is 505, and a line
  with no version 400. Then, in this order: the credentials, when
  `--proxy-auth-file FILE` names some (407 with `Proxy-Authenticate:
  Basic`); the method, CONNECT alone (405 with `Allow: CONNECT`; a request
  in absolute form, `GET http://...`, too); and the target, `HOST:PORT` or
  `[IPV6]:PORT`, checked as each target is (400). Nothing is dialed for a
  request that is refused. Then the road opens with the target, and only
  then does the client hear `200 Connection Established`, so that it learns
  whether the target was reached, as `-D` answers: a refusal of a policy is
  403 with its words (the relay's `not in the ALLOW list`, an upstream
  proxy's 403, an SSH server's administratively prohibited), a dial past
  its limit 504, and another failure 502 with its reason, in the status line
  and in the body. The bytes that a client sends after its CONNECT go to
  the road once it is open. `--proxy-auth-file` names a private file (read
  as a pair's file is: this user's, which nobody else can read; else 78) of
  lines `USER:PASSWORD`, `#` for a comment; a client gives one in
  `Proxy-Authorization: Basic`, and podssh keeps only the SHA-256 of each,
  compared in constant time. A port on an address that is not loopback
  needs the file (64): scanners find an open proxy, and each request would
  spend this host's road. With `ssh:`, each request logs in anew; `podssh
  ssh -D` keeps one connection for many SOCKS clients.
- **A proxy's other side with no target** (T-483, GitHub #93). A side with
  no `%h` and no `%p` is read with its target: `ssh:HOP[,HOP...]` takes
  `,%h:%p` at its end, and `relay` and `tcp`, with a colon or none, take
  `:%h:%p`; one line says the reading before the proxy listens
  (`http-listen: ssh:me@bastion is read as ssh:me@bastion,%h:%p: each
  CONNECT's target is reached from the last hop`). Each word of `ssh:` is a
  hop, as a proxy has no fixed target: `ssh:me@bastion,db:5432` logs in to
  `db:5432` from `bastion`, which the line shows, and a hop that is no SSH
  server fails at its login. A side of another kind (`exec:`, `stdio`,
  `node:`, a socket, a listener) exits 64 with why first: each CONNECT
  names its own target, which that side does not take. `pipe --help` shows
  the proxy of an SSH server on a port with curl as its client: curl
  reaches a proxy over TCP, as its `--unix-socket` makes `--proxy` of no
  effect, so `http-listen:PATH` needs a client that speaks to a proxy at a
  socket.
- **A WebSocket by its URL, with no token** (T-368, GitHub #76).
  `wss://HOST[:PORT]/PATH` and `ws://HOST[:PORT]/PATH`, the URL as a user
  copies it for websocat (the form `wss:HOST:PORT/PATH` is refused with the
  URL's, 64): TLS checked for HOST with podssh's trust and `--ca-file`, or
  plain TCP, through `HTTPS_PROXY` as each road. The dial of podssh-ws
  (`podssh_ws::url`) sends no `X-Relay-Token`, no `Origin`, no subprotocol
  and no extension; the path and its query are the user's, sent as written
  but for a byte that is not ASCII (percent-encoded), and CR, LF, a space
  and a control character are refused (64), as is a user or a password in
  the URL, as a credential does not go in a URL. `ws:` is in the clear, as
  `tcp:` is: the rule of `plain-ws` is for the relay's token, which never
  goes on this road. podssh's lines show the URL without its query. Bytes
  go out in binary frames of 32 KiB at most; text and binary frames come
  in as bytes. At the end of this side's input podssh sends a Close 1000,
  and what the other end sends before its own Close still comes (RFC 6455
  section 5.5.1); the other end's Close is answered at once and ends the
  pipe, and a code other than 1000 gives its code and its reason on stderr
  and 69. Pings every 10 s find a link that died, as on the relay's road.
  A refused upgrade gives its status: 77 for 401 and 403, 69 else.
  **Cloudflare Access (T-718).** `--access-host HOST` (repeatable, a list
  too; or `AccessHost` lines of the settings, which add up; the flags beat
  the file) names a host for the credentials of Access: a side to HOST
  sends `Cf-Access-Client-Id` and `Cf-Access-Client-Secret` (and
  `Cf-Access-Token` when one is set) in the upgrade, from the variables or
  the files of `PODSSH_CF_ACCESS_CLIENT_ID_FILE` and
  `PODSSH_CF_ACCESS_CLIENT_SECRET_FILE`; no other host gets them. `ws:`
  carries them to the loopback alone (64 else); a flag that names no side
  is 64, and a named side with no credential 78. The request is built in
  memory that is wiped, and a refusal that quotes a value has it masked;
  a 401 or 403 also names the variables.
- **A WebSocket server** (T-368). `ws-listen:[ADDR:]PORT` and
  `ws-listen:PATH` listen by the rules of `tcp-listen:` and `unix-listen:`
  (the same probe, `PODSSH_LISTEN`, the mode 0600 and the peer's user), and
  each client is joined to the other side as given: the request names no
  target, as podssh is no public forwarder. A client's request is read as
  `http-listen:` reads one, and checked as RFC 6455 section 4.2.1 asks (GET
  405, HTTP/1.1 and a Host 400, `Upgrade: websocket` and `Connection:
  Upgrade` 426, version 13 426 with `Sec-WebSocket-Version: 13`, a key of 16
  bytes 400); a request with an `Origin` is a browser's and gets 403, so
  that a page that the user opens cannot reach the other side. The other
  side opens next, and the client hears `101` with `Sec-WebSocket-Accept`
  once it is open, or 502. Then podssh writes frames as a server, unmasked,
  and takes only masked ones: an unmasked frame of the client closes the
  session with 1002. One client by default, the first whose upgrade is
  good (a refused request is no session); `--keep-listening` takes each in
  turn. No `wss-listen:`: a server of TLS would need a certificate and a
  key of the user's.
- **A page for a visit to a WebSocket server** (T-639, GitHub #137).
  `--cover DIR` gives `ws-listen:` a page for a request that asks for no
  upgrade (no `Upgrade: websocket` with `Connection: Upgrade`), as a
  browser's visit, in place of the 426 that names the protocol: a `GET` or
  `HEAD` gets the file of DIR that its path names (its query set aside),
  typed by its name, with `X-Content-Type-Options: nosniff`, and
  `index.html` for `/` and for a directory, which is never listed; 404 when
  there is none, the same for each path. The path is walked under DIR part
  by part, each part percent-decoded: `..`, a name that starts with `.`
  (`.git`, `.env`), a `/`, `\`, `:` or NUL inside a part, and a `%` that is
  no escape give 404; then the file is resolved, links and all, and served
  only while it is still under DIR, a regular file of 1 MiB at most, opened
  with no link followed and checked again on its handle. Another method
  gets 405 with `Allow: GET, HEAD`, and a request of HTTP/1.1 with no
  `Host` 400. A page is no session: its connection closes after it, the
  listener waits for the next client, and only an upgrade opens the other
  side, with the refusals of the item above (an `Origin` among them). DIR
  is resolved at the start: one that is no directory exits 64, and so does
  `--cover` with no `ws-listen:` side. The relay role takes no cover: its
  404 is its contract's.
- **An upgrade with no key, for a client of WebTunnel's shape** (T-645,
  GitHub #143). `--raw-upgrade` lets `ws-listen:` answer the request that
  podssh's own WebTunnel client sends (T-385): `GET` with a `Host`,
  `Upgrade: websocket` and `Connection: Upgrade`, and no
  `Sec-WebSocket-Key` and no version. The checks of
  `podssh_ws::server::check_upgrade_or_raw` run in this order: the method
  (405), HTTP/1.1 and a `Host` (400), the two tokens (426), as for a framed
  client; then the key decides, before the version: a request with a key is
  framed, with the version (426) and the key's 16 bytes (400) checked as
  without the flag, so a broken client is never carried raw, and only a
  request with no key at all is the raw form; then an `Origin` is 403 in
  both, so that a page cannot reach the other side. The other side opens,
  then the client hears `101 Switching Protocols` with the two headers and
  no `Sec-WebSocket-Accept` (502 when the other side did not open), and its
  bytes go both ways as `tcp-listen:` carries them, the ones that it sent
  after its request first, with a half-close passed on: no frames, so no
  close code, no Ping and no idle bound; TCP alone finds a path that died.
  Without the flag a request with no key gets 426, as before, and the relay
  role's roads keep `check_upgrade`, whose contract is framed. What the flag
  admits: each program that can send such a `GET` reaches the other side,
  as at `tcp-listen:`, which checks nothing; `ws-listen:` has no
  authentication either way, and the key of RFC 6455 is no credential. A
  browser cannot send the two tokens from a page's `fetch`, and its
  WebSocket sends a key and an `Origin`, which is refused. No TLS on
  `ws-listen:`: a client of `https://` needs a front that ends TLS before
  it. `--raw-upgrade` with no `ws-listen:` side exits 64.
- **A local socket, by its name.** `unix-connect:PATH` connects, which the
  rule of no listener allows; `@NAME` is Linux's abstract namespace. A name
  that does not fit a socket's address is refused first (64). A missing
  socket, or one that nobody serves, exits 69, and one that this user may
  not use 77; each line names the path and the error. On Windows, a
  `\\.\pipe\` path is a named pipe, and another path an AF_UNIX socket
  (Windows 10 1803 and later), each tried when the pipe starts: where one
  fails, the line says why (the operator's ruling of 2026-10-08).
- **The roads, as the other commands take them.** `relay:` is what
  `podssh proxy` carries: since T-175, proxy runs the pipe of `stdio` and
  `relay:`, with its words and codes. `tcp:` dials as `ssh --direct` does.
  The hops of `ssh:` log in as `podssh ssh` does, with `-i`, `-o`
  (a keyword of a session, such as `RequestTTY`, is refused) and `--direct`;
  `node:` takes the pair of the label or of `--pair-file`; `iroh:` the key
  of `--iroh-key` and the relays of `--iroh-relay`.
- **`--ConnectTimeout SECONDS` bounds the open of a `node:` or `relay:`
  side** (T-589), as `operator` and `proxy` bound theirs, the other side's
  open with it. Its id is `ssh`'s, so each hop of an `ssh:` side takes it as
  its own ConnectTimeout too, and alone where no side is `node:` or
  `relay:`. A listening side refuses it (64), as each client opens a road
  long after the start, and so does a pipe with no `node:`, `relay:` or
  `ssh:` side. `--timeout DURATION` is another name of it (T-613), with the
  same refusals, and is each `ssh:` hop's ConnectTimeout too, in whole
  seconds; `PODSSH_TIMEOUT` bounds the open of a `node:` or `relay:` side
  where no side listens, and refuses no pipe and is no hop's ConnectTimeout,
  as it bounds whole runs of other commands.
- **`--no-resume` ends the session of each `node:`, `udp:node:` and
  `iroh:` side with its link** (T-612), as `operator --no-resume` does
  (above), for each client of a listening side too; a pipe with none of
  those sides refuses it (64).
- **A serial line is a stream too** (the operator's ruling of 2026-10-08,
  T-181). `serial:PATH[,BAUD]` opens a device such as `/dev/ttyUSB0` at
  BAUD, one of the 22 speeds that Linux names from 1200 to 4000000 (115200
  when none is given), each listed in the manual from the table `BAUDS`, which
  a test holds to the manual's list (T-917), with 8 data bits, no parity, 1 stop bit and no flow
  control, in raw mode, with the modem's lines ignored; the text after the
  last comma is BAUD. The attempt is the probe: a path that is not a
  character device, or one that is no terminal (`/dev/null`), exits 64;
  an open that this user may not make exits 77, and the line gives the
  device's mode, uid and gid, as podssh assumes no group such as
  `dialout`; another failure exits 69 with the error. The open has
  `O_NOCTTY` and `O_NONBLOCK`, so it never takes a controlling terminal
  nor waits for a carrier; `TIOCEXCL` then holds the line alone. Its
  settings are saved first and go back on each way out: when the pipe
  ends, at SIGINT and SIGTERM (130 and 143), and in the panic hook. A
  line has no half-close and no end: the end of the other side's input
  leaves it open, and the pipe ends when the other side ends it, at a
  signal, or when the device fails (a read or a write that fails, 69).
  On Windows, `serial:COM3` exits 64: a COM port is not built yet.
- **No shell.** `exec:` splits its words with single and double quotes
  only, as podssh assumes no shell; `exec:sh -c 'CMD'` names one. The child
  gets one end of a socketpair as its stdin and stdout, so that the end of
  its input is a half-close, or two pipes where a socketpair is refused (a
  sandbox's seccomp) and on Windows. Its stderr is podssh's.
- **Half-close, as `podssh proxy` does.** When one side's input ends, the
  other side's write half is shut, and the other direction goes on: a reply
  still comes back. `tcp:`, `ssh:` and `unix-connect:` pass it on as TCP,
  SSH and a socket do; `relay:` sends the relay's Close, its one half-close
  (T-1018), and the target's bytes come until it closes or is quiet 15 s;
  `node:` and `iroh:` end their session, as they ask the layer for no end
  of one direction (`podssh proxy` alone does, T-632). A writer whose reader is gone ends the pipe; a
  program that exited after its output ended ends it too, and so does a
  road that ended, as the other side's input may never end. podssh waits
  for each program, as a shell does.
- **UDP through a node, with no UDP here** (T-168). `udp:node:NAME` is the
  session to the node of the pair under NAME, whose TARGET is
  `udp:HOST:PORT`: this host sends no UDP and binds nothing, and the relay
  carries TCP. In the session, each datagram is its length (two bytes,
  big-endian) then its bytes, 65,507 at most, one flow for each session;
  the other side gives and takes that framing on stdin and stdout, a
  descriptor or a socket. A length over 65,507 is refused (65), with the
  reason. `exec:` beside it gets one end of an AF_UNIX `SOCK_DGRAM`
  socketpair as its stdin and stdout on Unix, which needs no bind: each
  send is one datagram at the target and each receive one answer, and a
  datagram over 65,507 bytes is counted and dropped. Where the socketpair
  is refused, and on Windows, which has none, its stdin and stdout carry
  the framing, and a line says so where it was refused. The node's session
  is opened first, so a program does not start when it fails. The session
  has no half-close, so after the end of this side's input it waits for
  answers until none came for 5 s. A datagram socket has no end of input:
  when the other side ends, the program gets 10 s to exit, then SIGTERM,
  then 10 s more and SIGKILL; its status is the pipe's. `udp:HOST:PORT`
  here is a usage error (64) that names the node's form. A local UDP
  listener is not made.
- **The exit status.** A road that failed gives it, as `podssh proxy` gives
  it: 69 for a road out of reach, 77 for a refusal (the relay, a proxy, a
  host key, a login) and 78 for a setting that cannot be used; 65 for a
  stream of `udp:` that is not its framing. A read of a side that failed
  (a socket that was reset) is no end of its input: one line names the
  side and the bytes carried before it, and the status is 69 (T-465).
  Else the program's, B's when
  both are programs, 128 + N for a signal, 127 for a program that is not
  found and 126 for one that cannot run; with neither, 0.

## `podssh agent`

An SSH agent inside podssh (T-034), for a host with no `ssh-agent` and no
OpenSSH program that runs; one binary, as the operator ruled (Q5).

- `podssh agent` serves the agent protocol (russh's agent server) until
  SIGINT, SIGTERM or SIGHUP, and stays in the foreground: start it with
  `&`. It prints `SSH_AUTH_SOCK=PATH; export SSH_AUTH_SOCK;` and
  `echo Agent pid N;`, as `ssh-agent -s` does. The socket is `agent.sock`
  in a new directory of mode 0700 in `XDG_RUNTIME_DIR` or the temporary
  directory, made mode 0600; a client of another uid is closed; both go at
  the end. On Windows it is the named pipe
  `\\.\pipe\podssh-agent-USER-PID`, which takes only processes of this
  user. `--socket PATH` names another place. It binds through the listener
  of `podssh pipe`: `PODSSH_LISTEN=no` refuses it (78), and a host that
  refuses the bind gets the reason and the ways with no agent: key files
  with `-i`, whose passphrase is asked on the terminal or through
  `SSH_ASKPASS`.
- `podssh agent add FILE...` sends each key, and `FILE-cert.pub` when it
  certifies that key (as `ssh-add`; another key's gets a line, no failure),
  its passphrase asked on the
  terminal or through `SSH_ASKPASS` (`-t SECONDS`, `--lifetime`: they
  leave after that); `list` writes a line for each key as `ssh-add -l`
  does (1 when there is none); `remove FILE...` (the key and `FILE-cert.pub`, as `ssh-add -d`) or `remove --all`; `lock`
  (the password asked twice) and `unlock`. They talk to the agent of
  `SSH_AUTH_SOCK`, so they work with OpenSSH's agent too, and OpenSSH's
  `ssh` and `ssh-add` work with podssh's.
- Keys stay in the agent's memory only. A key added for a confirmation of
  each use (`ssh-add -c`) is refused as it is added: nobody can confirm one,
  and russh's agent server would sign with it unasked (T-284). russh's
  agent keeps no comment of a key, so `list` shows the size, the
  fingerprint and the type. podssh agent keeps no RSA key (T-257): russh's
  agent server would sign with it through the `rsa` crate, which is not
  constant-time, so `podssh agent add` of an RSA key fails with the reason
  in the user's words ("its RSA signing is not constant-time: use an Ed25519
  key, or OpenSSH's ssh-agent", exit 69, T-969); OpenSSH's `ssh-agent`
  keeps one.
- A certificate that `ssh-add KEY` gives with `KEY-cert.pub` (T-963) is
  kept under the certificate's blob, as OpenSSH's agent keeps it: the
  identities answer lists the certificate whole, a sign request that names
  it signs with its key, and `remove` by it removes it. russh's agent
  server read such a request as an opaque key whose blob wrapped the
  certificate in a second string, and each listing failed until
  `ssh-add -D` (russh's patch `0016-agent-certificates.patch`). `list`
  names its type with `-CERT`, as `ssh-add -l` writes `(ECDSA-CERT)`.
- A locked agent (T-964): podssh's refuses the list, and `list` says that
  it may be locked (69), never that it holds no key; `remove --all` sends
  the one request of `ssh-add -D`, which a locked agent refuses (69).
  OpenSSH's locked agent lists no key, as `ssh-add -l` shows.
- The codes of `podssh agent` (T-969): 65 a key file that is no key, or
  lock passwords that differ; 66 a key file missing or unreadable, or no
  passphrase or password came; 69 no agent answers, or it refused a key, a
  list, a removal or a lock; 77 a wrong passphrase or lock password; 78
  nothing to ask on (no terminal and no `SSH_ASKPASS` that runs). An empty
  `--socket` is a usage error (64).
- A key of a security key (T-229) is kept by the front of the agent, as
  russh's agent server cannot sign with one: `podssh agent add` and
  OpenSSH's `ssh-add` give it (with the constraint
  `sk-provider@openssh.com`, which names OpenSSH's helper; podssh reaches
  the device its own way, whatever it names), `list` and `ssh-add -l` show
  it with its comment, and a signature with it goes to the device. The
  agent says the touch on its own stderr, and `podssh ssh` says it too. A
  key made with `verify-required` gets its PIN only through `SSH_ASKPASS`
  with `SSH_ASKPASS_REQUIRE=force`: the agent runs in the background, where
  a read of the terminal would stop it. With no device, the agent answers
  FAILURE and says why on its stderr.
- A store of credentials (T-228): `podssh agent add-password
  [USER@]HOST[:PORT]` keeps a server's password, under the user, host and
  port that `podssh ssh` logs in with (its ssh_config read), and
  `add-passphrase FILE` the passphrase of a key file that the agent does not
  hold, once it opens the file. The secret comes from stdin when stdin is no
  terminal, else from the terminal or `SSH_ASKPASS`; never from the command
  line. `-t SECONDS` ends it. Only podssh's agent keeps them, in its memory,
  and tells them to its own user only. `podssh ssh` asks the agent of
  `SSH_AUTH_SOCK` (none with `IdentityAgent none`) before each prompt for a
  key file's passphrase, a password, or the password that keyboard-interactive
  asks for with one prompt with no echo; `BatchMode` forbids the prompt, not
  the question. A secret that a server or a key file refuses is forgotten,
  and never tried twice. `-v` names where a secret came from, never its
  value; `podssh doctor` says how many the agent keeps, never which; a
  locked agent tells none.
- The agent protocol carries them in its extension message (27,
  draft-miller-ssh-agent, section 3.8), under these names, which podssh
  agent answers before russh's server: `store@podssh` (kind, name, secret,
  a lifetime in seconds or 0), `lookup@podssh` (kind, name: SUCCESS, a
  byte 1 and the secret, or a byte 0), `forget@podssh` (kind, name) and
  `count@podssh` (SUCCESS and a count). A kind is `password`, whose name is
  `USER@HOST:PORT`, the host in lower case, or `passphrase`, whose name is
  the key file's absolute path. Another agent answers FAILURE or
  EXTENSION_FAILURE (28), or closes the connection: podssh reads each as an
  agent with no store, and goes on to the prompt. On Windows, with no
  `SSH_AUTH_SOCK` and no OpenSSH agent, podssh asks Pageant only when its
  window is there.
- Exit codes: 0; 1 (`list`, no key); 64 a usage error; 65 a passphrase
  that does not open its file, or a file that needs none; 66 a key file
  that cannot be read, or no secret came; 69 no agent answers at
  `SSH_AUTH_SOCK`, or it keeps no passwords; 70 the agent refused a
  request; 73 the agent's directory could not be made; 77 a passphrase or
  password that was wrong or did not come; 78 `PODSSH_LISTEN=no`; 129, 130
  or 143 at the signal that ends the agent.

## `podssh chat`

`podssh man chat` gives the command, and [irc.md](irc.md) the protocol. The
rules behind it:

- **Two podssh ends, one road.** One side waits, `chat --listen NAME`, as
  the node of the pair NAME; the other reaches it, `chat NAME` (or
  `node:NAME`, `node://NAME`), as its operator. With `--iroh`, the side that
  waits serves the iroh road too, as `node --iroh` does, and the other
  reaches its ticket, `chat iroh:TICKET`. A rendezvous where both sides dial
  lost: the relay's contract has none.
- **Always the channel.** Chat runs the end-to-end channel of T-088 with the
  keys of T-087, and has no `--no-e2e`: the relay never reads a message.
  The flags of the keys are those of `node` (`--key`, `--ephemeral-key`,
  `--allow`) at the side that waits, and of `operator` (`--client-key`,
  `--node-key`) at the side that reaches; a flag of the other side is a
  usage error.
- **Lines in, lines out.** stdin and stdout carry lines, so that a script or
  an agent can talk; there is no TUI. A line that starts with `/` is a
  command, and `//` sends a literal `/`. Notices go to stderr, and
  `--jsonl` puts each event on stdout as one JSON object.
- **A file only once accepted.** `/accept`, or `--accept-dir` for a script,
  is the only way a file is written, under a temporary name, checked
  against its SHA-256, then given its name, never over a file that is there.
- **The one thing of a script.** `--send`, `--sendfile` and `--file` each
  give a run its one thing, and at most one is given. `--timeout` is
  required with no terminal: a run that waits for a peer has nobody to stop
  it.
- **A listener that stays.** The end of stdin ends a listener once each line
  went, which `--listen NAME < lines` relies on; so a listener that a
  service or an agent starts with stdin at `/dev/null` leaves as its first
  peer comes, and its end says that stdin ended (`input-ended` in
  `--jsonl`). `--linger` (T-489) keeps it: the end of stdin ends no
  conversation, and the listener waits for the next peer until `--timeout`,
  a signal or `/quit`; the `--timeout` is then the run's planned end, with
  exit 0 when each message went. A flag with no value, as `--timeout`
  bounds the run already; it opens no socket, as the listener connects out
  to the relay. With `--send` or `--file`, which end the run once done, it
  is a usage error.
- **IRC second.** `--irc SERVER` talks in a channel of a network, with TLS
  inside the relay stream unless `--irc-plaintext` names the risk, and over
  TCP with `--direct`, as `ssh --direct`; the flags of the roads' keys do
  not go with it, and PEER is the channel. The server and each user of the
  channel read the messages; a file goes between two nicks alone.
- **Nothing lost unsaid.** A message that the peer did not acknowledge is
  said when its conversation ends, and the exit is then 69. The lines that
  wait for a peer stay in memory, 1000 lines or 1 MiB at most.

## `podssh play`

`podssh play [OPTIONS] FILE` (T-033) writes the output of a recording again,
on stdout, with its timing: a file of `podssh ssh --record`, or another
asciicast v2 file. `--speed FACTOR` plays it faster or slower, and
`--idle-limit SECONDS` cuts each wait to that many seconds, as the file's
`idle_time_limit` does when it has one. An event of another kind than
output (`r`, `i`, `m`) is passed over. A file of another version, and a
line that is no event, are refused (exit 1, the line named), and so is an
event whose time is below 0 (T-984), or too large to wait for (T-1058). An event whose time is before the
latest one's plays at once, as asciinema's player plays it, and the clock
goes on from the latest. A `--speed` so small that one second would wait past any clock is a usage error (64), and a wait that no clock can keep is a bad line (exit 1, T-1057); a missing
FILE and a bad value are usage errors (64). The name is not `replay`, which
is one edit from `relay` and would confuse the suggestion of a mistyped
command. A recording sends its control sequences to the terminal again:
play only a file that you trust.

## `podssh config`

The formats of `import` are one table (`config_import::FORMATS`, T-973):
`ansible`, `putty`, `mobaxterm`, `remmina` and `mremoteng`; the help, the
refusal of another word and the readers take it. A file of another program
is refused (65) by each reader: MobaXterm's needs a `[Bookmarks]` section,
and a session file of PuTTY on Unix a `key=value` line.

`podssh config import ansible FILE` (T-047) prints a `Host` block of
`ssh_config` for each host of an Ansible inventory in its INI form (FILE,
or `-` for stdin), and a summary on stderr. It writes no file: you add what
it printed, as `podssh config import ansible hosts.ini >> ~/.ssh/config`.
The inventory is read as Ansible's `ini` plugin reads it, which
`tests/config_import.rs` checks against what Ansible itself made of a
fixture: hosts before any section are ungrouped, `[G:vars]` and
`[G:children]` give a group's variables and children, `host:PORT` gives a
port, and a range names several hosts (`www[01:03]`, `db-[a:c]`,
`n[1:9:2]`). A host's variables are those of `all`, then of its groups from
the farthest parent to the nearest, then its own line's, the later winning.
`ansible_host`, `ansible_port`, `ansible_user` and
`ansible_ssh_private_key_file` give `HostName`, `Port`, `User` and
`IdentityFile`; of a variable and its `ansible_ssh_` name, the latter wins,
as Ansible's ssh connection takes it.
The `-o` options of `ansible_ssh_common_args` and `ansible_ssh_extra_args`,
which Ansible gives to ssh after those, follow as lines of the block, and
`-J` as `ProxyJump`; `ProxyCommand` and the other keywords that run a
command, and each other flag, are named in a comment, with no value.

A password or a passphrase (a variable whose name holds `pass`) is never
imported and never printed: the summary counts it. A host whose
`ansible_connection` is not `ssh` gets a comment and no block. A host name
that a `Host` line cannot hold (a space, `*`, `?`, `!`, `"` or `#`) is refused by
name on stderr. A bad line ends the run with its number (65), and so does
a file that is not UTF-8 text, as each such fault of podssh (T-1052); a
file that cannot be read gives 66.

`podssh config import putty`, `mobaxterm` and `remmina` (T-292), and
`mremoteng` (T-327), read the saved sessions of those programs, and are
tested on exports that each program wrote and that were published under a
license that this repository can hold (`tests/fixtures/sessions/THIRD-PARTY.md`;
mRemoteNG's own test files under the GPL-2.0 by the ruling of Q46,
`tests/fixtures/mremoteng/NOTICE.md`), kept byte for byte:

- **PuTTY**: a `.reg` file of `Software\SimonTatham\PuTTY\Sessions`, as
  `regedit` and `reg export` write it (UTF-16LE with its mark, UTF-8, or the
  ANSI of `REGEDIT4`, the key's name in any case), or the session files of
  PuTTY on Unix, one file or their directory, each name `%XX` escaped.
  `Default Settings` is the template, never a host. `user@host` in
  `HostName` gives `User`, as PuTTY reads it. A `.ppk` key is a comment, as
  ssh cannot read PuTTY's format; an SSH proxy (method 6) is `ProxyJump`;
  `ProxyPassword` is counted; `Environment`, a local proxy command and the
  other proxies are comments with no value.
- **MobaXterm**: an `.mxtsessions` export, or `MobaXterm.ini`. Each line of
  a bookmark is `NAME= #ICON#TYPE%FIELD...`; for SSH (type 0) the fields
  give the host, the port, the user and the gateways (`ProxyJump`), and
  MobaXterm's escapes (`__PIPE__`, `__PTVIRG__` and the others) are undone.
  A command after the login, a proxy and a key path in MobaXterm's own form
  are comments; each entry of `[Passwords]` and `[Sesspass]` is counted.
  The text is UTF-8, else Windows-1252.
- **Remmina**: one `.remmina` profile (a named file is read whatever its name), or each `.remmina` file of a directory; other files in the directory are passed over and named on stderr, and a directory with none exits 66 (T-1064).
  `protocol=SSH` makes a block; `server` (`host`, `host:port`, `[v6]:port`)
  gives `HostName` and `Port`; `name` is the label and `group` the folder.
  Each secret, `.` for the keyring or an encrypted blob, is counted; a value
  of a template such as `%Host%` is no host.
- **mRemoteNG**: `confCons.xml`, or an export of it. Each `Node` of
  `Type="Connection"` is a session in the folders (`Type="Container"`)
  above it; `Protocol="SSH2"` makes a block, `SSH1` and each other protocol
  a comment. A field that a node inherits (`InheritUsername`, `InheritPort`
  and the others, `True` or `true`) comes from the nearest folder above it
  that has its own, as mRemoteNG takes it. `SSHTunnelConnectionName` gives
  `ProxyJump` through the connection of that name, its own tunnel first; a
  tunnel that is no SSH connection of the file, or a loop, is a comment.
  A PuTTY session other than `Default Settings`, and `SSHOptions`, are
  comments with no value. Each password (`Password`, `VNCProxyPassword`,
  `RDGatewayPassword`), encrypted with the user's master password, is
  counted, never decrypted. A file encrypted whole (`FullFileEncryption`)
  is refused by name (65): in mRemoteNG, turn that off and save, or export
  the connections, and import that file.

A session's label becomes the name of its block, each run of characters
that a `Host` line cannot hold made one `-`, with the label itself in a
comment above it, and a second label of the same name gets `-2`. FinalShell
and Termius, and Ansible's YAML, are refused by name (64) until a real export
of each, under such a license, is at hand to test against (T-328):
FinalShell and Termius have no export. Ansible's YAML is the word `ansible-yaml`, or an inventory whose first line that is no comment is `---`, a key at the top (`all:`) or `{` (JSON), given to `ansible`: `FILE:LINE: an inventory in YAML`, 64, with no block (T-1060).

## `podssh mcp`

`podssh mcp` (T-055) is a server of the Model Context Protocol on stdin and
stdout, for an agent whose MCP client starts it: each line of stdin is one
JSON-RPC 2.0 message and each line of stdout one answer, as the protocol's
stdio transport has them, and podssh's own words go to stderr. It serves a
client of the revision 2026-07-28, whose requests name their version in
`_meta` (`server/discover`, `tools/list`, `tools/call`), and one that opens
with `initialize` (the revisions 2025-11-25, 2025-06-18, 2025-03-26 and
2024-11-05; `ping` too). It ends at the end of stdin: the calls then in
flight have 2 s to end, and end with their children after it; SIGTERM,
SIGINT and SIGHUP, or Ctrl-C and the close of the console on Windows, end
them at once. A response of the client (`result` or `error`) gets no
answer; a message with neither and no `method` gets -32600, Invalid
Request, with its id (T-980).

The tools:

- **`ssh_exec`** runs one command on a host: `destination` (`[user@]host`)
  and `command`, and at will `stdin` (text), `timeout_seconds` (1 to 3600,
  default 60) and `host_key_fingerprint`. Its result (`structuredContent`,
  and the same JSON as text) has `exit` (podssh's exit code), `status`,
  `signal`, `end` and `failure` as `--result-file` gives them (T-054),
  `stdout` and `stderr` (at most 1 MiB each; `truncated` says that more
  came; output that is not UTF-8 comes as base64, as its `_encoding` says),
  `timed_out` and `duration_ms`. A status that is not 0 is the command's:
  `isError` is true only when podssh failed, or the limit passed.
- **`status`**, **`doctor`** and **`man`** give the JSON of `podssh
  status` (with a `destination`, which must be allowed), `podssh doctor
  --json` (with `full`, and `quick` since T-511) and `podssh man --json`
  (with a `section`).
- **`health`** and the **`job_`** tools (T-488, GitHub #101), with a host
  allowed: `podssh health --json`; `job_start` (a command in the host's
  tmux, which outlives the call; the result's `id`), `job_list` (`job list
  --json`), `job_log` (a window of the output: `offset`, `max_bytes`, 256
  KiB by default and 1 MiB at most, `next_offset` and `more`; `job log` has
  no offset, so the child keeps the output up to the window's end, 32 MiB
  at most), `job_wait` (`job wait --timeout`, at most `wait_seconds`, under
  a call's limit of that and 30 s; a job that runs on is a result, `ended`
  false, not an error) and `job_stop`. Until `--json` and `--result-file`
  come for those verbs (T-484, T-486), a result is the exit, the streams and
  the fields that the tool reads from them. `health` takes `preflight`, a
  boolean: `podssh health --json --preflight`, with a limit of 180 s when
  the call names none (T-482).
- **`cp_put`** and **`cp_get`** (T-488), with `--allow-dir DIR` too: `podssh
  cp --jsonl` between a path of this host in a DIR and a path of an allowed
  host, each file's SHA-256 checked at both ends, with `recursive` for a
  tree as `cp -r` copies it (a link as a link); `cp_put` takes `content`,
  the bytes of one file in base64 (1 MiB at most), in place of a local
  path. The result has cp's exit, its streams and the objects of its
  `--jsonl` as `events`.
- **The `session_` tools** (T-488), with `--allow-session`:
  `session_start` (`podssh session start` with the options of each child
  below, a pty, and the session's socket in the result), `session_send`
  (the text on the child's stdin, then Enter unless `enter` is false),
  `session_wait` (`idle_seconds`, `match`, `wait_seconds`; `ended_by` is
  `idle`, `match` or `limit`), `session_capture` (`raw` at will) and
  `session_stop`.
- **`--read-only`** and **`--allow-command PATTERN`** (T-731, cfb's A-X-20), for an agent that
  watches a fleet and must not change it: `--read-only` lists no tool that changes a host (`job_start`,
  `job_stop`, `cp_put`, the `session_` tools) and refuses a call of one by name; `ssh_exec` then needs
  `--allow-command`. A pattern is words, the program as typed and `*` for one word; a command matches
  when its words are as many and each the pattern's, and one with a character that the remote shell
  reads as more (`;`, `|`, `&`, `$`, a backtick, quotes, redirections, globs, `\`, a newline) is
  refused, as the shell would run more than the pattern says (`crates/podssh-cli/src/mcp/commands.rs`). A pattern limits `ssh_exec` alone: `job_start` and `session_start` run any command, `session_send` types any text, `cp_put` writes any file; so an agent held to the patterns needs `--read-only` too, and a line on stderr names each tool that a pattern leaves open (T-1062).

**The local side has a gate of its own.** `--allow-host` lets an agent reach
a host, not read the files of this one: no tool read or wrote one before
T-488. So the copies are offered only with `--allow-dir DIR` (repeat it for
more), and a local path of a call is resolved, its links followed, and
refused unless it lies inside a DIR, before any child runs; a relative path
is under the first DIR. A DIR that holds `~/.ssh` or a directory of
podssh's cache, or lies inside one, and the root of the file system, are
refused as the server starts (64), as a copy from them would hand your keys
to the agent; a DIR that is not there is 78. `cp_get` puts a tree only into
a new path, so that each path below it is one that the copy makes, and none
a link made before it.

**Sessions outlive a call.** A session's daemon outlives its call, and would
outlive the server: so the session tools come only with `--allow-session`,
the server drives only the sessions that it started (a name of yours is
refused), and stops each of them as it ends, its stdin's end or a signal,
so that none stays on the host with no owner. A start that the client
cancelled, or that passed its limit, may have started, and is stopped too.

**The risk, and the hosts allowed.** An agent with `ssh_exec` runs commands
on each allowed host as you, with your keys and your `ssh_config`. The words
of a call come from a model, and text that the model read can ask it for a
command or for a host. So `ssh_exec` reaches no host unless
`--allow-host PATTERN` lets it in, and is not offered with none. A pattern
is `[USER@]HOST` with `*` and `?`, as a `Host` line has them; `!PATTERN`
excludes what it matches; a pattern with `USER@` lets in only a destination
that names that user. The host is matched as the call names it, with no
regard to case, before the `HostName` of your configuration: name each
host, or the fewest patterns that hold them. A destination is a host with
no port and no path: they come from your configuration.

Each call runs `podssh ssh` again, as a child with pipes, so that a
session's output never reaches the protocol's stdout and calls run at once
(four, and the others wait); `health`, `job`, `cp` and `session start` get
the same options, but for `-T` and `-e none`, which are `ssh`'s, and none
of them has a `host_key_fingerprint`: a host key that `known_hosts` holds.
The child gets `-o BatchMode=yes` (no prompt,
ever), `-o StrictHostKeyChecking=yes` (a host whose key `known_hosts` does
not hold is refused, unless `host_key_fingerprint` names its key, as
`--host-key-fingerprint` does), `-o ClearAllForwardings=yes`,
`-o ForwardAgent=no`, `-o ForwardX11=no`, `-o ControlMaster=no`,
`-o ControlPath=none`, `-T` and `-e none`, before `-F FILE` and
`--direct` when `podssh mcp` has them: the first value of a keyword holds,
so a file cannot undo these. A call past its limit, or one that the client
cancels (`notifications/cancelled`), ends with its child; a cancelled call
gets no answer.

`podssh mcp` exits 0 at the end of stdin, 64 for a pattern that is not one
(empty, with a space or a comma, or `USER@` with no host) or an
`--allow-dir` of keys, and 78 for a `-F` file or an `--allow-dir` that does
not exist.

`podssh mcp --client-config CLIENT` (T-751, the block "agentanycast 3" of
PodUtils/podnet#438) prints the entry that CLIENT reads to start the server,
and starts none: `claude-desktop`, `cursor` and `gemini` as `{"mcpServers":
{"podssh": {"command", "args"}}}`, `vscode` as `{"servers": {"podssh":
{"type": "stdio", "command", "args"}}}`. The command is this binary's
absolute path; the args are `mcp` and the other flags typed, in the order
typed (T-985), checked as a run checks them, with each directory and `-F` file made
absolute. A line on stderr names where the client's documents say it reads
the entry; nothing is written into a client's file. Another CLIENT is 64.
`tests/mcp_client_config.rs` starts each printed entry and reads its
`tools/list`.

## `podssh serve`

`podssh serve --stdio` (T-107, milestone M5) is podssh's own SSH server
(russh's server, in `crates/podssh-ssh/src/server/`) for one connection on
stdin and stdout, as `sshd -i`. `podssh serve NAME` is the node of the pair
NAME on the relay's road whose sessions serve answers in its process
(`crates/podssh-cli/src/node_serve.rs`): each session is one end of a pipe,
serve speaks SSH on the other, and no TARGET is dialled; an operator reaches
it as any node (`podssh ssh node://user@NAME`, `podssh cp`), with the
node's channel and resumable layer. Its start says who reaches it (T-869):
`whoever holds the pair's connect token reaches this node's door, and
podssh serve in this process answers each session there: its authorized
keys alone guard each login`, in the place of a node's warning of a TARGET
that serve does not have. `--stdio` and NAME together are 64. Nothing listens: OpenSSH's client, or
`podssh ssh`, reaches it through its `ProxyCommand`, so the gate tests it
with OpenSSH and no port (`crates/podssh-cli/tests/serve_stdio.rs`). It runs
as the user that started it and needs no passwd entry; at its start it
gives up each capability of the process (T-698), before it reads a file.

- **Privilege separation (T-1074, GitHub #370).** On by default
  (`--privsep auto`, T-1227, the owner, 2026-12-09); `--privsep no`
  (`privsep_mode confined`) keeps `NoNewPrivs` on each session, which is
  the cost the default has: a fault of serve before a login could ask the
  helper for an exec without it. With `auto` or `require`, on Linux, serve forks a
  helper (`crates/podssh-ssh/src/server/privsep/`) before it binds and
  before `harden::give_up_at`, and each session's program (a shell or a
  command, on pipes, on a pty, or under serve's line discipline) starts from
  it, with no `NoNewPrivs` and each signal's default action: `sudo`, `su`,
  `newuidmap` and `newgidmap` work in a session. The helper leads a session
  of its own and ignores a hangup, a Ctrl-C and a stop of serve's group;
  a thread of serve reaps it and says one line if it ends first. A request
  is sent with no wait, and a helper that takes none or answers none within
  10 s is stopped and marked down. Each start reply carries the child's
  pidfd, by which serve kills it. serve itself (the listener, the key exchange, the parser
  before authentication, the SFTP server) sets `NoNewPrivs` and keeps no
  capability. The helper closes each descriptor but its end of a private
  `SOCK_SEQPACKET` socketpair (`close_range`, else `/proc/self/fd`), puts
  `/dev/null` on 0, 1 and 2, empties its capability sets (the bounding set
  stays, for a set-user-ID `sudo`), sets `PR_SET_PDEATHSIG`, and takes one
  request: a program, argv\[0\], at most 4096 arguments and 4096 variables,
  a directory, at most 160 KiB in all, with its standard files and a socket
  for its replies by `SCM_RIGHTS` (`codec.rs`); a request that breaks a
  rule, or comes with another count of descriptors, is refused. It never
  changes its uid. The start says the mode in one line, `privsep_mode` and
  then `exec-helper`; `confined-no-shell` with `--no-shell` or `--gateway`
  (no helper is forked); or `confined` where none runs (`--privsep no`;
  serve runs as root; it started with `NoNewPrivs`), with why: each session
  then keeps `NoNewPrivs`, as before. `--privsep require` refuses such a
  start (78), and an upgrade of `serve NAME` (T-668), whose new binary keeps
  serve's `NoNewPrivs` across the `execve` and could fork no helper; with
  `auto` the upgrade goes on, said. A helper that is gone later lets a
  session start in serve, said, unless `--privsep require`. `--pty notify` (T-776) runs in serve, as
  its seccomp filter needs `NoNewPrivs`. Not done: a session started by the
  user's manager (`systemd-user`, `StartTransientUnit` of a service with its
  standard files), which needs a D-Bus client that passes descriptors;
  seccomp and Landlock on serve's own process. Unlike sshd's monitor, the
  helper does no authentication: a fault of serve that runs code before a
  login gets, through it, an exec with no `NoNewPrivs` (a set-user-ID `sudo`
  of a NOPASSWD rule, `newuidmap`), bounded by the account's own rights.

- **`--listen ADDR` (T-124).** The same server on a listener that the user
  asks for (rule 2 of `AGENTS.md`, its first exception; the operator's
  ruling on Q1). `PORT` is `127.0.0.1:PORT`, `ADDR:PORT` an address of this
  host as `pipe`'s `tcp-listen:` reads it (`[ADDR]:PORT` for IPv6; `localhost` is
  `127.0.0.1`, and no other name is resolved), and `unix:PATH` a socket of mode 0600 whose other users'
  clients are closed (`crates/podssh-cli/src/serve_listen.rs`, on
  `pipe::listen`). The flag may be repeated, and each address binds at the
  start, in order, before the drop of the capabilities, as the relay role
  binds (a port under 1024 then needs only `cap_net_bind_service`).
  **The bind is the probe:** no second socket tests it first. A refused
  bind ends the start with one line, `podssh serve: cannot listen on
  127.0.0.1:2222: Permission denied; this host refuses the
  listener; --stdio and podssh serve NAME need no listener`, and 77 (as
  `pipe` exits); another failure (a port in use) is 69, and
  `PODSSH_LISTEN=no` is 78 before any bind. `--stdio`, NAME and `--listen`
  are one of the three (64), and `--max-connections` goes with `--listen`
  alone (64). Each connection takes a place under `--max-connections N`
  (default 64, 1 to 65536) at its accept, before a byte is read
  (`crates/podssh-ssh/src/server/listen.rs`); one more reads serve's version
  line and an `SSH_MSG_DISCONNECT` in the clear with the reason
  `TOO_MANY_CONNECTIONS` (12) and `podssh serve: N connections at once
  already (--max-connections); try again later`, before any key exchange.
  Past 16 refusals under way a connection is closed with no word, and one
  line a second says so. A connection let in is served as `--stdio` serves
  its one, with the client's address of a TCP socket for `from=` (none on
  `unix:`). SIGTERM and SIGINT close each listener (a socket's file goes),
  then stop each connection as `--stdio` stops; SIGHUP reloads the keys for
  each. A listener whose accept fails 10 times in a row listens no more;
  with none left, serve exits 69. SSH and TLS on one port is the relay
  role's `--sshd 127.0.0.1:PORT` (T-644) in front of `--listen PORT`; a
  unit of systemd for a listener is not made (`--print-unit` with
  `--listen` is 64).
- **The deadline of a login (T-631).** Each connection that a listener let
  in must log in within `--login-timeout SECS` (default 60, 1 to 3600) of
  its accept, counted from the accept and not from the last byte, so a
  client that sends a byte now and then ends at the same time
  (`crates/podssh-ssh/src/server/listen.rs`, `reaped`; russh bounds only
  the version line, by its inactivity timer, which serve turns off). The
  deadline wraps russh's wait for the client's version line, and then
  waits beside the session: past it the client gets `DISCONNECT`
  `BY_APPLICATION` with `podssh serve: no login within 60 s of the
  connection (--login-timeout)` where it goes within 0.5 s, then the socket closes whatever the key exchange's state (T-1232), and serve's log one line; a client that
  has sent no version line is closed with none. The first accepted login
  cancels it and ends the waiter, so a quick login keeps no timer.
  `--pending-max N` (default 16) caps the connections that have not logged in; one
  more reads the same refusal as past `--max-connections`, naming
  `--pending-max`, and a login gives its place back at once. `--stdio`,
  NAME and the operator's road have no listener and no deadline. The three
  caps without `--listen` are 64.

- **Authentication.** Public keys alone. The keys are each
  `--authorized-key KEY` (a line of `authorized_keys`), and each line of
  each `--authorized-keys FILE`; with neither flag, `~/.ssh/authorized_keys`.
  A key is compared by its key data: the login name selects nothing, but
  a name of `--share` (T-837, below). The
  options before a key are its rules (below); a line whose options serve
  cannot all honour, and a line that is no key, are passed over and said
  with their number and why. A key file that is a
  symbolic link, another user's, or that others can change is refused (78).
  No key at all refuses the start (78), so that no setting lets each key in.
- **The options of a key line (T-114).** OpenSSH's options
  (sshd(8), "AUTHORIZED_KEYS FILE FORMAT"), read as `sshauthopt_parse`
  reads them (`crates/podssh-ssh/src/server/options.rs`): options
  separated by commas up to the first blank outside double quotes, names
  in any case, and a value in double quotes where `\"` is a quote and each
  other byte is itself. **Fail closed:** an option that serve does not
  know, one that it knows and cannot honour, and a malformed one make the
  whole line unused, said with the option's name; a key is never used
  without an option of its line. Honoured:
  - `command="..."` runs in place of each `exec`, `shell` and `sftp`
    request, as `SHELL -c`, with the client's command in
    `SSH_ORIGINAL_COMMAND` (none for a shell; `internal-sftp` for the
    subsystem, as sshd sets the subsystem's command). A forced
    `internal-sftp` serves SFTP in the process and refuses a command or a
    shell (its reason on the channel's stderr, then the status 1); with arguments (`-R`, `-d`...) it refuses SFTP too, as serve's
    SFTP server takes none and must not serve more than the line says.
    `SSH_ORIGINAL_COMMAND` is never taken from an `env` request, and
    serve's own, when serve itself runs under a forced command, never
    reaches a child.
  - `no-pty` refuses a `pty-req`, its reason on the channel's stderr; the
    command then runs on pipes, and OpenSSH ends a session whose `-tt` was
    refused (`PTY allocation request failed`, 255).
  - `no-port-forwarding` refuses each `direct-tcpip` with code 1,
    administratively prohibited, the option named; each
    `permitopen="host:port"` (a host in brackets for IPv6, `*` for any port
    or any host) lets in that target alone, compared as OpenSSH compares
    it: the host as the client wrote it, with no name lookup.
  - `restrict` turns off the pty and each forward (and the agent, X11 and
    `~/.ssh/rc`, which serve never offers); a later `pty` or
    `port-forwarding` turns one on again. Of two flags, the later holds.
  - `expiry-time="YYYYMMDD[HHMM[SS]]"` (local time, or UTC with `Z`; of
    two, the earlier) refuses the key after that second.
  - `from="pattern-list"` lets the key in only from a client address that
    matches, as sshd's `match_host_and_ip` with `UseDNS no`: an address
    with `*` and `?`, a CIDR block (`10.0.0.0/8`; one that cannot be read
    makes the line unused), and `!` before a pattern that refuses whatever
    else matched; a host name matches nothing, as serve looks up none. See
    the Decision of T-114: serve knows an address only where its stdin is a
    TCP socket (an inetd, or a socket of systemd, as `sshd -i` takes one);
    on a pipe, which a `ProxyCommand` and the relay give, no `from=`
    matches and the key is refused.
  - `no-agent-forwarding`, `no-X11-forwarding` and `no-user-rc` change
    nothing: serve offers no agent, no X11 and no `~/.ssh/rc`.
  - A security key (`sk-ssh-ed25519@openssh.com`,
    `sk-ecdsa-sha2-nistp256@openssh.com`) logs in only with a signature
    whose flag of presence is set (the user touched the key), as sshd
    checks it by default (T-774); `no-touch-required` takes one without,
    and `touch-required` asks for it by name. `verify-required` also asks
    for the flag that the key verified the user (a PIN or a finger).
    `restrict` changes neither. A signature that falls short refuses the
    login, and serve's stderr says which flag was missing.

  `cert-authority` makes the key a CA of user certificates, and
  `principals="NAME,..."` on such a line names who its certificates log in
  as (T-1078, "SSH certificates" below); `principals=` on a plain key's
  line makes the line unused. Refused by name: `environment=` (the names
  that a client may set are `--accept-env`'s), `permitlisten=` (serve
  listens for no `-R`) and `tunnel=`. Of the lines of one key, the first whose `from=` and
  `expiry-time=` let it in now holds for the connection, as in sshd. A
  key that lines name and refuse at login is said on serve's stderr with
  its fingerprint, the line and the option, as the client hears only
  `Permission denied (publickey)`; a request that a rule refuses is said
  there too, and on the channel (stderr, or the reason of a refused
  forward). `--authorized-key` takes a line with options as a file does;
  one that is not used is a usage error (64).
- **The host key.** `--host-key FILE`, else `serve_host_ed25519_key` in the
  cache's first usable directory: an Ed25519 key made at the first start
  (mode 0600, a whole file through a hard link), read at each later one, and
  never overwritten. Of two starts at once, one makes it and the other reads
  it. Its fingerprint goes to stderr; a key in a temporary directory is
  warned of, as a reboot would give each client a new host key. An RSA key
  (T-856) signs each key exchange through aws-lc-rs, whose RSA is
  constant-time, as an RSA user key does (T-257), with SHA-2 alone
  (`rsa-sha2-512`, `rsa-sha2-256`): russh would sign it through the `rsa`
  crate, whose private operation a client could time (RUSTSEC-2023-0071),
  and serve's signer (`crates/podssh-ssh/src/server/host_sign.rs`, through
  russh's patch `0015-host-key-signer`) never leaves an RSA key to russh. An
  RSA key that aws-lc-rs does not take
  (outside 2048 to 8192 bits), and a key of a type that serve does not sign
  with (not Ed25519, ECDSA or RSA), is refused at the start with one line
  and 78: `podssh serve: the host key: FILE: it is an RSA key of 1024 bits;
  podssh signs with RSA keys of 2048 to 8192 bits, through aws-lc-rs; use an
  Ed25519 key (podssh keygen -t ed25519)`. A file with no `-----BEGIN
  OPENSSH PRIVATE KEY-----` line is named for what it holds (T-869): empty,
  binary data, a public key, a PEM block of another label, a PuTTY key, or
  text with no private key in it, then what serve takes, in one line
  (`podssh serve: the host key: FILE: the file holds a public key, not a
  private key: serve takes an OpenSSH private key ...`), never ssh-key's
  words of a NUL byte that the file does not hold. The key that serve makes is
  Ed25519, which russh signs.
- **SSH certificates (T-1078).** OpenSSH's certificates
  (PROTOCOL.certkeys), checked as sshd checks them, through russh's patch
  `0017-certificate-auth` (the certificate in the offer of a key, and a
  handler that checks the times itself):
  - **User certificates.** A certificate logs in by its CA: a line of
    `--trusted-user-ca-keys FILE` (one public key a line, as sshd's
    `TrustedUserCAKeys`), or a key line of `authorized_keys` with
    `cert-authority`, whose key never logs in as itself. Each of these
    holds (`crates/podssh-ssh/src/server/user_cert.rs`): a user
    certificate, not a host's; the CA did not sign it with `ssh-rsa`
    (SHA-1, which OpenSSH refuses since 8.2) and its signature verifies;
    the time is in its validity, its start taken 60 s early
    (`CERTIFICATE_SKEW`, for a CA whose clock runs ahead), its end strict
    as in sshd; not revoked; a principal that serve takes; each critical
    option known. A certificate with no principal is refused, where sshd
    takes one under a `cert-authority` line with no `principals=` (see the
    Decision of T-1078).
  - **The principal is the account's, never the login name.** Each login
    of serve gets the one account that runs it, so the name that a client
    asks for grants nothing: a certificate must name one of the line's
    `principals="NAME,..."`, else one of `--cert-principals NAME,...`,
    else the name of the account that runs serve in the user database
    (the effective uid's entry, never `USER` or `LOGNAME`), as sshd asks
    for the target account's name. Where that account has no name, a CA
    with no `principals=` refuses the start (78) until
    `--cert-principals` names them. A `--cert-principals` list with an
    empty name or a blank is a usage error (64). serve's line names the
    principal that was taken. The options are rules of
    the login, merged with the line's, the stricter of each, as sshd's
    `sshauthopt_merge`: `force-command` is the forced command (a line
    that forces another refuses the certificate); `source-address` must
    hold the client's address (none on a pipe); `verify-required` asks
    the security key to verify the user; any other critical option
    refuses; each missing `permit-*` extension turns its permission off;
    a touch is waived only where the certificate, and a line if any, say
    `no-touch-required`. The certificate's end is the rules' expiry, so
    `--revoke-ends-sessions` ends its sessions at that second, and a
    SIGHUP that no longer trusts its CA ends them. Each refusal is one line
    on serve's stderr with the key's fingerprint, the certificate's ID,
    serial and CA, and in the audit log. podssh's own client offers a
    user certificate as OpenSSH's does (T-1100, in "Options of `podssh
    ssh`").
  - **Revoked keys.** `--revoked-keys FILE`, as sshd's `RevokedKeys`: no
    key of it logs in, as a key, a certificate's key or a certificate's
    CA. The file is a binary KRL of `ssh-keygen -k` (OpenSSH's
    PROTOCOL.krl, known by its first bytes `SSHKRL`), or text, one entry
    a line, in the words of ssh-keygen's KRL spec: a public key or a
    certificate line, or after `key:`, `sha1:` or `sha256:`; `hash:
    SHA256:...`; `serial: N` or `serial: N-M`; `id: KEYID`. A KRL is read
    as sshd reads it (T-1101): its serials (a list, a range, a bitmap)
    and its key IDs hold for the certificates of the CA of their section,
    or of each CA where the section names none; its keys are revoked by
    blob, by SHA-1 and by SHA-256 hash; an extension that is not critical
    and a signature section are passed over, each with a line (serve, as
    sshd, does not check a KRL's signature: it trusts the file by its
    owner and its mode). A serial and an ID of the text hold for each
    CA's certificates (a KRL names one CA for them): the text can refuse
    more than a KRL, never less. The file holds at most 16 MiB and
    1048576 entries. A line, or a section of a KRL, that cannot be read
    refuses the whole file, in one line that names it (78 at the start;
    the set before stays at a SIGHUP).
  - **Both files** are read with the authorized keys, at the start and at
    each SIGHUP. A CA file that is missing or has no key refuses the start
    (78); at a SIGHUP it trusts no CA, and the set is taken even when it
    then lets nobody in, so a CA that leaked is taken out with no restart
    (with `--revoke-ends-sessions`, its sessions end too); a CA file that
    cannot be read keeps the set before. A line in it that is no key is
    said and passed over. A gateway refuses `--trusted-user-ca-keys`,
    `--cert-principals` and `--revoked-keys` (64): it lets in its routes'
    keys alone.
  - **A shared shell's name** (`--share`, T-837) takes any key, but no
    revoked key and no certificate that is not valid now (its type, its
    CA's signature, its times), whoever its CA is.
  - **The host certificate.** `--host-certificate FILE`
    (`crates/podssh-ssh/src/server/host_cert.rs`) is offered beside the
    host key, as russh's server offers its `Config::certificates`: a
    client that trusts its CA by `@cert-authority` takes it with no
    prompt; another checks the plain key. A file that does not read, a
    user certificate, one of another key, one that its CA signed with
    `ssh-rsa`, one whose CA's signature does not verify, or one that
    expired refuses the start (78); one that
    starts later is said. The start's line names its CA, its principals
    and its end. `podssh ssh` checks a host certificate as T-027 says
    (`crates/podssh-ssh/src/hostcert.rs`).
- **The algorithms (T-841).** One stated set
  (`crates/podssh-ssh/src/server/algorithms.rs`), given to russh's server
  in the place of its default, so that a russh update changes no name that
  serve offers. It is the set that serve offered before it was stated
  (russh 0.65.2's default), with nothing added, and `ssh-rsa` removed
  (T-856: its SHA-1 is no signature of aws-lc-rs, see the host key above):
  - key exchanges: `mlkem768x25519-sha256`, `curve25519-sha256`,
    `curve25519-sha256@libssh.org`, `diffie-hellman-group-exchange-sha256`,
    `diffie-hellman-group18-sha512`, `diffie-hellman-group17-sha512`,
    `diffie-hellman-group16-sha512`, `diffie-hellman-group15-sha512`,
    `diffie-hellman-group14-sha256`; and, in the same list, the
    extensions `ext-info-s` (RFC 8308) and `kex-strict-s-v00@openssh.com`
    (OpenSSH's strict key exchange, against Terrapin), never chosen;
  - host key algorithms: `ssh-ed25519`, `ecdsa-sha2-nistp256`,
    `ecdsa-sha2-nistp384`, `ecdsa-sha2-nistp521`, `rsa-sha2-512`,
    `rsa-sha2-256`; a client is offered those that the host key
    serves (`ssh-ed25519` alone for the key that serve makes), and the list
    is also the `server-sig-algs` that serve tells a client; no host
    certificate;
  - ciphers: `chacha20-poly1305@openssh.com`, `aes256-gcm@openssh.com`,
    `aes256-ctr`, `aes192-ctr`, `aes128-ctr`;
  - MACs (where the cipher needs one): `hmac-sha2-512-etm@openssh.com`,
    `hmac-sha2-256-etm@openssh.com`, `hmac-sha2-512`, `hmac-sha2-256`;
  - compression: `none`, `zlib`, `zlib@openssh.com`.

  A client that offers no name of a list is refused in the handshake:
  russh's server sends its KEXINIT and no DISCONNECT, and the client finds
  no common name (OpenSSH: `Unable to negotiate ...: no matching cipher
  found. Their offer: ...`, 255, the offer being the list above). The test
  `crates/podssh-ssh/tests/serve_algorithms.rs` offers each name that
  podssh's client knows alone, and holds the constant against a table of
  its own; `crates/podssh-cli/tests/serve_algorithms_openssh.rs` does the
  same with each name of `ssh -Q kex`, `cipher` and `mac`.
- **The reply of each refusal (T-841).** What a client meets, by request
  (tested against OpenSSH's client in `serve_algorithms_openssh.rs`, but
  for the rows that name another test):

  | Reply | Request that causes it | OpenSSH's client |
  | --- | --- | --- |
  | `USERAUTH_FAILURE` | a key that no line lists, or that its line refuses now | `Permission denied (publickey)`, 255 |
  | `CHANNEL_FAILURE` | a channel request that serve does not serve: a subsystem other than `sftp`, `x11-req`, a refused `pty-req` (an `exec`, `shell` or `sftp` that a rule or `--no-shell` refuses is taken instead: its reason on the channel's stderr, then the status 1, as OpenSSH's client would drop a line before a failure) | `subsystem request failed on channel 0`; `PTY allocation request failed` |
  | `REQUEST_FAILURE` | a global request that serve does not serve, `streamlocal-forward`; a `tcpip-forward` (`-R`) that it refuses: no `--publish-remote`, `--no-forwarding`, a key's rule, or no relay to publish it (T-123) | `Warning: remote port forwarding failed for listen port N` |
  | `CHANNEL_OPEN_FAILURE` | a forward that `--no-forwarding` or a key's rule refuses, a dial that failed, X11, a Unix socket, more channels than the bound | `open failed: ...` (`serve_forward_openssh.rs`) |
  | `DISCONNECT` | a stop (SIGTERM, SIGINT); a key that a reload removed, with `--revoke-ends-sessions` (T-842); a client that `--policy` refuses (T-838) | `Received disconnect ...: podssh serve is stopping` (`serve_lifecycle_openssh.rs`); `... do not meet the policy` (`serve_policy_openssh.rs`) |
  | `UNIMPLEMENTED` | a message of a number that russh names no message of, before the login or after it, answered with that packet's sequence number (RFC 4253, section 11.4; podssh's patch `0014-unimplemented` of russh, T-854); a new key exchange that a client asks for before its login, as sshd answers it (T-1318); a named message out of its place is passed over | none sends one; pinned by `vendor/russh/src/server/unimplemented.rs` |
- **A command and a shell (T-108).** A command (`exec`) runs as
  `SHELL -c COMMAND`, and a shell request runs the shell as a login shell
  (argv[0] `-sh`), as the user that runs serve, on three pipes: stdout is
  the channel's data, stderr its extended data 1. Each child leads a
  session of its own (`setsid`), in `HOME` when it is a directory, else `/`;
  a `signal` request goes to its process group. When the child ends, its
  pipes are read to their end, for 2 s of silence at most and 30 s in all,
  as a job that it put in the background can hold them open (OpenSSH's
  sshd waits for it). Then `exit-status`, or `exit-signal` with the signal's
  name and the core flag, always before EOF and close. A task reads each
  channel from its open, as russh holds the whole connection while 100 of
  a channel's messages wait unread; the bytes for a child's stdin wait in a
  queue of their own, and the channel's window opens as the child takes
  them (T-118, below). A pty request is granted where a pty opens (below); a
  subsystem other than `sftp` (below), X11 and a forward to a Unix
  socket (`direct-streamlocal@openssh.com`) are refused with their answer,
  so that a client says so at once instead of waiting (russh's defaults
  answer none).
- **A pty (T-110).** A `pty-req` (OpenSSH's `-t` and `-tt`) is granted
  where a master opens at that request: `/dev/ptmx`, then `/dev/pts/ptmx`
  (a container with a devpts instance of its own may have it alone), with
  `grantpt`, `unlockpt` and the slave opened; nothing is kept for the next
  request, as a cage can gain or lose its pty device while serve runs, and
  `podssh doctor`'s line `pty` asks the same probe
  (`podssh_ssh::server::pty`). On Linux, where neither master opens, a pty
  of a devpts instance of podssh's own (T-775): a helper forked for the
  request (serve's threads make `unshare` fail) makes a user and a mount
  namespace, mounts devpts with `newinstance` on `/dev/pts`, `/dev` or
  `/tmp` in that namespace alone, opens its `ptmx`, unlocks it, takes the
  slave by `TIOCGPTPEER`, and sends both back by `SCM_RIGHTS`; the
  namespaces end with the helper, the instance with its descriptors. The
  slave has no path, so the child gets no `SSH_TTY`. A host that refuses
  `unshare` or `mount` refuses this; doctor's line `pty devpts` names the
  step and its errno.
- **A tty that serve answers (T-776).** On Linux (x86_64 and aarch64),
  where no pty opens, a `pty-req` is granted with a tty in user space
  (route 2a of T-248's study, `docs/research/serve-tty.md`;
  `crates/podssh-ssh/src/server/notify/`). The program's descriptors 0 to
  2 are one `AF_UNIX` stream socket; between its fork and its exec, serve's
  code in the child sets `PR_SET_NO_NEW_PRIVS` and a seccomp filter with a
  new listener, which sends each `ioctl` of the tty family (`0x54xx`) and
  each `open` and `openat` to serve as a user notification, and sends the
  listener back over a socket pair; the program itself gets no code of
  serve's. A thread of serve's answers: a call on another descriptor goes
  on to the kernel (`kcmp`, else `pidfd_getfd`, else `/proc/PID/fd`, tell
  the socket from the others); the termios requests, `TCGETS2` and its
  family, the window size, the foreground group and the session are
  answered from one state, written into the program's memory
  (`process_vm_writev`, else `/proc/PID/mem`); a request that a tty has and
  this one does not answer is `ENOTTY`; an open of `/dev/tty` gets a copy of
  the socket (`SECCOMP_IOCTL_NOTIF_ADDFD`). The same state drives
  pod-term's termios mode between the client and the socket: echo, editing
  and `ISIG` as the program set them, SIGINT, SIGQUIT and SIGTSTP to the
  foreground group that `TIOCSPGRP` named, `OPOST` on the program's output,
  `VSTOP` and `VSTART`, and SIGWINCH at a `window-change` or `TIOCSWINSZ`.
  What differs from a pty: Ctrl-D on an empty line ends the program's input
  for good (a socket reads 0 bytes only at its end); a program that reads
  two lines at once may get both; `VMIN` and `VTIME` are not kept. A host
  whose filter already holds a listener (EBUSY), or that refuses `seccomp`
  or the program's memory, refuses this; `podssh doctor`'s line `pty
  notify` runs the same probe as serve, once for the process: a thread
  installs the filter, asks `TCGETS` of a socket, and the answer must come
  back. `--pty notify` takes this route with no pty tried and refuses the
  request where it fails; `--pty auto` takes it after a real pty and a
  devpts instance, before the line discipline.
- **The same tty by ptrace (T-777).** Where user notification is refused
  (a filter of the host's own holds a listener: EBUSY), serve answers the
  same calls by `ptrace` (route 2b of T-248's study;
  `crates/podssh-ssh/src/server/notify/tracer.rs`). The child's filter
  returns `SECCOMP_RET_TRACE`, needs no listener, and is installed with no
  new one; the child sends its pid over a socket pair and waits until a
  thread of serve's seized it (`PTRACE_SEIZE` with `TRACESECCOMP`, the
  fork, vfork and clone events, and `EXITKILL`), so no call of its filter
  meets no tracer. At each stop the thread reads the call from the
  registers (x86_64's set, aarch64's with `NT_ARM_SYSTEM_CALL`), answers it
  from the same state as the notifications, and skips it with that value;
  an open of `/dev/tty` becomes `fcntl(F_DUPFD)` of a descriptor of the
  caller that holds the socket (ENXIO where none does); each process and
  thread that the child starts is followed, a stop of job control stays a
  stop (`PTRACE_LISTEN`), and each other signal goes on. The thread peeks at
  the child's exit (`waitid` with `WNOWAIT`) and leaves it to tokio's
  reaper, which waits on a pidfd. The program and its children can then use
  no `ptrace` of their own; serve says so on its lines. Doctor's line `pty
  ptrace` runs the probe: a child forked for it, seized, asks
  `TIOCGWINSZ`.
- **The line discipline where no pty opens (T-111).** With `--pty auto`
  (the default), a `pty-req` that neither a master nor a devpts instance
  serves is granted with serve as the line discipline: pod-term's cooked
  mode (PodUtils/podcrates), the one of podvm's server. The program runs on
  pipes in a session of its own; each key goes through the discipline,
  which echoes and edits the line and sends it to the program's stdin at
  Enter; Ctrl-C and Ctrl-\ are SIGINT and SIGQUIT to the program's process
  group; the program's stdout and stderr come as one stream, around the
  line under edit, each `\n` as `\r\n`; `window-change` gives the
  discipline its width. The discipline assumes a shell that prints no
  prompt and survives Ctrl-C: a login shell runs non-interactive, and its
  first line from serve is `trap : INT QUIT` (a caught signal is the
  default again in its children, so the command in the foreground ends);
  serve draws the prompt `$ `. `TERM` is the request's; there is no
  `SSH_TTY`. A submitted line that starts a program that draws on a tty
  (`vi`, `less`, `top`, ...) gets a line that says it needs a pty, then
  runs. `--pty line` takes the discipline with no pty tried (the tests use
  it on a host that has one); `--pty kernel` refuses such a request; `--pty no` refuses each (`PermitTTY no`, T-1231). The child then has the slave as descriptors
  0 to 2 and as its controlling terminal (`setsid`, then `TIOCSCTTY`), so
  Ctrl-C and a shell's job control work by the kernel's line discipline;
  `TERM` is the request's (`xterm-256color` when it is empty) and
  `SSH_TTY` the slave's path, as sshd sets them. The size is the
  request's, 80x24 when it is zero (OpenSSH's `-tt` with no local terminal
  sends zero), set with `TIOCSWINSZ` on the master at the request and at
  each `window-change`. The request's terminal modes are set on the slave
  through the table that the client reads its own terminal with
  (`crates/podssh-ssh/src/terminal/modes.rs`, one table read both ways); a
  mode that it lacks, or that the kernel refuses, is passed over. The
  master is read without blocking (tokio's `AsyncFd`): its output is the
  channel's data, stdout and stderr in one stream as on any pty, and a read
  that fails with `EIO` (each slave closed) is the end of it; the end then
  comes as for pipes, within the same 2 s and 30 s. The client's data goes
  to the master, and its EOF ends that writing alone (a pty has no
  half-close, as under sshd). A connection that ends closes the master, and
  the kernel hangs up the child's session. Where no master opens (the
  measured cage has no `/dev/ptmx`, `docs/target-environment.md`), the
  request is refused with its answer and a command runs on pipes; OpenSSH
  makes that refusal fatal under `-tt` (`PTY allocation request failed`,
  255); T-111 is the line discipline for that case. On Windows a pty
  request is refused.
- **The message of the day (T-119, GitHub #19).** A login shell on a tty
  (a pty, a tty that serve answers, or the line discipline) is shown the
  message of the day before its first byte, as sshd shows it: the file of
  `--motd FILE`, else `/etc/motd` where it is there
  (`crates/podssh-ssh/src/server/motd.rs`). A command, a forced
  `command=` and a subsystem are shown none, and neither is a user whose
  `$HOME/.hushlogin` exists (the home from `HOME`; an empty or relative one
  hushes nothing). At most 64 KiB of the file is read, and serve's stderr
  says when the rest was cut; the text goes through
  `podssh_ws::text::multi_line`, so each control character but tab and
  newline is dropped, and each newline reaches the client as CR LF. A file
  that is not a regular file is refused before a byte is read (a FIFO would
  hold the login). The file is read again at each login, with no cache. A
  `--motd FILE` that cannot be read at the start refuses the start (78);
  later, a login goes on without it, and stderr says why. On a pty the text
  is read by the output's pump ahead of the master, on the line discipline
  it is drawn before the first prompt, and on a tty that serve answers it is
  written before the discipline starts: in each case before any byte of the
  shell.
- **Shell integration marks (T-120, GitHub #20).** `--shell-integration`
  marks a login shell on a tty with OSC 133 (prompt, command, output, end)
  and OSC 7 (the directory); off by default. bash and zsh on a pty, or on a
  tty that serve answers, take the marks from a start file of serve's own
  that reads the user's (`bash --rcfile FILE -i`, or zsh's `ZDOTDIR`), made
  in the child's `TMPDIR` (else `/tmp`) and removed at the session's end;
  serve never writes a file of the user's. On the line discipline serve
  marks its own prompts and each line submitted, with no exit status.
  Another shell, and a command, get none. `docs/terminal.md`, "Shell
  integration marks of `podssh serve`", has each mark and what each shell
  loses.
- **A transient scope for each pty child (T-122, GitHub #19 and #20).**
  Where systemd is the service manager, each child on a pty (a login shell
  or a command) runs in a scope of its own, `podssh-serve-PID-N.scope` of
  the user's manager, as sshd moves each session out of its service: a stop
  of serve's unit (T-121) leaves the users' shells, and their memory counts
  against their scopes (`crates/podssh-ssh/src/server/scope.rs`). No systemd
  is assumed: at its start, on Linux, serve checks that
  `/run/systemd/system` is a directory, that `busctl` and `systemctl` are
  on `PATH`, and that `systemctl --user is-system-running` says `running`
  or `degraded` within 2 s; where that fails, one line says so
  (`podssh serve: each session stays in serve's own cgroup: ...`) and each
  child starts as before. With systemd, the child waits between its fork
  and its exec while a thread of serve's reads its pid from a pipe, asks
  the user's manager by `busctl --user call ... StartTransientUnit` (2 s at
  most) and sees the child in the scope in `/proc/PID/cgroup` (1 s at
  most), then lets it go: the scope holds the whole tree of the session
  from its first instruction. A move that fails or takes too long lets the
  child go on where serve is, with one line; no session fails because
  systemd is absent or slow. `systemd-run --user --scope -- SHELL` is not
  used: it would exec the shell itself, so its failure would be the
  session's, and a login shell would lose its dash.
- **SFTP (T-112).** The `sftp` subsystem is served in the process
  (`crates/podssh-ssh/src/server/sftp/`): SFTP version 3 as OpenSSH's
  `sftp-server` speaks it, on russh-sftp's packets (the crate of podssh's
  own client, T-133), so that OpenSSH's `sftp`, its `scp` (SFTP is its
  mode since OpenSSH 9.0) and `podssh cp` reach a cage with no
  `sftp-server`, `scp` or `rsync`. The files are reached as the user that
  runs serve, with no chroot (a cage has none): what that user may read
  and write, a client may. A path is taken as the client gives it; a
  relative one starts at `HOME` (`/` with none), as `sftp-server` starts
  there. Served: open, read, write, close, stat, lstat, fstat, setstat,
  fsetstat, opendir, readdir (`.` and `..` first, 100 names a reply, each
  with `sftp-server`'s `ls -l` line, owners by number as serve reads no
  passwd entry), remove, rename (version 3's: never over a name that
  exists), mkdir, rmdir, realpath (its last part may be missing), readlink
  and symlink (the target first, in OpenSSH's order); and the extensions
  `posix-rename@openssh.com` (a rename over a name, which `podssh cp`
  needs), `fsync@openssh.com` and `limits@openssh.com`; and podssh's own
  `sha256@podssh` and `sha256-blocks@podssh` (T-150, the digest of a range
  of an open file and of each block of it, wire format in
  [design.md](design.md), "podssh's own SFTP requests"), which `podssh cp`
  takes first for its far digest. Another extension
  or packet type is answered as unsupported, with its id. A failure is its
  status code, as `sftp-server` maps each errno (no such file, permission
  denied, bad message, failure), with the step, the path and the system's
  words (`open absent.txt: No such file or directory`). Each call on the
  file system runs on the session's own thread with 20 s: past it the
  reply is a failure that says so, the handle that it used is closed, and
  the session goes on with a new thread, so that a FIFO with no writer or
  a dead mount cannot stop it; a session that left 8 such calls ends. At
  most 256 handles are open in a session, a read is 255 KiB at most, and a
  request 256 KiB (a longer one ends the session, as its end cannot be
  found); requests are answered one at a time, in their order. The first
  packet must be the version request, and a second one ends the session,
  as `sftp-server` does; the reason goes to the channel's stderr. `scp` in
  its legacy mode runs `scp` by exec, and exits 127 in a cage that has
  none. `--no-shell` leaves SFTP served, as SFTP runs no program; a key's
  `command=` takes the place of SFTP (above).
- **Forwards into the cage (T-109).** A `direct-tcpip` channel (OpenSSH's
  `-W`, `-L` and `-J`) is a TCP connection that serve opens from its own
  host to the host and port that the client asked for, any of them, as
  sshd's `AllowTcpForwarding yes` and `PermitOpen any` allow by default:
  whoever holds an authorized key is the cage's owner, unless its line's
  `no-port-forwarding`, `restrict` or `permitopen=` limit it (above). The
  dial is podssh's own
  (`podssh_ws::dial`), 20 s at most: through the proxy of serve's
  `HTTPS_PROXY`, which resolves the name, with the loopback and the names
  of `NO_PROXY` dialed directly. A dial that fails is refused with code 2,
  connect failed, and its reason in words: the system's error (`Connection
  refused`; `Permission denied` where the cage refuses a `connect()`), or
  the proxy's status and reason; OpenSSH prints `open failed: connect
  failed: podssh serve: ...`. A port of 0 or past 65535, and a name that
  is no host name, are refused the same way. Each dial runs on a task of
  its own, so the connection's other channels go on while it waits. The
  bytes go both
  ways; the target's end is the channel's EOF, the client's EOF the
  target's half-close, the channel closes once both ended or a side
  failed, and a client that closes the channel ends the TCP connection
  with it. At most 256 forwards are open at once on one connection; one
  more is refused with code 4, resource shortage. The bytes for a target
  are written as they come, and the channel's window opens as the target
  takes them (T-118, below): a target that reads slowly holds its forward
  alone. `--no-forwarding` refuses each forward with code 1,
  administratively prohibited, its reason naming the flag.
- **A guest's vsock: `--allow-vsock` (T-1085, GitHub #373).** A forward
  to the host `vsock/CID` (systemd's spelling; `podssh ssh -J HOST
  vsock://CID:PORT`, or OpenSSH's `-W vsock/CID:PORT`) is the port of that
  guest's vsock, which serve opens with `AF_VSOCK`
  (`crates/podssh-ssh/src/server/direct_guest.rs`,
  `crates/podssh-ssh/src/vsock.rs`). Without the flag it is refused with
  code 1, its reason naming the flag. The rules of a forward hold first:
  `--no-forwarding`, the port (1 to 65535), a key's `permitopen=`, which
  can name `vsock/CID:PORT`, and the bound of 256. The connect has 20 s,
  and one that fails is refused with code 2 and its reason (nothing
  listens on the port, or the kernel's words). A CID of 0 (the
  hypervisor's) or 4294967295 (the wildcard) names no guest, code 2.
  The flag is checked at the start, with a socket made and closed: 70 on
  a system with no `AF_VSOCK` (Linux alone has it), 69 where the kernel
  refuses the socket (no module, a sandbox); with `--gateway` it is a
  usage error (64).
- **A box of podvm (T-1085, podvm's answer to COORD-163).** A
  `direct-tcpip` channel to the host `podvm/BOX` is a box of podvm on
  serve's host, with no flag (`crates/podssh-ssh/src/server/podvm_link.rs`).
  podvm owns the contract: each running box of its machine tier has two
  Unix sockets on the host, mode 0600. serve runs `podvm inspect -f
  '{{json .PodLink}}' BOX`, with `podvm` found on its PATH and no shell,
  and reads the paths (`Socket`, `PortSocket`) from the answer, never
  building them. For each port it connects to `PortSocket`, writes
  `PORT\n` and reads one line: `ok`, then the stream; `error: WHY`, then
  the channel is refused with code 2 and podvm's words. Where podvm names
  no `PortSocket`, `Socket` (a plain stream) serves podvm's own `Port`
  alone. `PortSocket` comes first for the default port too: its answer
  comes before the channel is accepted, where an SSH client drops
  `Socket`'s `podvm: WHY` line as a line before the banner. The rules of
  a forward hold first, as for TCP; a key's `permitopen=` can name
  `podvm/BOX:PORT`. Each fault is refused with code 2 and one line: no
  `podvm` on PATH; `inspect` past 15 s, an exit that is not 0 (with its
  first line of stderr), an answer that is no JSON or past 64 KiB, a path
  that is not absolute or past 107 bytes; a box that does not run (each
  field null); a connect that fails or passes 20 s (a socket of another
  user is said so); an answer past 190 s (podvm's own
  longest wait is 180 s), past 256 bytes, or not `ok`. The sockets are
  the box's user's alone, so serve reaches only the boxes of its own
  user, which that user reaches with `podvm` anyway.
- **A client's `-R` (T-123, GitHub #18).** serve binds no socket for a
  `tcpip-forward`. Without `--publish-remote` it refuses each one (Q108:
  each pair is a connection out, so serve's user asks for them). With
  it, serve makes a pair for each at the relay's control host
  (`PODSSH_RELAY`, else the default; `POST /v1/pair`, through
  `HTTPS_PROXY`), runs the pair's node in its own process
  (`crates/podssh-cli/src/serve_forward.rs`, over `pod-relay`'s node), and
  keeps the pair in the cache under a label of its own, `rPORT-XXXXXX`, as
  `podssh relay pair` keeps one. `podssh operator LABEL` on serve's host
  then reaches the client's service: each session opens a
  `forwarded-tcpip` channel to the client, toward the address and port of
  its `-R`, with the resumable layer and the end-to-end channel, under a
  node key of this forward alone, which the operator pins under the label.
  The connect token is the door, as with `podssh node` and no `--allow`;
  it is in serve's user's cache alone. A request of port 0 is told a port
  from 49152 to 65535, which names the forward (OpenSSH matches each
  `forwarded-tcpip` by it) and binds nothing. serve's stderr names the
  label, the pair's name, its relay and the key; no line holds a token.
  The client hears its forward's name twice: in an `SSH_MSG_DEBUG` with
  `always_display` set at once, which OpenSSH shows at `-v` alone (it reads
  the message's text and drops the flag: `debug1: Remote: podssh serve: -R
  ...`), and on the stderr of its next session that runs a program. Under
  `--stdio` as a ProxyCommand, serve's own stderr is the client's terminal.
  At most 8 are open on a connection. `--no-forwarding`, a key's
  `no-port-forwarding` or `restrict`, the same address and port twice,
  `PODSSH_OFFLINE`, and a relay that takes no node within 20 s each refuse
  one with serve's reason on its stderr (OpenSSH: `remote port forwarding
  failed`); the publish holds the connection meanwhile, as russh reads the
  next message after it. A `cancel-tcpip-forward`, the connection's end
  and serve's stop each stop the node, then the pair (`POST /v1/stop`,
  10 s), and forget the stored copy; a relay that did not answer leaves
  the copy, and serve's line names `podssh relay revoke LABEL`. The node
  renews its pair at half of the pair's life, where the relay renews one, so
  a forward that stays open has no end at 72 h. A node that ends on its own
  (the pair expired at a relay that renews none; stopped; `409`) says so in
  serve's log; the client's next `-R` makes a new pair.
- **A client's `-R` on a listener (T-123, step 4).** With `--remote-listen`,
  serve's user asks for a listener for each `-R` (exception 1 of rule 2):
  serve binds `127.0.0.1` at the port asked, or one that the system picks
  for port 0, whatever address the client named, as sshd does with
  `GatewayPorts no` (`crates/podssh-cli/src/serve_listen_forward.rs`). The
  client is told that port, and the name `127.0.0.1:PORT`. Each connection
  that the listener takes opens a `forwarded-tcpip` channel to the client,
  naming the connection's own address and port; 32 are open at once for a
  forward at most, and one more is closed at once. `PODSSH_LISTEN=no`
  refuses the flag at serve's start (78). A bind that fails (a port in
  use, a port under 1024) refuses the forward with its reason, or, with
  `--publish-remote` too, makes it a pair of the relay as above. A
  `cancel-tcpip-forward`, the connection's end and serve's stop close the
  listener; a connection that it took ends with its channel.
- **The environment (T-108).** A child gets serve's own environment, as the
  cage gave it: `PATH`, `HTTPS_PROXY` and a library path are what no login
  database gives again, and a fresh environment, as sshd builds one, would
  leave the shell with no way out. Taken from it: podssh's credentials
  (`PODSSH_RELAY_TOKEN`, the secrets of `PODSSH_CF_ACCESS_`, and each
  `PODSSH_` name with `TOKEN`, `SECRET`, `PASSWORD` or `PASSPHRASE` that
  does not end in `_FILE`). Set on it: `USER` and `LOGNAME` (serve's, else
  the uid's number: no passwd entry is read), `HOME` (`/` with none),
  `SHELL`, and `PATH` when serve has none (sshd's
  `/usr/local/bin:/usr/bin:/bin`); on a pty, `TERM` and `SSH_TTY` (above),
  over serve's own. Then the `env`
  requests (OpenSSH's `SetEnv` and `SendEnv`) whose name matches an
  `--accept-env PATTERN` (`*` and `?`; default `LANG` and `LC_*`, as most
  systems' `AcceptEnv`), never `LD_*`, `PATH`, `HOME`, `SHELL`, `ENV`,
  `BASH_ENV`, `IFS`, `USER`, `LOGNAME` or `SSH_ORIGINAL_COMMAND`, nor a credential's name, whatever
  the pattern; `--accept-env ''` takes none. At most 256 for a channel.
- **The shell (T-222, GitHub #32).** A cage often has no passwd entry and no
  `/etc/shells`, and podssh never calls `getpwuid`
  (`docs/target-environment.md`). `--shell PATH` is the only shell when it
  is given: one that does not run refuses the start (78), as no other is
  tried in the operator's place. Else `SHELL`, then `/bin/sh`,
  `/usr/bin/sh`, `/bin/bash`, `/usr/bin/bash`, `/bin/ash` and `/bin/dash`.
  A candidate passes when it is an absolute path to a regular file that
  this user may execute (`faccessat(X_OK, AT_EACCESS)`; `exists()` takes a
  directory), and when a real run of `-c 'exit 0'` ends with 0 within 5 s:
  a noexec mount, a data file with its mode bits set and a missing loader
  pass the first checks, and glibc's `execvp` runs a file that the kernel
  refuses (ENOEXEC) as a script of `/bin/sh`, so only the run's status
  tells. The search runs at the start and again at each session, with no
  cache. At the start a candidate passed over is said with its reason
  (`SHELL=/x: not executable (noexec mount); /bin/bash: no such file`), and
  no shell at all refuses the start (78) unless `--no-shell` says that the
  server runs no command and no shell. In a session, the same line goes to
  the channel's stderr and serve's, and the session ends with the status 1. `podssh doctor`'s line
  `shell` names the same choice.
- **A slow client, a slow child (T-118).** The output of a child (its
  pipes, or a pty's master) is read 32 KiB at a time, and read again only
  once that chunk went out through the channel's writer, which waits for
  the client's window: a client that reads nothing stops the reads, the
  pipe or the pty fills, and the kernel holds the child in its write (`yes`
  waits). So serve holds one read buffer past the client's window for each
  output, and its memory does not grow with a client that stalls; the
  session goes on when the client reads again. A client that is gone, or
  that closes the channel, ends it: the pipes or the master close, and the
  child's group is hung up (T-117). The input goes the other way: each
  channel that serve takes, a session or a forward, opens its window (512
  KiB, podssh's own) as its reader takes the bytes, not as they arrive
  (podssh's patch of russh, `vendor/patches/russh/0009-server-window-on-read.patch`):
  a chunk is granted back once it is written to the child's stdin, the
  pty, the SFTP server or the target, or once it is dropped (a child that
  closed its stdin, as sshd discards it). So a client sends at most one
  window ahead of its reader, the bytes that wait in serve for one channel
  are at most that window, and a child that reads nothing holds its own
  channel alone, never the connection's other channels. russh's server
  opened the window on arrival, and its loop then waited on a channel's
  full queue, holding each channel of the connection. A channel's upload
  then runs at most one window each round trip, as sshd's (2 MiB) does.
- **The stop, and SIGHUP (T-117).** SIGTERM or SIGINT stops serve
  cleanly (`crates/podssh-ssh/src/server/stop.rs`): no new session,
  forward or request is taken (beside each key's rules, T-114), the client gets a disconnect with the reason `podssh
  serve is stopping` (OpenSSH prints `Received disconnect ... podssh serve
  is stopping`), and the process group of each child, on pipes or a pty,
  is hung up: SIGHUP, then SIGCONT, as the kernel does when a terminal goes
  away. A group that still runs 5 s later is killed (SIGKILL), and a second
  SIGTERM or SIGINT kills at once; serve then exits 0. The disconnect waits
  1 s at most, as a client that reads nothing holds the session's queue,
  and the stop does not wait on it. A client that closes a channel whose
  child still runs, or a connection that ends, hangs up that child the same
  way, with no kill after it: OpenSSH's sshd leaves a child on pipes
  running, but a cage has nobody to clean up after a client that is gone,
  and `nohup` still keeps a job that asks for it. SIGHUP reads the
  authorized keys again (`crates/podssh-cli/src/serve_keys.rs`): each
  `--authorized-keys` file, or `~/.ssh/authorized_keys`; each
  `--authorized-key` stays. Each line is read as at the start, its
  options its rules (T-114): a line that is not used is passed over and
  said. The set is one, shared by each connection and replaced whole: the
  next login meets it, and a session that logged in goes on under the rules
  it logged in with, which its connection holds. A file that is gone or
  cannot be read, or a set with no key, keeps the set before, with one line
  on stderr that says why (`podssh serve: SIGHUP: FILE: no such file; the
  set before stays, 1 keys`), as a reload must not lock each new login out.
  serve reads no settings file: its other settings are the command line's.
  Under `--stdio`, a SIGHUP that comes with the end of the input, or up to
  250 ms before it, is the client's end, not a reload (T-869): OpenSSH
  closes its ProxyCommand's pipes as it exits, then sends it SIGHUP. Such
  a signal reads nothing and says nothing (`crates/podssh-cli/src/serve_end.rs`,
  which sees the end where russh reads, and asks descriptor 0 besides); an
  operator's SIGHUP on a live connection reloads 250 ms later. A client
  that closes the stream after its login, with no DISCONNECT (OpenSSH after
  a refused `-W`) or before it read serve's last bytes, ends the connection
  as its own end: no `early eof` or `Broken pipe` line, exit 0; before a
  login it is one line, `the client closed the connection before it logged
  in (...)` (`crates/podssh-cli/tests/serve_end_openssh.rs`).
- **A key that a reload takes out (T-842).** With `--revoke-ends-sessions`
  (off by default, so that T-117's rule stands without it), a reload that
  took also ends each session whose key the new set does not let in now:
  a key that no line lists any more, or whose line now refuses it (a
  `from=` that no longer matches, an `expiry-time=` that passed). Each
  connection is in a table of the server from its first byte, with the
  key of its login (`crates/podssh-ssh/src/server/live.rs`); the key is
  put there before it is checked, so a reload during a login either comes
  first and refuses the key, or finds the connection. The connection ends
  as a stop ends each: a disconnect with the reason `podssh serve: the key
  SHA256:... is no longer authorized` (OpenSSH prints it; the client hears
  nothing of the operator's files), the hangup of that connection's
  children alone (SIGHUP, then SIGCONT; SIGKILL 5 s later, or at once on a
  second SIGTERM or SIGINT), and one line on stderr for each key after the
  reload's own (`podssh serve: SIGHUP: key SHA256:...: removed from the
  authorized keys: its session ends`). The other keys' sessions go on. A
  file that is gone or does not read, and a set with no key, keep the set
  before and end nothing. With the flag, a key's `expiry-time=` also ends
  its sessions at that second, by the same path, with the line `key
  SHA256:...: expiry-time: the key expired at TIME: its session ends`.
  Without the flag, no session ends by a reload or an expiry. With
  `--stdio`, the one connection is the process: a session that a reload
  ended exits 0, as a stop does. `podssh serve NAME` takes the same
  reload on SIGHUP (T-855, `Hangups` in `serve_keys.rs`): the node's
  sessions share one set and one table of live connections, so a reload
  ends the removed key's sessions of the node and leaves the others; the
  node itself goes on, and a file that does not read keeps the set
  before (`crates/podssh-cli/tests/serve_node_reload.rs`). Before T-855,
  SIGHUP's default ended the node.
- **A shell shared by name (T-837).** With `--share`, each login shell on
  a pty that the kernel gives is offered by two names, told once to its
  owner on the channel's stderr: `rw-` and `ro-`, each followed by 128
  random bits in hex (aws-lc-rs's generator; with no random bytes, the
  shell runs unshared and the owner is told). A name is the SSH user of a
  later login by the same road (`ssh NAME@HOST` through the ProxyCommand,
  `podssh ssh node://NAME@NODE`): it lets any key in, as tmate does, and
  attaches the login's shell request to that shell; it runs no command,
  opens no forward and serves no SFTP. A name that serve does not hold
  falls to the authorized keys, so a miss reads as a wrong key. The names
  live in the server's table of live connections (`live.rs`, `share.rs`);
  a login under a name has no key there, so no reload ends it. The right
  of a name is applied at one place, the attach
  (`crates/podssh-ssh/src/server/share_view.rs`): a channel under an `ro-`
  name gets a sink for its input, so no byte that it types, pastes before
  its shell request or sends as extended data has a path to the pty; it
  may send its window size, and nothing else reaches the shell. Each
  writer, the owner among them, writes through one lease: the bytes of
  one writer reach the pty at a time, and another writer's bytes wait (in
  serve, then in the client's window) until 400 ms passed with nothing
  from the holder (measured with two people typing, T-862 in
  `docs/terminal.md`); no two writers' bytes interleave. The pty's size is the
  least of the owner's and each seat's window. A seat first gets the
  screen so far (T-901): the shared shell keeps 64 KiB of the owner's output
  in a ring of `pod-term`, and a seat that joins gets the modes and the last
  lines of its rows from it (on the alternate screen, the ring from its first
  boundary), taken under the lock of the broadcast so that no byte comes twice
  or not at all. Then it reads the output from its attach on; one that
  falls 64 chunks behind skips to the present, and none ever holds the
  owner's output. The names die when the shell's output ends; each seat
  then gets exit status 0, EOF and close. The owner leaving ends the
  shell, as without `--share` (a shared shell is not kept, T-159). A shell on serve's
  own tty (`--pty line` or `notify`, T-861) is shared the same way: the
  discipline's input (pod-term's cooked mode, or the termios state that
  serve answers) takes each writer's bytes through the lease, a watcher's
  channel gets a sink there too, and the discipline's screen (its echo,
  its prompt and the child's output) goes to each seat. The least size of
  the seats goes to the discipline as a window change. The owner's EOF
  (the channel's, not Ctrl-D) no longer ends the shell's input there, as
  on a pty of the kernel it never did: Ctrl-D on an empty line, or `exit`,
  does. `Control::unshare` deletes a name (a seat that it opened
  stays) and `Control::reshare` puts a new name of the same right in its
  place, the other name left alone.
  `crates/podssh-ssh/tests/serve_share.rs` holds each rule with russh's
  client.
- **The owner deletes or rotates a name (T-860).** The owner's session
  asks serve by the subsystem `share@podssh` on a new session channel of
  the connection that holds the shell (`share_ctl.rs`). Its input is one
  line, `rotate WHICH` or `delete WHICH`, where WHICH is `rw`, `ro` or a
  whole name; serve reads up to 256 bytes, for 10 s at most. `rotate`
  answers with the new name on stdout, and the old name lets nobody in
  from then on; `delete` answers with what it deleted. Each seat that a
  name opened stays, and the other name is left alone. Exit status 0; a
  refusal is one line on stderr, `podssh serve: ...`, and exit status 1.
  `rw` or `ro` means the name of that right of the connection's one
  shared shell; with two shared shells on one connection, the whole name
  is needed. A name that no shell of this connection holds reads the same
  whether another owner's shell holds it or none does. Only a connection
  that holds the owner's seat may ask: a login under a name runs nothing
  but its attach, and a second connection of the owner's key holds no
  shell, so each gets a failure reply, one line and a close. serve's log
  says that a key rotated or deleted a name, never which name. With
  OpenSSH, the first login opens a master (`ssh -o ControlMaster=yes -o
  ControlPath=SOCKET HOST`); then `echo rotate rw | ssh -S SOCKET -s HOST
  share@podssh` asks on that same connection.
- **Kept shells (T-159).** Under NAME, a login shell on a pty of the
  kernel can outlive its channel: `podssh ssh`'s `~d` (`env detach@podssh
  NAME`) keeps it as NAME, or `env keep@podssh NAME` before the shell keeps
  it if the client is lost with no `~d`. serve's layer then names
  `keep.v1` (`node_serve::keeps`), which T-158's client reads. One object
  holds each shell, and no channel owns it
  (`crates/podssh-ssh/src/server/kept.rs`): the pty's input and size, the
  child's process group, a ring of 256 KiB of its output (pod-term's
  `Ring`, which drops bytes only up to a boundary of the grammar, T-221),
  and the one channel attached now. The output goes to that channel and
  into the ring; with none, into the ring alone. `env attach@podssh NAME`
  before a shell request joins the shell of the same key by that name
  (`kept_join.rs`): the channel's own pty is closed and its size goes to
  the shell's, and it gets what came since the detach, then the shell's
  output; output that came while it caught up is sent in a next turn, and
  past 8 turns the rest is dropped and said on stderr, as is a part that
  the ring had dropped. Each attach is a new generation: input that an
  older channel queued is dropped, and an older channel's close ends
  nothing. One client has the shell at a time; `env take@podssh yes` takes
  it, and the other channel gets a line on stderr and its end with no
  status (255 for podssh). An attach whose `from@podssh` is the shell's
  own `PODSSH_SHELL_ID` (128 random bits in hex, in each shell that may be
  kept) is refused, and so is one of another key: a shell is found by its
  key and its name alone (`kept_shelf.rs`). A refusal is SUCCESS for the
  shell request, then its words on stderr and status 1. The subsystem
  `shells@podssh` lists the key's kept shells, `NAME attached OFFSET` or
  `NAME detached OFFSET`, then `NAME lost` for each that the last run kept.
  OFFSET counts the shell's output from its start: where it stands now, or
  where it stood at the detach (T-833). Before an attach, `env
  count@podssh OFFSET` replays from the offset that the client has, where
  the ring holds it; an older offset, one past the output, or `env
  reset@podssh yes` is a reset: one line on stderr that says so, then what
  the ring holds from its first boundary. serve chooses the reset itself,
  so a gap that cannot be served never repeats (EternalTerminal's running
  client never asks for its reset, `kept_replay.rs`). An attach with no
  offset, or a reset, first gets the modes in effect at the replay's first
  byte (before the reset's line, so a client's count never holds them),
  and once it has the shell, the pty one row shorter for 100 ms and then
  its size again, so that the program draws its screen again; an offset
  that the ring holds gets the bytes alone (T-161, `kept_screen.rs`,
  "Screen on attach" in `docs/terminal.md`). One attach at a time:
  a second one while the first one catches up is refused with a line, even
  with `take@podssh`. A kept shell's ticket is its key and its name: no
  secret of its own leaves serve, so none is carried, logged or shown. A kept
  shell waits `--keep-lease` (24 h by default, 30 days at most; 0 keeps
  none and names no `keep.v1`); `env lease@podssh SECONDS` asks for a
  shorter one. Its end hangs up the process group (SIGHUP, SIGCONT), then
  kills it after 10 s (`kept_run.rs`); a job in a group of its own, as job
  control makes, stays, as under sshd. A key keeps 4 shells at most, and
  serve 32. A shell that its client leaves with no `~d` and no
  `keep@podssh` is hung up as before, and a shell with `--share` or on
  serve's own tty is never kept (a detach there is refused with a line).
  serve writes the names to `serve-NAME.kept` beside its host key (mode
  0600, replaced whole by a rename from a name of random bits), and not
  during a stop, so that the next start says which shells ended with the
  last run. Under `--stdio` or `--listen` nothing is kept, and
  `--keep-lease` there is 64. `crates/podssh-ssh/tests/serve_keep.rs`
  holds each rule with russh's client.
- **The audit log (T-116).** `--audit-log FILE` appends one JSON object
  for each event (`server/audit/`): `serve.start` and `serve.stop` of a
  run, `serve.conn.open` and `serve.conn.close`, `serve.auth.accepted`,
  `serve.auth.refused` (a key offered or signed that serve refused, with
  its reason), `serve.session.start`, `serve.session.end` (the exit status
  or signal, the bytes each way, the duration), `serve.session.refused`,
  and `serve.forward.open`, `serve.forward.refused` and
  `serve.forward.close`. Each line has the keys of PodUtils' log schema
  (`schema` first, then `time`, `level`, `event` and `fields`). The fields
  hold the run's id (random, as two serve processes may share the file),
  the connection's, the channel's number, the key's fingerprint, and the
  login name, which is left out with `--share`, where a name of the table
  is the right to a shell. A line never holds key material, a token, a
  value of the environment or a session's bytes; a command line only with
  `--audit-commands`. The file is made with mode 0600, and one that is
  another user's, open to others or no regular file refuses the start
  (78). The lines go to a thread of their own, which appends each under
  the file's lock (`pod_core::lock`, 2 s at most); a write that fails is
  said once on stderr and stops no session.
- **The chain of the audit log (T-116, the donor study of #317).** Each
  line's `fields.prev` is the SHA-256 of the line before it, whichever
  process wrote that one; the file's first line holds 64 zeros. Each run's
  `serve.start` holds a coverage map: `auth`, `channel` and
  `forward.meta` are `recorded`; `exec` is `metadata`, or `recorded` with
  `--audit-commands`; `pty.in`, `pty.out`, `sftp.meta`, `sftp.content`
  and `forward.payload` are `declined`. `podssh serve --audit-verify FILE`
  recomputes the chain, refuses a command line in a run whose map
  declined it, names each run with no `serve.stop`, and prints the last
  line's SHA-256: 0 when it holds, 65 when it does not, 66 when FILE does
  not read. The chain finds an edit, an insertion, a removal and a cut of
  the head; a cut of the tail reads only as an unfinished run, which a
  copy of the last hash kept off the host finds. A write that a crash cut
  short gets its newline from the next writer, and the check names it.
- **A one-time code after the key (T-115).** `--totp FILE` makes a key
  that passes half of a login (`server/totp/`, `handler/auth.rs`): russh
  answers it with a partial success and `keyboard-interactive` next, and
  serve sends one prompt, `One-time code: `, with no echo. The code is RFC
  6238's (HMAC-SHA-1, 30 s, six digits; RFC 6238's and RFC 4226's vectors
  are unit tests), from the step before now to the step after it. FILE
  holds one secret in base32 (80 bits at least; spaces, dashes, case and
  `=` do not count); it is read as a key is (this user's, closed to
  others, no link), and one that is not a secret refuses the start (78),
  with no word of its text. The state is `FILE.used` (mode 0600, replaced
  whole under the lock of FILE): the last step whose code let a login in,
  so that no code of it or before it is taken again across the serve
  processes of `--stdio`, and each key's failures. A key that failed waits
  1 s, then twice as long after each failure, at most 60 s, and no code of
  it is judged meanwhile; failures an hour old are forgotten. Three wrong
  codes on one connection send the client back to its keys. A state that
  does not read refuses each code and says to remove it, as taking it as
  empty would take a code again. A partial success is bound to its login
  name, as RFC 4252 binds it; a `keyboard-interactive` with no key before
  it goes back to the keys. A name of `--share` logs in with no code. The
  check runs on a blocking thread, as another serve may hold the lock (2 s
  at most). `podssh serve --totp-new FILE` makes 160 random bits there,
  mode 0600, never over a file that is there (73), and prints its path
  alone: no secret goes to a terminal, a log or a command line.
- **A gateway in front of private hosts (T-836, drafted 2026-11-25).**
  `--gateway FILE` makes serve pick an upstream by the login name
  (`server/gateway/`). FILE is a list of blocks: `route PATTERN` (`*` and
  `?`), then `upstream HOST[:PORT]`, `host-key TYPE BASE64` (pinned),
  `principal NAME`, `ca-key FILE` (no passphrase, closed to others; beside
  FILE when relative), one `key TYPE BASE64` for each key that may take the
  route, and an optional `source-address LIST`. It is read as
  `authorized_keys` is (this user's, no link, writable by none else); a
  route that lacks a part, a part twice, an unknown word or a value that
  does not read refuses the whole file (78), with its line. The first
  route that matches decides; a key that it does not list is refused, and
  no later route is tried; a name that no route matches is refused, never
  sent on as `none`. `auth_publickey_offered` reads the table and dials
  nothing; `auth_publickey`, after russh verified the signature, makes a
  fresh Ed25519 key, has the route's CA sign a user certificate of it
  (podssh's own `cert::certify`, as `keygen -s`: the route's principal
  alone, from 60 s before now to 30 s after, `permit-pty` and
  `permit-port-forwarding` alone, the route's `source-address`), dials the
  upstream as a forward is dialed, checks its host key against the pin,
  and logs in with the certificate, all within 20 s; any failure refuses
  the login with one line on serve's stderr. The key id,
  `podssh-gateway route=PATTERN user=NAME key=SHA256:...`, is the line
  that the upstream's log ties to the user. Each session channel then has
  a twin at the upstream: pty, shell, exec, subsystem and env requests are
  sent on and answered with the upstream's own reply (20 s at most, after
  which the channel closes), window changes and signals are sent on, and
  data, stderr, EOF, the exit status, the exit signal and the close come
  back (`gateway/pump.rs`); each `direct-tcpip` is opened by the upstream.
  Each `tcpip-forward` (`-R`, T-1091) is asked of the upstream with the
  same address and port, within 20 s, and the client gets its answer: the
  port that it bound for port 0, or its refusal; 8 at most for a
  connection, the same address and port once, and `--no-forwarding`
  refuses each. Each `forwarded-tcpip` channel that the upstream opens on
  a port of such a forward is opened to the client with the client's own
  address of it, the upstream's port and originator, and carried by the
  same pump; one on a port that no forward here asked for is refused. A
  `cancel-tcpip-forward` goes to the upstream for a forward that it
  granted here alone. Each refusal of `-R` is one line on serve's stderr,
  a `serve.forward.refused` line with `remote: true` in the audit log,
  and an `SSH_MSG_DEBUG` to the client (`gateway/remote.rs`,
  `gateway/handler_forward.rs`). The client's window opens as the upstream
  takes its bytes. X11, agent forwarding and Unix sockets are refused. The
  upstream's end ends
  the client's connection. SIGHUP reads FILE again, keeping the routes
  before when it does not read. The flags of serve's own sessions are a
  usage error with it (64). A compromised gateway holds each route's CA:
  it can mint a login for that principal until the upstream drops the CA,
  and holds no key of a user (T-836's Decision).
- **A gateway of the net (T-902, drafted 2026-11-25, unreleased).**
  `--gateway net:NAME` takes the routes of the section NAME of the net's
  document that this host holds (`podssh net gateway set`, above), read by
  the route file's one reader (`routes::plan`), and each CA key from the
  files of `--gateway-ca FILE` (repeatable; read as `ca-key FILE` is): a
  route whose CA public key is none of them is left out with one line,
  and the others are taken. `--net-url URL --net-owner KEY` (with
  `--net-ttl` and `--net-stale`) fetch the document as `podssh node` does
  (T-715, Q105), with no fetch at the start while the copy from the URL is
  younger than its TTL, so that `--stdio`, which starts once for each
  client, sends one GET each TTL. A read that fails (no document, a
  signature that fails, a fetch that fails) keeps the routes in force with
  one line; a newer serial that verifies is swapped in at the next look
  (each 5 s, NAME and `--listen`) or at SIGHUP, whatever it holds: a route
  or a section that the owner removed lets nobody in by it, and a section
  that this podssh does not read lets nobody in either. A document past its
  end, or a copy of `--net-url` past its stale window, refuses each login
  until a newer one comes. At the start: no `--gateway-ca`, a bad NAME, or
  `--gateway-ca` and the `--net-*` flags without `net:NAME` are 64; no
  document, no route taken, a document past its end and a CA key that
  others may read are 78 (`crates/podssh-cli/src/serve_gateway_net.rs`).
  `--print-unit` writes `--gateway` and these flags into the unit.
- **A gateway that an approval service decides (T-1087, drafted
  2026-12-02, unreleased; made for the operator's eph-ssh).** `--gateway
  approve:URL` asks the service at URL (https, or http to a loopback
  address) for each login, with the bearer token of `--gateway-token FILE`
  (this user's, 0600, trimmed, never printed). After a key signs, `POST
  URL/login` sends the target (the login name when it reads
  `(eph|keep|shared|shared-keep)-[a-z0-9-]{1,40}`, else null), the user, the lane, the key and the
  client. `granted` names an upstream `IP:PORT`, which must be in a network
  of `--gateway-upstream-net` (repeatable, `100.64.0.0/10` by default), its
  host key and its principal; serve logs in there by a certificate of the
  one `--gateway-ca`, as a route does. `pending` lets the client in with no
  upstream: its session channels are held, pty and env answered at once,
  and the first shell, exec or subsystem says the URL and the code on
  stderr and polls `GET URL/wait/REQUEST` for `--gateway-hold` s (30) or,
  with a pty, `--gateway-hold-pty` s (600). A grant logs in upstream, opens
  the twin channel, replays the held requests and the start, and pumps as
  a route's session does; a denial, an expiry, the hold's end or a service
  that fails says why and ends the channel with exit status 255. A
  `direct-tcpip` while pending is refused with the URL, and so is a
  `tcpip-forward`: OpenSSH asks it before the session that would wait, and
  russh answers a global request at once, so `ssh -R` is run again once
  approved (T-1091). `denied`,
  `unknown`, a status other than 200 or an answer that does not read
  refuse the key, and the client may try its next one (8 asks at most for
  a connection). A client with no key gets keyboard-interactive with the
  URL as its instruction and no prompt, and waits up to
  `--gateway-hold-pty`; its approval is for that connection alone. The
  first line picks the lane: `SSH-` is the direct lane, whose client is the
  TCP peer; `PODSSH-VIA v1 TARGET CLIENT-IP TIME NONCE MAC` is the
  service's WebSocket lane, its HMAC-SHA256 keyed with the trimmed text of
  `--gateway-via-key FILE` and checked in constant time, its time within
  120 s, the line 256 bytes at most, its nonce taken once in 240 s by a
  serve of `--listen`; any other line, a mac that fails, a nonce taken
  already or no line within 10 s closes the connection. Under `--listen`
  a client with no key waits within `--login-timeout` (60 s by default),
  so the gateway's unit gives one longer than `--gateway-hold-pty`.
  `--gateway-label WORD` heads each line that the client is shown. The audit log writes a
  `serve.gateway.decision` line for each answer: who, the target, the
  decision (`crates/podssh-cli/src/serve_gateway_approve.rs`,
  `crates/podssh-ssh/src/server/gateway/approve/mod.rs`).
- **Exit codes.** 0 when the client left, after a stop, and after a reload
  that ended the session (T-842); 255 when the
  connection failed; 64 without `--stdio`, with a terminal on stdin, or
  with `--shell` and `--no-shell`, or `--gateway` with a flag of serve's
  own sessions; 78 as above; 70 on Windows.

## `podssh mux`

`podssh mux` (T-1082, GitHub #373) holds one warm connection for each host
in the background, so that each command and each forward of that host
reuses it, with no new handshake and no new login. Win32-OpenSSH has no
`ControlMaster`; `podssh mux` gives one on Windows too.

- **Two multiplexers.** On Unix `podssh mux` with no home is a front over the control
  master of `podssh ssh` ("Connection sharing" above, T-039), with no
  second protocol: `start` runs `podssh ssh -f -M -N -S SOCKET -o
  ControlPersist=TIME` with the connection flags given; `exec`, `forward`,
  `check` and `stop` are its clients (`-S`, `-O forward`, `-O cancel`, `-O
  check`, `-O exit`). OpenSSH's `ssh -S SOCKET` works with it too. Windows
  cannot pass a process's stdin, stdout and stderr to another, which that
  protocol needs (`podssh ssh` refuses `-M`, `-S` and `-O` there), so the
  daemon is `start` itself, sent into the background as `-f` sends a run
  (T-380, T-383), on a named pipe; `exec` carries the command's bytes over
  the pipe in frames (`crates/podssh-cli/src/mux/frame.rs`), also those of a
  terminal.
  That daemon is the engine (`crates/podssh-cli/src/mux/engine/`), which has
  no system in it: on Unix it runs for a mux of a home (below), on a Unix
  socket, with the same frames.
- **A home** (`--home DIR`, else `PODSSH_MUX_HOME`): one installation of
  muxes, apart from this user's own and from each other home. `start` makes
  DIR, and `DIR/run` with mode 0700; the socket is `DIR/run/KEY.sock`, mode
  0600, or where that is too long for a socket's address a name of two
  digests in `/tmp/podssh-UID/mux-homes`; the pipe is
  `\\.\pipe\podssh-muxhome-USER-HOME-KEY`, HOME a digest of DIR's real
  path. Each end reads the user of the other from the system. A socket that
  nobody serves is replaced, and starts at once take turns by
  `DIR/run/KEY.lock`. With a home, 69 (not 255) says that no mux of HOST
  answers, and `ssh -S` does not work with the mux.
  `DIR/log` holds the logs of its muxes (`mux-PID.log`; a `start` removes the
  old ones after 7 days) and `DIR/cache` its `accepted-keys.txt` and
  `kex-first.txt`; `PODSSH_CACHE_DIR=none` keeps neither.
- **Sessions open ahead** (#456): the engine keeps 3 session channels open
  (`start --ahead N`, 0 to 8), so that a command goes out in one flight, not
  two (`crates/podssh-ssh/src/warm/sessions.rs`). The first of them opens with the
  login, so that a command right after it takes one flight too. They count towards sshd's
  `MaxSessions`: at that limit a command takes one of them, or waits for a
  session to end, with a line each 5 s. Only a refusal while sessions of the
  mux are open is read as the limit; another one is said at once (255), and
  nothing is opened ahead for 60 s. The request waits for no answer: the
  pty's request, the command and stdin follow one another, and the end of
  stdin comes after them. The control master of Unix keeps as many open, from
  the start for `mux start` and `podssh ssh -M -N`, else from its first client
  on; at the limit it gives the server's refusal, as OpenSSH's client then
  connects alone.
- **Sessions on a silent line** (T-1385, `crates/podssh-cli/src/mux/engine/pool/answered.rs`). An idle warm
  connection takes one command in one round trip. While a command holds or waits for a session on that connection,
  each further command first waits for its own SSH ping reply. The pings can travel together. Output from
  another session cannot release them. A break just after an answer can still leave commands in flight.
  Ending a machine closes the spare sessions before waiting for the commands.
- **A command beside a copy** (#456): a mux keeps no more of a download in
  flight than the path holds, its rate times its own round trip, for all
  channels together, so that a command's answer waits behind no queue
  (`crates/podssh-ssh/src/pace/even.rs`). While the first copy of a
  connection finds the rate, a queue can stand for about a second; the next
  copy within 10 minutes starts from what is known. An upload's window is the
  server's. On each connection a channel with no pty takes messages of 32 KiB
  and one of `podssh ssh` with a pty 4 KiB; once the rate is measured, new
  channels take 32 KiB from 20 Mbit/s on and 4 KiB under 15
  (`crates/podssh-ssh/src/pace/packet.rs`), and the sessions that wait open
  are replaced to fit.
- **More commands than sessions** (#457,
  `crates/podssh-cli/src/mux/engine/inner.rs`): once fewer than 5 sessions
  are free (half of a smaller limit), the engine opens a further SSH
  connection inside the first, several at once for a burst, 4 at most: a
  `direct-tcpip` channel to the server's own address, and a login over it
  with the options of the first, so the same key and the same pinned host
  key. The address comes from `echo $SSH_CONNECTION`, asked once for each
  machine when two commands first meet; the `sshd` of Windows is asked in the
  words of `cmd.exe` and PowerShell too (T-1452). Where the server refuses the forward,
  one session carries the bytes, by socat, python3, nc or bash there, and the
  burst leaves it room. A failure is one line, and the next try waits 60 s.
  After a burst each connection keeps up to 8 sessions open. An inner
  connection that does not answer gets no new command. After 2 min with no
  more than the usual demand the unused ones end.
- **A command beside an upload to Windows** (T-1340,
  `crates/podssh-cli/src/mux/engine/inner_bulk.rs`): the `sshd` of Windows
  notices the end of a command late while the same connection brings it a
  large upload. When an upload passes 8 MiB/s, the engine opens one of the
  connections above, and new commands go where no upload is; the upload stays
  where it is. Where no such connection comes, or each is full, a command
  takes the first one, as before. To other servers nothing changes.
- **Both ways at once** (#455): each end of the local stream reads on while
  it writes, so a command that writes and reads much at once does not stop
  the stream. So does the control master (`crates/podssh-ssh/src/mux/mpump.rs`).
  A client that stops reading stops its own command alone: the channel's
  window opens as the client takes the bytes (russh patch 23).
- **A lost connection** (#458): the engine makes it again by itself
  (`crates/podssh-cli/src/mux/engine/link/`): at once, then after 0.5, 1,
  1.5 and 2 s, then after a tenth of the time that the host is away, up to a
  minute, each a little longer at random. A host key that is refused, and a
  program of the way that ends with 77 or 78, is tried every minute. A login
  that the SSH server refuses is tried after 1, 2, 4, 8 and then each 15
  minutes, as fail2ban bans an address that comes more often; there a command
  is no try and gets 77 at once, but a `start` and a changed key or
  certificate file (seen within a minute, by a command at once) are. Else
  whoever wants a connection shortens the pause: a command or a
  `start` is a try at once where the last one ended over 5 s ago. For a
  refused host a command that comes sooner gets the refusal at once, and a
  `start` waits for its own try. A command that was not sent waits, says why after 1.5 s and
  then every 5 s, and goes to the next connection; `exec --wait SECONDS` or
  `-o ConnectTimeout=SECONDS` ends that wait (75, `sent` false), and a refusal
  ends it at once (77; 78 for a bad setting). A command that was sent ends
  with 255, `lost` true and a line that it may still run there: it is never
  sent again. Each connection is asked every 10 s (3 s with work on it, and for 5 min after
  a command; 1.5 s in the first minute after one). A command that comes when no byte
  came for 2 s, or while an answer takes longer than two round
  trips and 1 s, is held back, not sent: the answer lets it go, one round trip
  later where the machine is well, else the next
  connection takes it. So only a command sent within 2 s of a silent break can be lost;
  behind a jump host also one sent soon after a byte of the jump host itself. An
  answer that takes over 2 s makes it silent, not lost: its commands stay,
  with a line each 5 s, one second connection takes the new ones, and the
  silent one ends once idle, after 10 min with no answer, or once the second
  one has answered for 30 s (after a long break for as long as the silence
  was before it, 130 s at most, as TCP doubles its pauses). A
  `ServerAliveInterval` that `start` got, times `ServerAliveCountMax` (3 with
  none), takes the place of the 10 min; 0 is no limit. The second login never ends a session
  that negotiated resumption (T-1413). This includes sessions on `node://`,
  `iroh:`, `derp:`, a node's `cf://` and a relay with that layer. Its road says
  that a link is lost, and the far side keeps the session for its
  `--resume-deadline` (10 min by default). So it stays with its commands,
  whoever else answers, until its road is back, that time is over, or the far
  side does not know the session. Only a limit that the user gave
  (`--silent-limit` of a machine, `ServerAliveInterval` of `start`) ends it
  sooner. Older homes saved 600 s for both the default and an explicit 10 min.
  To apply that limit during a road loss too, set it again with `change`.
  A silent resumable connection takes neither of the two places. If the second one goes
  silent too, a third is made, up to eight in all. New work then waits for a place.
  `mux.log` (with no home the log of the mux) says when a connection begins to
  wait for its road and until when at most, when it has it again, and why one
  ended with its commands. A way whose program carries the connection (`exec:`) cannot say
  that, and nobody here knows whether its line comes back. So it stays as well while the program lives,
  for the 10 min (`--silent-limit`) at most, and takes neither of the two places. With `--no-resume` the
  rule of 30 s holds. After one silence new work goes back to the connection that has work. One that was
  silent twice within 10 min is sick: new work, and with it the tunnels, stays on the other one, and the sick one
  ends once its commands did. After a sleep of
  this host, or a change of its default route or of its address there, each connection is
  asked at once (`crates/podssh-cli/src/mux/engine/host_watch.rs`). Windows and macOS tell of the change
  themselves; Linux, and each system beside that, is looked at every 2 s. `-L` and `-D` serve on over the next connection. A mux with
  no home (Windows) ends when a later login is refused, as it may need a
  person. In a home the mux stays, and its `start` waits for a host that is
  away. `start --no-reconnect` ends the mux with its first connection (255).
  The local request `status` gives the machine's state as JSON, and so does
  `check`.
- **A `start` that is given up** leaves nothing: until it is ready the run in
  the background writes a line that says nothing on the pipe to its `start`
  every half a second (`crates/podssh-cli/src/detach/starter.rs`), and ends
  with its program once that fails. `start --wait SECONDS` ends with 75 and
  the reason. A `start` that finds a mux sends it the request `up`
  (`crates/podssh-cli/src/mux/engine/up.rs`) where it is not connected, and
  gives 0 only once it is, and once that mux's own `start` has heard of it.
- **A lock file** (`crates/podssh-cli/src/mux/engine/gate.rs`): `start --lock-file FILE` of a mux of a home, and of
  each on Windows (64 for a control master), and `mux add` and `mux change` of a machine.
  A session start, direct channel open or remote listener request that observes FILE at its final check is refused before writer handoff. Exec gives 77, `sent` false, `kind`
  `refused`, `reason_code` `locked`, and `error` is `locked: ` with the first line of FILE, made printable, 200
  characters at most. An empty FILE and one that is no regular file lock too (`the lock file gives no reason`). So does
  one that cannot be read, as a right is missing or its disk fails: `the lock file cannot be read: ` and the
  system's reason. No FILE is no lock.
  - The final observation follows PTY and environment setup and writer reservation. Direct TCP and socket opens
    (`-L`, `-D`, `-W`) and remote listener requests also take receipts. An open with a lost answer is unknown.
    An independent file rename can race the observation. The lock cannot recall a request already handed to
    the SSH writer or the forwarding helper. Existing streams and SFTP sessions can continue carrying work.
  - What runs goes on, and so does the connection: a lock ends none and makes none. The mux connects again after a
    loss by itself, and `start` waits for the connection as always. `stop` is what ends a connection.
  - Stock `ssh` through the mux has the line on its stderr (`podssh: locked: LINE`) and ends with 255, its own code; `-W`,
    `-L` and `-D` get it as the reason that the channel did not open. A stream that comes to a `-R` on the far side is
    refused there. A `-R` keeps its port; where the connection is lost it waits for the end of the lock (`refused`,
    `locked` in its row) and is then back by itself. `forward add` and `tunnel add` are refused and keep nothing;
    `rm`, `remove`, `check`, `status` and `stop` work.
  - A relative FILE is read from the directory where `start`, `add` or `change` runs, and kept as a whole path;
    `none` is no file. Write FILE under another name and rename it, so that its line is whole from the first
    moment. A lock-file read gets 2 s on its own thread, 250 ms for a status. A timeout counts as locked, for this
    machine alone. Where a retiring process cannot read the registry in that time it gives 75 and `busy_elsewhere`.
  - `check` writes `locked` in place of `running`, and gives 77 with the line on stderr. The rows of `status` have
    `lock_file`, `locked` and `lock_reason` (LINE alone); `state` stays that of the connection. A `start` with a
    lock file that finds a mux without that one gives 78 and changes nothing. `add` and `change` give 75 where the
    process that runs did not confirm the file. A retiring process reads the current registry for new work on
    existing clients. It holds the shared registry lock through writer handoff. An updated lock path therefore
    applies to its stock SSH sessions as well. If the older process lacks this capability, stop it before updating.
- **A mux that stands still** (`crates/podssh-cli/src/mux/client/reach.rs`):
  a socket or a pipe that is there and gives no answer is waited for, with a
  line after 6 s and then every 5 s, for 60 s or `--wait SECONDS`; then 75,
  `reason_code` `no_answer` while no command can have gone. A bounded exec first asks the local mux to answer.
  Its wait ends once the command goes out: that runs as long as it takes.
  It is never "no mux" (69), and no second one is made.
- **Whether a command went** (`crates/podssh-cli/src/mux/client_exec/exchange.rs`, `crates/podssh-cli/src/mux/engine/exec.rs`):
  once a session is there the mux says so, and sends the command only after the client answered. Until the client
  wrote that answer nothing ran, whatever ended the wait: a deadline gives 75 and `no_answer`, and a mux that was
  killed `not_running` (69 in a home), both with `sent` false. Such a command may be given again. From the answer on
  an end with no reply gives 255, `sent` true and `kind` `unknown`. A client that does not answer within 10 s gives its session back (75, `no_answer`).
  The lock file and the stop are looked at after the answer. A mux of `v1.1.0-beta.5` or older asks for no answer: what was
  submitted there is unknown until its reply. Its client gives no answer, and is served as before.
- `exec --result FILE`: an old FILE is removed before anything is sent, and
  one JSON object is written at
  the end, under another name and then renamed: `schema` (1), `id` (engine `--id NAME` or random, else null), `ok`, `sent`
  (false: surely nothing ran), `exit_code` or `signal` of the command,
  `lost` (true: the connection was lost after the command was sent), and
  `error`, `reason_code` and `kind` where podssh failed. `kind` is `retry`
  and `refused` only where nothing ran; after the send it is `unknown`. A
  field with no value is `null`. A usage error writes one too, also one that
  the parser finds (`crates/podssh-cli/src/mux/outcome/before.rs`). The engine sends the command only after the client's
  answer, so `sent` is never false for a command that ran. A FILE
  that cannot be written is 73 before anything is sent. Where the disk fills up while the command runs, a command that gave 0
  gives 74, with a line. A Unix control master that cannot confirm the start
  after submission gives the client 255, `sent` true and `kind` `unknown`.
  The remote command itself can exit with 69, 75 or 77. Inspect the result
  before deciding what happened. Never retry with a missing or unknown result.
- `podssh mux start [OPTIONS] HOST`: the connection flags of `podssh ssh`
  (`-p`, `-l`, `-i`, `-o`, `-F`, `-J`, the relay's flags, `--direct`) and
  the `Host` blocks of ssh_config. A password, a passphrase or a new host
  key is asked on this terminal, as `-f` asks them. It exits 0 once the
  connection is up, with the place of the mux on stdout, and the line of
  `-f` (its pid and its log) on stderr; 0 at once, with a line, when a mux
  of HOST is connected already; else the connection's code (255 for a
  connection or a login that failed). That line names each `-R`, `-L`, `-D`,
  `--control-persist` and connection flag that this `start` gave and the
  running mux did not take, and `podssh mux forward add` (T-1114): adding
  them would make a second `start` fail at its bind. `start` also takes the
  flags of a node, `--pair-file`, `--client-key`, `--node-key`, `--no-e2e`
  and `--no-resume` (T-1156), with the words of `ssh`; on Unix it keeps
  them in `KEY.flags` beside the socket (mode 0600, a key's words left out),
  and `check -v` and `exec -v` say them in one line on stderr. Two starts of one host
  at once take turns, on Unix (T-1132) and on Windows (T-1182),
  `crates/podssh-cli/src/mux/turn.rs`: on Windows the lock `KEY.lock` is in the
  cache's `mux` directory, and the file stays there. On Unix:
  the master makes its socket before it connects, so a second `start` in
  that window found it taken and failed at its bind with 255. Each `start`
  now holds `KEY.lock` beside the socket for its whole start; the next waits
  (120 s at most, then 75), then finds the mux and says so with 0. The
  holder removes the file before it lets go, and a waiter tries again when
  its lock's file is no longer named, so no file stays. `-L` and `-D` of
  `start` are served by the mux. `--control-persist yes|no|TIME`: the mux
  ends after TIME with no client (a forward is no client, as for OpenSSH's
  `ControlPersist`); `yes`, the default, keeps it until `stop`, and on Unix
  with no home until the end of its connection; `no` is the same (a mux has
  no session of its own).
- `podssh mux exec [-n] [-t] HOST [COMMAND]`: COMMAND through the mux, with
  this process's stdin, stdout and stderr; the exit code is the command's,
  or 255 when no mux of HOST answers or the mux ended before the status.
  A connection lost in the command says so in one line, as `podssh ssh`
  says it: the client's hello asks the extension `lost@podssh`, and the
  master then sends a FAILURE with that line after SESSION_OPENED
  (T-1114); OpenSSH's client asks none, so it reads none.
  **A terminal (T-1352)**, for each mux and on each system
  (`crates/podssh-cli/src/mux/client_exec/term.rs`): with no COMMAND the
  login shell opens, and an empty COMMAND is refused (64), as it is most often
  a variable with nothing in it. Who gets a pty is as in OpenSSH: the shell
  and `-t` where stdin is a terminal, `-tt` always, `-T` never; a `-t` with no
  terminal says `Pseudo-terminal will not be allocated because stdin is not a
  terminal.` and runs with none. The pty has the size, the modes and the `TERM`
  of the terminal here, and each change of the size follows. The terminal goes
  raw once the mux sent the request, and the keys are read from then on. `~.`
  ends the session and `~?` lists the escapes; `-e CHAR` and `-e none` as in
  `podssh ssh`. `~R`, `~#`, `~Z` and `~C` need the connection, which the mux
  has, so they go to the host as they were typed. The terminal is as it was
  after each end: the shell's, `~.`, SIGTERM, SIGHUP, SIGINT and SIGQUIT
  (one that was ignored at the start, as by `nohup`, stays so), a lost
  connection, and the end of the mux. `kill -9` leaves it raw, as with
  OpenSSH. An end that is not the shell's gives 255, `reason_code`
  `interrupted` or `connection_lost`. `--wait` bounds the start of a session
  and not the session. `--record FILE` (a mux of a home, and Windows) keeps
  what was shown, as in `podssh ssh`; 73 where FILE exists. A raw screen gets
  no line of the mux: that a machine is silent stands in the window's title,
  where `podssh ssh` puts its notice (`PODSSH_TITLE_STACK`). `podssh ssh`'s
  local echo, ZMODEM and frames are not there. The variables of `SetEnv` and
  `SendEnv` are not sent, as for each command of a mux.
  A client that is killed ends its command, also one that writes nothing,
  which an sshd leaves running when only its channel closes
  (`crates/podssh-ssh/src/warm/hang_up.rs`): the command's process group gets
  HUP, then TERM a second later where the channel has not closed, then the
  close. A command that heeds neither runs on, and keeps no session of the
  mux. A client whose reader of stdout went (`| head`) waits 2 s for the
  status first. A normal end and the end of stdin send no signal. The same
  holds for a killed stock `ssh` that goes through the mux (`server/gateway/pump.rs`);
  its subsystem (`sftp`) gets no signal, and ends with its input.
- `podssh mux forward add|rm -L SPEC HOST` (or `-D SPEC`, `-R SPEC`): one forward
  opened or closed live on the mux; the other forwards and the commands
  that run stay. A refusal (a port in use, a forward that is not there) is
  255 with the reason. `forward add` reads `PODSSH_LISTEN` before it asks
  the mux (78 with `no`): the mux read it at its own start.
- `podssh mux ssh-config HOST [NAME]` (#459; a mux of a home, and each mux on
  Windows; 64 for a control master, whose socket takes `ssh -S`) writes the
  `Host NAME` block that leads stock `ssh`, `scp`, `sftp`, `rsync`, `git` and
  editors to the mux of HOST: put it above each `Host *`. NAME is HOST with
  no login name where none is given; a name that a `Host` line cannot hold
  is 64. Its `ProxyCommand` is `podssh mux connect HOST`, which joins stdin
  and stdout to the local stream: 0 at the end, 69 with a home (255 with
  none) when no mux of HOST answers, 74 for a stream that broke (with
  `[cause: unavailable]` on its line, "Exit codes"), 77 for a
  mux of another user. The mux tells SSH from a request by the first byte
  and is an SSH server for it (`crates/podssh-ssh/src/warm/endpoint.rs`): no
  key is asked, as the stream lets this user alone in; `env` and `pty-req`
  are answered here and go out with the command; `-L`, `-D` and `-W` go
  over the mux's connection; agent and X11 forwarding are refused. Its
  Ed25519 key is `ssh_host_key` in the directory of the locks (0600, made
  once), and `known_hosts` beside it pins it for the block.
- **A block starts its mux** (`crates/podssh-cli/src/mux/connect/begin.rs`):
  the `ProxyCommand` of a block for a mux of one host has `--start`, then the
  flags of `start` that `ssh-config` got: `podssh mux ssh-config -i KEY -p PORT
  HOST`. So an editor that opens a host with no mux running gets one. A path is
  written whole; a URL with a password, and `-o SetEnv`, are refused (64), as
  the block is a file that people copy. `ssh-config` makes a home that is
  missing. Where `connect --start` finds no mux, it takes the turn of the
  start (`KEY.lock`) and runs `mux start` with these flags and
  `BatchMode=yes`: it asks nobody, as the terminal is that of ssh. Of many
  clients at once one starts it. The others wait and use its mux, or give its
  reason (`KEY.failed` beside the lock) with no dial of their own. The mux gets
  no stream, console, session or job of its starter. A start that fails gives
  one line on stderr and the code of `start`: 75 past `--wait` (60 s with
  none), 77 or 78 in a home, else 255; nothing stays. ssh itself then gives
  255. `mux stop HOST` leaves the mark `KEY.stopped`, also where no mux runs:
  An automatic start checks the mark after binding and before dialing. Its readiness reply cannot clear the mark.
  A single-host stop that cannot write the mark gives 73 even if the daemon acknowledged the stop.
  `connect` then says that it was stopped (69 in a home, else 255), until a
  `mux start HOST`. A block with no `--start` starts nothing; `ssh-config --no-start HOST` writes such a one. With
  `--lock-file FILE` in the block no mux is started while FILE is there: ssh says `locked: LINE`, and no login is
  made. The mux that starts has the file. A mux that runs already is used as it is: where it was started
  without FILE, it has no lock, and only `start` says so (78). The block of a machine
  of a home needs none: `connect` starts the home by itself, but not one that
  was stopped. A `start` reads the user's ssh_config too, and passes over each
  `Host` block whose `ProxyCommand` runs `mux connect`: with a host's own block
  below, `ssh-config HOST` needs no flag.
- **Standing tunnels** (GitHub #460; a mux of a home, and Windows): `-R` of
  `start` and `forward add`, and `-L` and `-D`, live until `rm`, not until
  the end of a connection (`crates/podssh-cli/src/mux/engine/tunnels.rs`).
  After a break each `-R` is asked for again at once, all in one flight. A
  refused one is asked again each second, after ten tries slower, up to
  15 s, until `rm`. `forward add -R` waits up to 8 s and gives 75 where the
  tunnel is not up by then; it is kept. The same one again is no error, and the
  same place with another target moves it: open streams stay. `rm` returns
  once the server said that the port is free. With no bind address the
  server is asked for `127.0.0.1`, not for `localhost` as `podssh ssh -R`
  asks: an sshd says yes for `localhost` where it got `::1` alone, and
  another program can then have `127.0.0.1`. A `-R` of an SSH client that
  goes through the mux is kept in the same table, so a port that a tunnel
  has is refused to a client, and the other way round, with who has it.
  `forward list HOST` writes the forward, `up`, `waiting` or `refused`, the
  open and all its connections, and the last failure, with a tab between.
  A `-L` or `-D` has at most 1024 connections at once; one more is closed at
  once, and the log says so.
  The requests on the local stream are `tunnel-add`, `tunnel-remove` and
  `tunnels`, with the rows of the JSON contract.
- **A port that a dead session holds**: an sshd that does not see the break
  (`ClientAliveInterval 0`) keeps the session and its port. Each connection
  therefore asks once, in a session of its own, which process the parent of
  its shell is: pid, start time and boot id, which no later process shares.
  It is noted only for an `sshd` or `sshd-session` of this user that is no
  listener. When a port is refused, a script (`tunnels/held.sh`: plain sh,
  no root) reads who listens from `/proc/net/tcp` and `tcp6`. Where that is
  this user, it ends (TERM, after 2 s KILL) the noted process whose
  connection has ended here and that has the listening socket, after it read
  the three values again. Under an sshd of root the kernel hides the sockets
  of a session: there it is the noted session that asked for the port, where
  no process that can be seen has the socket. No other process is ever signalled: for a program,
  another mux or another user the row says `held_by` `foreign` and the name
  where it can be read. With no `/proc`, a forced command, or a server that
  is no sshd nothing is noted, and the port waits for its server.
- **An sshd that forbids forwards** (`DisableForwarding yes`,
  `AllowTcpForwarding no`): one helper in one session carries the `-R`, and
  the `-L` and `-D` to the machine's loopback
  (`crates/podssh-ssh/src/warm/helper/`). It is `podssh mux helper` where a
  podssh there answers `podssh mux helper probe`, else `python3` with
  `program.py`; with neither the tunnel is `refused` and names both. Each
  stream has a window of its own (2 MiB), so a slow program holds its own
  stream, and no byte is dropped. It listens and connects on loopback only.
- `podssh mux check HOST` writes `running`, the pid and the place, with a
  tab between them, and gives 0; an engine that is not connected has its
  state there (`connecting`, `silent`, `down`: 75; `refused`: 77 or 78; `locked`: 77) and
  the reason on stderr; `podssh mux stop HOST` ends the mux and its connection;
  `podssh mux list` writes four fields for each mux of this user: its host
  as `start` named it, `running` and the pid (or `no-answer` and `-`), and
  its place. Each exits 255 when no mux of HOST answers, as OpenSSH's `-O`
  does with no master.
- **The place.** Each subcommand names the host as `start` named it. A host
  of letters, digits, `.`, `_`, `-` and `@` (64 at most) is the KEY of its
  place; another gets its plain part and a digest of the whole, and a
  client takes that KEY too. On Unix the place is `KEY.sock` in the
  directory `mux` of the first directory of the cache whose path fits a
  socket's address (else the next, such as the temporary directory), made
  mode 0700, the socket mode 0600, a client of another user closed (the
  master's own check). `KEY.host` beside it (0600, a new file and a
  rename) keeps the host as `start` named it, for `list`; a file whose
  host has another KEY is not taken (T-1114). On Windows it is the pipe
  `\\.\pipe\podssh-mux-USER-KEY~DIGEST`, DIGEST the SHA-256 of the exact name,
  USER a digest of this user's SID: its security descriptor has one entry,
  this user's, its first instance is made with
  `FILE_FLAG_FIRST_PIPE_INSTANCE` and refuses remote clients, the daemon
  closes a client whose process runs as another user, and a client sends
  no command to a pipe whose server runs as another user (77); the
  daemon's reply to `check` carries the host, for `list`.
- **A listener that the user asks for** (AGENTS.md, rule 2): `start` alone
  makes the socket or the pipe, after `PODSSH_LISTEN` (78 with `no`), and
  the bind is the probe; `forward add` reads `PODSSH_LISTEN` too, before it
  asks the mux for a listener. A podssh started again by `-f` is no helper (Q61).
- **The risk:** each program that runs as you can run commands through the
  mux, as it can with your keys. No key, password or token crosses the
  socket or the pipe.
- Exit codes: 0; 64 a usage error; 69 no mux of HOST in the home; 73 a FILE of
  `--result` that cannot be written; 74 output of the command that could not be
  written; 75 a command that waited for its `ConnectTimeout` or `--wait` and
  was not sent, a `start` at the end of `--wait`, a `check` of a mux that is not
  connected, or a mux that gives no answer; 77 a pipe or a socket of another user,
  a login or a host key that is refused (`exec` of the engine, `start` in
  a home), or a lock file that is there; 78 `PODSSH_LISTEN=no` (at `start` or `forward add`), or no place
  for the socket; 255 no mux of HOST, a refused forward, a connection lost in a
  command, or a connection or a login that failed at `start`; else
  the command's status for `exec`.

### A home of machines

`--home DIR`, or `PODSSH_MUX_HOME`, names one installation of `podssh mux` for a program that keeps many
machines (`crates/podssh-cli/src/mux/home/`). Two homes never meet. The mux of one host, above, stays as it is.

- **Whose it is.** A home is its user's alone, as its registry names programs that are started: a directory of
  another user gives 77 to each command, and nothing in it is read or changed; root and an administrator are other users too. On
  Windows an administrator's directories are owned by the group Administrators, so there the owner is the one
  account that the access list lets write, and a list that names two, or nobody in a home that is in use, is
  refused with the `icacls` line that takes it. A new home belongs to its user by its SID, and lets in that user
  and SYSTEM.
- **Processes.** One process (`mux run`) holds all machines, each as a set of tasks of its own: a fault of the
  program in one starts that one again, and the others go on. `mux start --all --processes each` gives each
  machine a process of its own instead, which costs about 1.5 MiB more for each; `one` is the way back, and the
  home keeps the choice. A guard (`mux guard`) starts a process again when it ended, after a pause of 0.2 s that
  grows to 30 s; a run of 10 s makes it short again. `run` and `guard` are internal words. The lock of a name says
  who runs, never a number in a file. The guard holds no connection: when it is killed, the machines go on, and
  their process starts a new guard about a second later, as does the next call. A guard's lock makes it the only
  one of its home. A kill of the process of the machines loses the commands that run on them; each client says so
  (255), none is run twice, and the machines connect again.
- **`--no-start`**, for a program that ends a home to end its work: `mux exec` and `mux connect` with it start nothing,
  and `mux ssh-config` with it writes it into the block for stock `ssh`. Where neither the guard nor the machine's
  process runs, `exec` gives 69 at once, with `sent` false and `reason_code` `not_running`, whether the home was
  stopped or killed. A command that waits, and whose process ends before it was sent, gives the same: without the
  flag it goes to the next process. While the guard runs, it starts a killed process again, and a command that comes
  then uses that one; `mux stop --all` ends all. Stock `ssh` has the line on its stderr and gives 255. No `exec`
  starts a mux of one host, with or without the flag.
- `mux add NAME --host-key KEY [--alias NAME] [--silent-limit TIME] [--dial-limit TIME] [--idle-limit TIME]
  [--valid-until TIME] [--ahead N] [--lock-file FILE] [--fallback WORDS] [--] [OPTIONS] [USER@]HOST`: the words after `--` are those of `podssh ssh`. Without a key it gives 78.
  `mux change NAME` takes the same flags and changes what is given: another key or other words end the old
  connection at once, and a command that waits uses the new one. `mux remove NAME` ends its connection and
  drops the tunnels ("The end of a machine" below). No other machine is touched. The entries are in `DIR/registry.json` (mode 0600),
  changed under a lock and replaced whole. A damaged file is named and never written over; fields that a newer
  podssh wrote stay.
- `mux tunnel add|remove NAME -R|-L|-D SPEC` and `mux tunnel list [NAME]`: the standing tunnels. `remove` takes the
  port alone too, and returns once the port is free. Two that would listen at one place are refused (78,
  `port_held`). `add` gives 0 once the tunnel is kept, and says whether it is up: with `--json`, `tunnel.up` and
  `tunnel.state`. A `-L` or `-D` with no address is up only with 127.0.0.1 and `::1` both: where another program
  has one of them it waits as `refused`, `port_held`. `PODSSH_LISTEN=no` refuses both kinds (78).
  `mux forward add|rm|list` on a machine is the same.
- `mux exec`, `connect`, `ssh-config` and `check` take a machine by its name or alias. A client names the machine
  in its first message (`machine`), then goes on as with the mux of one host; `connect` waits for a word that the
  process took it, so that a stock `ssh` misses no change of the process. A name that no machine has gives 78
  (`no_such_machine`), where no mux of a host by that name runs. `connect --wait SECONDS` bounds how long a command
  of that `ssh` waits for a machine that is away (255 then). It also bounds the way to the mux, and never a session that is up, and `ssh-config --wait SECONDS` writes it into the
  block: the `ConnectTimeout` of `ssh` ends at the mux and bounds no such wait.
- **Ways and dials.** After three failures of a way the next `--fallback` is tried; the first way is tried again
  after 2 minutes, doubled up to 30. `way_name` in the status is `first` or `fallback N`. A home connects
  several machines at once: four at most toward one SSH server (an sshd drops logins beyond its `MaxStartups`), and through
  one `exec:` program or one relay four to begin with, two more after each login that worked, up to 32, and half after a
  failure. A machine that a command waits for goes first, and does not wait for that room to grow. `mux start --all --dials N`
  (1 to 64) sets the number of the home in `registry.json`, `--dials auto` takes it back; toward one server four stay the
  most. File locks in `DIR/run/dials` count for the processes of one home.
- **A dial that hangs** (`crates/podssh-cli/src/mux/engine/link/dialing.rs`) holds nobody up. Its place through a helper
  is for the first second, the start of the program. After 10 s with no connection it gives up each place, so that four
  programs that stand still do not keep a home from its other machines. At most 16 such programs run beside the 32
  (or `--dials N`) dials of a process; beyond that one keeps its place. Who waited first is dialed first, so a machine that hangs
  again and again comes after each other one.
  The first byte of an SSH server must come within 30 s on each road, or within `--answer-limit TIME` of `mux add` and
  `mux change` (0: only `--dial-limit`). Then the dial ends, and its program with it. `waiting_reason` says that no SSH server answered, and
  within how long. The next way has its turn at once. Where nobody gave the limit, each such try gets twice the time of the one
  before, up to `--dial-limit`, as a helper may make its machine first. A `ConnectTimeout` in the words of a way says it for its program.
  The status has `dial_hangs_since` and `answer_limit_s` for a machine, and `commands_waiting` and `dials_hanging` for the home.
- `mux start --all`, `mux stop --all`, or `NAME` for one machine. A stop holds until the next start. `start` asks a
  machine that refused again (5 s after its last dial at the soonest), and `--wait SECONDS` waits for the
  connections: 75, 77 or 78 with the reason of the first machine that has none.
- **The end of its time** (T-1428, `crates/podssh-cli/src/mux/engine/gate.rs`, `engine/link/rest.rs`): `mux add` and
  `mux change` take `--valid-until TIME`, whole seconds since 1970 or `YYYY-MM-DDTHH:MM:SSZ`, `none` for no end. From
  TIME on, by the clock of this host, nothing new goes to the machine: 77, `reason_code` `expired`, `sent` false. The
  clock is read where the lock file is, last with nothing between it and the request, so neither a sleep of the host
  nor a timer that is late lets a command out. What runs may end; then the connection closes and nothing dials. The
  entry stays, `expired` in the status, until `change` gives it more time or `remove`. A TIME of the past is taken.
  The clock alone counts: one that is set back before TIME makes the machine valid again.
- **A machine that nobody uses** (T-1363): `--idle-limit TIME` of `add` and `change` ends its connection and its dial
  program (some 20 MB) after TIME without a command, a stream, a client that waits or speaks SSH, a far listener or a
  standing tunnel; never sooner, and up to a tenth of TIME (10 s at most) and 2 s later. Its state is `idle`, and nothing dials. The next
  command connects, and waits for it as for a first login. `status`, `check` (75, `idle`), and a change of a
  limit are no use. A machine that is away is not dialed for ever either.
- **A home that ends by itself** (T-1363, `crates/podssh-cli/src/mux/home/lifetime.rs`): `mux start --until-idle TIME`
  once nothing used the home for TIME (a standing tunnel, a `start` and a change are use), and `mux start --while-pid PID` once that process is
  gone: its number and its birth count, and a zombie is gone. The guard looks each 2 s, and a process of the machines
  says in one step that nothing is in use and that it takes nothing more, so a command of that moment runs once or is
  not sent (69). What was sent goes to its end; streams to other hosts are cut, as they may have none. The names and the ports are free
  at once: a `start` that comes meanwhile serves beside the old process. `stop --all` ends that too.
  The home is then stopped as by `stop --all`, and `exec` gives 69 until the next `start`: T-1386 decided it so for a
  home that somebody ended, and a caller that is late would else start it again for nobody. A `start` of a stopped home
  takes the ends that it names and no older one; on a home that runs, one that names none changes none, and `none`
  ends one. 64 where PID does not run, or where the system does not say when it began (macOS).
- **Another machine by the same name** (T-1426): `mux add NAME` with other words is refused (78); with `--replace` the new
  one takes the place in one step. Each client keeps the revision it selected, even across a retry. Other words, fallbacks or another key are another machine: what waited for the old one gives 69, `sent`
  false, and what runs there is cut, as by `remove`; `remove --drain` waits first. With the same words only
  the settings change, and nothing ends.
- **`mux apply FILE [--prune]`** (T-1437, `crates/podssh-cli/src/mux/home/apply.rs`): the machines and the tunnels of a home
  from one JSON document of at most 8 MiB, `-` for stdin. The whole document is read and compared before one write of
  the registry, so a fault in it changes nothing (64, or 78 for a key, a file or a name). Nothing starts: `mux start --all` does.

  | Field | What |
  | --- | --- |
  | `schema` | 1; it can be left out |
  | `machines` | each with `name`, `args` (the words after `podssh ssh`, an array) and `host_key` (the line, or a file) |
  | | and, as the flags of `add`: `aliases` (names), `fallbacks` (each an array of words, or one text), `silent_limit`, `dial_limit`, `answer_limit`, `idle_limit`, `valid_until` (a number of seconds, or the text of the flag), `lock_file`, `ahead` |
  | `tunnels` | each with `machine`, `kind` (`R`, `L`, `D`) and `spec`; it can be left out |

  A field that is not in this table is refused. A setting that a machine leaves out has its default, also where the home had another. A machine that is
  the same is not touched; one that differs changes as by `add --replace`; a tunnel at the same place with another
  target takes that place. Repeating an unchanged document synchronizes running processes without resetting the home idle timer. `--prune` removes each machine and tunnel that the document does not name, and cuts what runs there.
- **One command on many machines** (T-1438, `crates/podssh-cli/src/mux/client_exec/batch.rs`): `mux exec --each NAME,NAME
  COMMAND`, or `--all` for each machine of the home, from one process, all at once. No stdin is read. Each machine goes
  the way of `mux exec`, with one line for each as it ends; a machine that cannot holds up no other. `--wait SECONDS` bounds how long
  each waits until it is sent (60 with none): a command that was not sent by then gives 75. One that runs has the time that it
  needs; `timeout 60 COMMAND` ends one that must not. Nothing is sent twice. 0 where each `exit_code` is 0, else 1; 64 before
  anything is sent where a name is no name or is given twice; 74 where stdout cannot be written. For `podssh each --home DIR --all`, names come directly from that home's registry.
  Its `--timeout` covers the whole run and `--host-timeout` covers a single host, including the running command.
- For a named, registered machine, stop or remove returns 0 only with an empty report from the covered processes. Exit 79 names unresolved requests and counts unnamed groups.
  The last lock check for a session follows PTY and environment setup and reservation of its writer slot.
  A file installed after that observation cannot recall an accepted request.
- **The end of a machine** (T-1383, T-1384): when `mux remove NAME` or `mux stop NAME` returns 0, no command that
  waited is sent any more, by the process that serves the machine or by one that just gives its name to a newer
  podssh. Each queued `exec` gets 69, `sent` false, `reason_code` `not_running`. The same holds for `mux stop HOST` of a mux with no
  machines, in a home and on Windows. A command that was sent before can still run there, and start, as its bytes
  may be under way. With `--json`, `remaining` names each one whose end nobody saw: `id` (that of `exec --id NAME`,
  which `--result` says too, else a random one), `age_ms`, `state` (`running` where the machine answers and took the command, else
  `unknown`) and `started` (false: the machine never said that it took it). `unnamed` counts those that nobody can
  name. A lost process counts as one unknown group. Only the last 1000 lost commands per machine in a process
  retain their IDs. Both fields are null for an older daemon with no reporting support. Give each command a
  different ID. A lock refusal returns `sent: false` and leaves no entry in `remaining`. A command on a silent connection has state `unknown`, even if another connection answers.
  An ID correlates reports and offers no protection against sending a command twice.
- `mux remove NAME --drain SECONDS`, and `mux stop NAME --drain SECONDS`: take nothing new, close the sessions that
  wait open, wait until each sent command ended (the server gave its status, or closed or refused its session),
  SECONDS at most (0 to 86400), then end the connection in any case. 0: each ended, and none starts any more. 79:
  `remaining` or `unnamed` is not empty (`reason_code` `drain_incomplete`, `kind` `unknown`). A command whose
  connection broke is named and not waited for. In a take-over the new process asks the old one over the stream
  of the take-over, and hears at its end what it had lost. An old process of a podssh before `--drain` cannot be
  asked. If a predecessor cannot confirm the drain, 79 includes an unnamed group. Where such a process serves the machine itself, `--drain` gives 75
  and changes nothing. An orphaned live predecessor counts as an unknown group when the owner cannot be reached.
  The off mark records pending uncertainty before asking the daemon. A later stop preserves it until an explicit start or add.
  Keep the results from earlier stops. The IDs of the commands that are out stand in `m/m-NAME.pending/*.ids` of the
  home (`crates/podssh-cli/src/mux/home/pending.rs`), 256 rows for each process and no flush to the disk: a drain names them after the death of their
  process. Of more than 256 only the number is kept, in `unnamed`. Where the disk is full, `unnamed` says after such a
  death that nobody can name them; a home that takes no change at all gives 75 and `command_record`. A drain covers the current mux and reachable predecessors,
  through the end of each SSH session. Detached children can outlive that session. Never retry an unknown command.
  Give no new start or add for that name until the end returns. On 75 the change may be on disk without
  confirmation from the daemon. Keep the lease until the outcome is known.
- `mux stop NAME --wait SECONDS` bounds how long a process that does not answer is waited for (10 s with none).
- `mux status [NAME]` starts nothing, asks each process at once with a limit of 0.6 s, and says `no_answer` for
  one that hangs. When nothing runs, `status` and `tunnel list` give their whole document and 69. A process that
  cannot start (another user has its name, for one) is `refused` there with its reason; `start` gives that
  reason and its code (77, 78) where it is the guard.
- `mux autostart on|off|status`: the only command that changes the user's system, one entry for each home. On
  Windows it is a value of the user's `Run` key: a scheduled task at the logon can need a right that the user does
  not have. The entry goes through `conhost.exe --headless`, as a console program would open a window. Windows
  runs at most 260 characters from that key; a longer line is refused. On Linux it is a user unit of systemd.
  Elsewhere nothing is changed, and the line says what to put where (78).
- **A new version**: put the new program in the place of the old one and run `podssh mux restart` with it. On
  Windows a program that runs can be renamed, not replaced: `ren podssh.exe podssh-old.exe`, put the new one
  there, `podssh mux restart --home DIR`, and delete the old one later. On Unix the guard becomes the new program
  in its own process, so that its children stay its own and leave no zombie. The new process connects each
  machine that the old one serves; it asks the old one to `retire`; the old one frees the ports of its tunnels and the lock of the
  name and still serves clients; the new one takes the lock, publishes its own stream over the old address and
  says `taken`; the old one takes no client any more, ends what runs there, then itself, or at once with `stop --all`. On
  Windows both have instances of the pipe's name for a moment, so the old one makes none from `taken` on, and
  answers a question about the home with `left`: who asks turns to the new one. A machine that the old one has no answer from holds nobody up;
  one that only the old one can reach leaves everything as it was, with 75 and its name. A new process that dies before it has the lock
  leaves it to the old one; an old one that dies frees it for the new one. The dial places keep it to four new
  connections at a time in a home. Two calls at once are one change. A process with another version of these
  messages is stopped and started, and the answer says that its commands ended.
- **Life beyond the starter.** On Unix each process has its own session, no terminal and no descriptor of the
  starter. On Windows it is started as a run of `--detach` is (`detach/outside.rs`), with no console: it holds no
  handle of the starter and leaves its job; where a job lets nothing leave, WMI starts it, which is in no job.
  Where that fails too, `mux.log` says that the guard ends with that job.
- **A deleted home** (T-1348, `crates/podssh-cli/src/mux/home/deleted.rs`): each process keeps the directory open and
  asks the system each 30 s whether that directory still has a name. Where it has none, the process takes no command
  any more, makes no new connection, and ends once what runs there ended. A home that was moved has a name, a path that leads
  nowhere for a moment says nothing, and an error or no answer of the disk is no deleted home. A process that gave its
  name away ends by the take-over. On Windows it checks the open directory for pending deletion.
- **A full disk** stops no command and no change of the process: the record of a new process goes over the one
  before, and `stop` needs no room. `add`, `change`, `remove` and `tunnel` give 78 and leave the registry whole.
- `DIR/mux.log`: the events of each process, at most 2 MiB and one older file. A reason of a failure can name a host; no
  option of a machine is written.
- `--json`: one document, `schema` 1, with `ok`, and on a failure `error`, `reason_code` and `kind` (`retry`,
  `refused`, `unknown`, `usage`). `mux exec --home DIR NAME COMMAND` runs a command on a machine by its name. A field with
  no value is `null`, never missing; a time is RFC 3339, UTC; a later podssh can add fields, and removes none
  within a schema.
  - `mux status`: `running`, `version`, `pid`, `since` and `start_time` of the guard, `processes`, `until_idle_s` (0: the home does not
    end so), `while_pid`, `home`, and `machines`, each with `name`,
    `state` (`connecting`, `up`, `silent`, `down`, `refused`, `idle`, `expired`, `no_answer`), `connected`, `since`, `silent_since`,
    `round_trip_ms`, `drops`, `failed_tries`, `waiting_reason`, `reason_code`, `dial_exit_code`, `retry_at`, `way`
    (`first`, `fallback`), `way_name`, `sessions_open`, `sessions_waiting`, `connections`, `waits_for_road`
    (the connections whose road is away and which come back by themselves, each with `connection`, its number in
    `mux.log`, `since`, `until`, the latest end, and `commands`, the commands and streams on it), `silent_limit_s`,
    `dial_limit_s`, `host_key`, `version`, `pid`, `dial_ms`, `login_ms`, `restarts` (how often a fault of the
    program ended this machine's tasks since its process began), `retiring` (an older process still ends its
    commands), `taking_over`, and `lock_file`, `locked` and `lock_reason` (its first line while it is there), `valid_until`,
    `idle_limit_s`, `settings_hash`, and `start_time` of the process `pid`.
  - `processes` of `mux status` (T-1426): each process of the home with `role` (`guard`, `run`, or `retiring`: an older one that
    ends its commands after a takeover or automatic shutdown), `machine` (with `--processes each`), `pid`, `start_time` and `version`. With `--processes solo` the
    guard and `run` are one process. `start_time` is the birth of the process in the words of the system, no time to
    read: on Linux `BOOT_ID/TICKS`, `/proc/sys/kernel/random/boot_id` and field 22 of `/proc/PID/stat`; on Windows the
    creation time of `GetProcessTimes` as one decimal number; elsewhere `null`. `pid` and `start_time` together name one process for
    ever. These fields are the contract; the files of a home are none.
  - `settings_hash` (T-1426): SHA-256, in small hex digits, of this JSON array in UTF-8 with no space and no newline: name,
    aliases, args, fallbacks (arrays of words), host key (`KIND KEY`, no comment), silent limit in seconds, whether that was
    given, dial limit in seconds, ahead, and the lock file or null. Strings have the short escapes of JSON (`\"`, `\\`, `\b`, `\f`, `\n`,
    `\r`, `\t`), `\u00xx` for other controls, and nothing else is escaped. This form stays: a later podssh puts
    the name and the value of a new setting at the end, and only where that is not its default. So far that is
    `"idle_limit",SECONDS`, then `"valid_until",SECONDS` since 1970, then `"answer_limit",SECONDS` where that was given.
  - `mux apply`: `applied` (something of the home runs, and took it), `machines`, each with `name`, `action` (`added`, `changed`,
    `unchanged`, `removed`) and `settings_hash` (`null` once removed), and `tunnels`, each with `machine`, `kind`, `spec` and `action`.
  - `mux exec --each` and `--all`, with or without `--json`: a line for each machine, with the fields of `--result` (`schema`, `id`,
    `ok`, `sent`, `exit_code`, `signal`, `lost`, `error`, `reason_code`, `kind`) and `name`, `code` (what `mux exec` of that machine alone
    would give), `stdout`, `stderr` (the first 64 KiB, bytes that are not UTF-8 replaced), `stdout_truncated`, `stderr_truncated` and
    `milliseconds`. The codes of a command that did not run are those of `mux exec`:

    | `code` | `reason_code` | `sent` | `kind` |
    | --- | --- | --- | --- |
    | 69 | `not_running`: the home or the machine is stopped or was replaced | false | `refused` |
    | 75 | `dial_failed`, `dial_timeout`, `connection_lost`, `machine_silent`, `sessions_full`, `no_answer`, `busy_elsewhere` | false | `retry` |
    | 77 | `expired`, `locked`, `login_refused`, `host_key_changed` | false | `refused` |
    | 78 | `no_such_machine`, `config_bad` | false | `refused` |
    | 255 | `no_answer`, `connection_lost`: the command may have run | true | `unknown` |
  - `mux check`: the machine's row of `mux status` without `settings_hash` and `start_time`, with `ok` true where a command goes out now, and `place`. A
    control master (no home, on Unix) has `name`, `state`, `connected`, `pid` and `place`.
  - `mux tunnel list`: `running` and `tunnels`, each with `machine`, `kind` (`R`, `L`, `D`), `spec`, `remote_port`,
    `local_port`, `state` (`up`, `waiting`, `refused`), `up`, `since`, `last_error`, `reason_code`, `held_by`
    (`own_dead_session`, `foreign`), `held_by_name`, `connections_open` and `connections_total`.

## `podssh session`

`podssh session` (T-186) keeps one SSH session with a pty between the calls
of an agent, which runs one command at a time and must not wait for a
shell to end: it opens the session once, types into it, waits until its
output stops, and reads its screen, each with a call of its own.

- `podssh session start NAME [OPTIONS] HOST [COMMAND]` runs `podssh session
  serve` in the background: this binary again, which leaves the session of
  its starter at ready (`setsid`; on Windows it frees the console and is out
  of the caller's job where the job allows it), logs in as
  `podssh ssh` does, with its connection flags and the `Host` blocks of
  ssh_config, and holds a session with a pty: the login shell, or COMMAND.
  It is the one SSH client of podssh, on each of its roads. `start` returns
  once the request of the session went to the server, after the login and
  the pty, with the path of the socket on stdout. What the session's podssh
  says until then comes on stderr, and when it ends first, its exit code is
  `start`'s: 255 for a connection or a login that failed, 77 for a bind
  that this host refuses. When the session is not ready within `--timeout`
  (60 s), it is stopped, and `start` exits 75. A name that runs already is
  refused (75, as a second `--detach-name` is; 69 says that no session of
  the name answers: T-1130). When stdout cannot take the path, `start`
  exits 74, and its line names the session, which runs, and its socket.
- Until it is ready, the session's podssh keeps `start`'s terminal and
  session (T-382): a password, a key's passphrase and a new host key are
  asked there as `podssh ssh` asks them, within `--timeout`, and Ctrl-C
  reaches it; at ready it leaves them (`setsid`, SIGHUP ignored; on Windows
  it frees the console, T-383). With no
  terminal, a passphrase comes from `podssh agent` or `SSH_ASKPASS`, and a
  new host key needs `StrictHostKeyChecking=accept-new` or a `known_hosts`
  that has it. The pty's size is that of `COLUMNS` and `LINES`, else 80 by 24. No
  forward, no X11 and no control socket of ssh_config is used (said with
  `-v`).
- `send NAME TEXT` types TEXT, then Enter (a carriage return), which
  `--no-enter` leaves out. In TEXT, `\r`, `\n`, `\t`, `\e` (Escape), `\xNN`
  (`\x03` is Ctrl-C) and `\\` give the bytes that they name; each other `\`
  is refused, so a path of Windows writes each `\` twice. `send NAME` with
  no TEXT types stdin as it is, 512 KiB at most: a password goes so, and
  never stands in a command line, which each process of the host can read.
- `wait NAME` returns when the output has stopped for `--idle` (2 s by
  default), counted from the later of the last output and the last send:
  a wait right after a send waits for what the send brings. Output that
  stops inside an escape sequence or a UTF-8 character has not stopped,
  until the grammar of T-221 calls the sequence broken (10 s). With
  `--match TEXT` it returns when TEXT comes in the output since the last
  send, with the terminal's sequences and control bytes taken out (a colour
  between two letters hides no match); with both, the first that comes. It
  writes `idle` or `match` on stdout. The echo of the line that `send`
  typed is output too: match a text that only the command writes. It exits
  75 when `--timeout` (60 s) passes first, and 69 when the session ended
  first, with its status.
- `capture NAME` writes the screen, as a terminal of the pty's size shows
  it after the session's output: its rows, with no blank at their ends and
  no empty row at the end, as `tmux capture-pane` gives them. The model is
  the one of the terminal oracle (T-200), `vt100`, pure Rust. `--raw`
  writes the last 64 KiB of the output as it came, from a place where a
  terminal can start to read it: the ring of T-221, never inside a
  sequence or a character.
- `stop NAME` ends the session and its podssh. `send`, `wait`, `capture`
  and `stop` exit 75 when the session's podssh gives no answer within 30 s,
  after a wait's own `--timeout` (T-1067); the line says the two apart ("no
  answer within 30 s after the wait's --timeout of 3 s"), as a podssh that
  was stopped (SIGSTOP) or is stuck gives none. `list` writes a line for
  each session of the cache: its name, `running` or `ended` and the
  status, and its host, with a tab between them (T-506). A session whose
  podssh takes the connection and gives no answer within 2 s is a line
  with the state `no-answer` and no host, and why on stderr: it is there,
  busy or stuck, and a script that counts the lines counts it. A socket
  that nobody serves any more (`ECONNREFUSED`, as after a crash) is no
  session; the next `start` of its name takes its place. With no session,
  stdout stays empty and one line on stderr says so and names the
  directories read, so that "none" is not a list that could not be made; a
  directory that is there and cannot be read is a line on stderr with its
  error; `-q` leaves these lines out, as it leaves out podssh's own lines on
  stderr for every subcommand, errors included, while keeping the exit code
  (T-1069); a refusal of the command line or a setting before anything runs
  is still said, as for `podssh job`. `--json` writes one object instead:
  `sessions` (`name`, `state`, `host` and `socket`; `[]` for none), `read`
  and `unreadable` (`dir` and `error`). The exit is 0.
- The session's podssh ends at `stop`, 60 s after its session ended (so
  that its last screen and its status can be read), after an hour with no
  request, or at SIGINT, SIGTERM or SIGHUP. `podssh session serve NAME
  [OPTIONS] HOST` is that podssh in the foreground, for a program that keeps
  it itself: one line of JSON on stdout when it is ready, and its messages
  on stderr; `--detach`, which `start` gives it, writes nothing more on
  stdout and stderr after that line, so that a program that reads them to
  their end does not wait for it.

**The socket.** `start` and `serve` listen, as the operator allowed (Q1):
on `NAME.sock` in the directory `sessions` of the first usable directory of
the cache (FILES), made with mode 0700, through the listener of `podssh
pipe` (T-177): the socket is made mode 0600, and a client of another user
is closed before a byte of it is read; on Windows it is an AF_UNIX socket
whose clients must run as this user. `--socket PATH` names another place:
also `\\.\pipe\NAME` on Windows, and `@NAME` in Linux's abstract namespace,
which has no file and where the check of the user is the guard. A
`--socket PATH` that cannot take a socket is refused before the session's
podssh starts, so before any login, with 73 and one line that names it
(T-1066): its directory is not there or is no directory, it is too long
for the address of a socket, or a file that is no socket is there, which
podssh never removes. A bind that still fails says the path, never the
`unix-listen:` of `podssh pipe`, and is 73 too, but where this host refuses
the listener (77, with the way with none) or a program serves the path
(69). No TCP: a
request types into a shell, and a TCP peer's user cannot be read. The bind
is the probe: a host that refuses it gets the reason, and `start` exits 77;
`PODSSH_LISTEN=no` refuses `start` and `serve` before any bind (78), and
so does `PODSSH_CACHE_DIR=none` with no `--socket`. A client looks for NAME
in each directory of the cache, in its order.

**The risk.** Each program that runs as you can type into the session and
read its screen, as it can use your keys. The socket carries no key,
password or token: the session's podssh logs in with what `podssh ssh`
would use, and a request carries text to type.

**The protocol** of the socket, for a program that speaks to it itself:
one JSON line for each request and one for each answer, with the version
first (`"schema":1`). A request has the session's `name` and its `op`:
`info`; `send`, with `text`, or `bytes` in base64; `wait`, with `idle_ms`,
`match` and `timeout_ms`; `capture`, with `raw`; `stop`. An answer has
`ok`, and the fields of its operation (`screen`, `cursor`, `rows` and
`cols`; or `bytes`; `by`; `state` and `status`), or `code`, the exit code
that the client gives, and `error`. A line of another schema, or another
session's name, is refused (64).

Exit codes: 0; 64 a usage error; 69 no session of that name answers, or it
ended; 70 an answer that this podssh cannot read; 73 the path of
`--socket` cannot take a socket; 75 the `--timeout` passed first, or no
answer of the session's podssh within 30 s after it; 77 the
bind refused; 78 `PODSSH_LISTEN=no`, or no directory of the cache for the
socket; 255 the connection or the login of `start` failed.

## `podssh update`

`podssh update [--check] [--version TAG] [--ca-file FILE]` (T-375) replaces
this binary with the binary of a release for its own target, and only when
asked: no other command looks for a release. `podssh update --rollback`
(T-396) puts back the binary before the last update.

- **Which release.** `--version TAG` takes that one, an older one too.
  Without it, the newest one, from GitHub's API, else from the releases'
  Atom feed (the API allows 60 calls an hour to an address with no token): a
  prerelease only when this binary is one, as a `-` in its tag says, and
  never one older than this build, which is then nothing to do (exit 0).
- **Which binary.** The release's file for this build's architecture and
  system, as `podssh-x86_64-unknown-linux-musl` or
  `podssh-aarch64-pc-windows-msvc.exe`: on Linux the static one of musl,
  whatever this build's libc. A system with no binary in the release is
  refused (78).
- **Two checks before anything is written.** First the release's
  `SHA256SUMS` against `SHA256SUMS.sigstore.json`, the signature that the
  release workflow made with Sigstore (T-211): the leaf certificate that
  Fulcio gave the workflow `release.yml` of this repository at that tag,
  checked by Sigstore's roots, which are compiled into podssh
  (`crates/podssh-cli/src/update/trust/`); its use for code signing and the
  issuer of its token, GitHub Actions; and Rekor's signed record of the
  signature, which gives the time at which the leaf must hold. No other
  network is needed for it. Then the binary's SHA-256 against its line. A
  failed check is exit 65.
- **The replacement.** The new binary goes beside the old one, in its
  directory, with its mode, and then over it in one rename, so that a
  running podssh keeps running from the old file. Windows refuses to write
  over a running program and allows its rename: there the running file is
  renamed `podssh.prev.exe` first (else `podssh.exe.old`, which the next
  run of podssh removes). A failure at any step leaves the old binary as it
  was (exit 73 when it cannot be written, as in a directory that this user
  cannot write).
- **A run before the replacement (T-396).** An installed node that ends
  starts again from the new file, and one that does not start on this host
  (a libc, a CPU feature, a defect) would lock out the server that only the
  node reaches. So the new file, written beside the old one, runs there
  once as `podssh --version`, with no input, for 10 s at most; its exit
  code is read directly, and its first line must be `podssh VERSION` of
  the release asked for. Else it is removed and refused (65), and the old
  binary stays. Its signature and its sum were checked first, so the run
  trusts nothing new.
- **The binary before, kept (T-396).** On Unix the old file is kept as
  `podssh.prev` beside the new one before the rename (a hard link, which
  costs no space, else a copy); on Windows it is the file renamed aside.
  `podssh update --rollback`, with no network, runs `podssh.prev
  --version`, then puts it over this binary in one rename and keeps this
  one as `podssh.prev`, so that a second rollback goes forward again; 69
  when none is kept, 65 when it does not run here. A run that started
  before goes on with its own binary until it starts again. A supervisor of
  a detached run (T-390) can start `podssh.prev` after the new binary
  failed to start again and again: `update::fallback` (on `pod-release`) names it, and
  changes no file.
- **The way back that the line names (T-507).** The kept file itself:
  `mv podssh.prev podssh`, with the paths of this host (on Windows `cmd /c
  move /Y`, which cmd and PowerShell both run), needs no podssh and is
  always named. `--rollback` came in `1.0.0-beta.4` (`ROLLBACK_SINCE`
  beside its flag row); `--version` can install a release before it, whose
  binary says "unknown flag '--rollback'" (64), so the line names
  `podssh update --rollback` beside the move only when the version now in
  place has it, by the version that the trial read: no second run of the
  new binary. The line of `--rollback` says the same of the binary that
  it put back.
- **Through the proxy.** Each connection goes through `HTTPS_PROXY` when it
  is set, one after another: the list, then each file, through the redirect
  that GitHub gives an asset, whose query is a credential of the moment and
  is never printed. TLS to GitHub trusts `--ca-file`, else `SSL_CERT_FILE`,
  else `CaFile`, else the system's; it carries none of the update's trust,
  which is the signature's. GitHub or a file that does not come is exit 69.
- **`--check`** stops before the binary: it names the release, checks its
  signature, and names the file that it would replace.
- **When Sigstore changes.** A rotation of Fulcio's roots, or cosign's
  move to Rekor v2, makes a binary of before refuse the releases after it;
  its message says to download the release by hand. Each release's proofs
  (`release-proofs.yml`) run podssh update on it, so the day it comes shows.
- **A release before the move (T-967).** The releases through
  `v1.1.0-beta.3` (2026-11-05) were signed by the workflow of the
  repository's old name, which this build does not take (T-683: no second
  signer). `--version` of one is refused (65) with a line that says so and
  names the release's page, not the hint of Sigstore's roots, which is no
  cause there. Whether this build should take the old signer for those
  tags is the operator's question (T-967).
- **A stray word** after `update` is a usage error (64), as for each verb
  that takes no word (T-968).

## podssh's settings file

A file states podssh's own settings once (T-048), below the flags and the
variables and above the built-in defaults: `RelayHost` (as `--relay-host`
and `PODSSH_RELAY`), `RelayAddr` (as `--relay-addr` and `PODSSH_RELAY_ADDR`;
each line adds to the flag's and the variable's pins), `RelayFailover` (as
`--relay-failover`), `CaFile` (as `--ca-file` and `SSL_CERT_FILE`; `~` is
the home), `SessionLog` (as `PODSSH_SESSION_LOG`, below), `Direct` (yes
or no, as `PODSSH_DIRECT`: the direct road after the relay hosts, T-363),
`RelayRank` (yes, no or auto, as `PODSSH_RELAY_RANK`: the measured order of
the default relay hosts, T-607, and with auto a rank in a session's
background, T-608),
`DoctorJobs` (1 to 64, as `doctor --jobs`, T-511), `Title` (1 to 15 characters or `off`, as `PODSSH_TITLE`, T-1157), `RelayKeys` (keys
of a signed list of relay deployments, as `PODSSH_RELAY_KEYS`; each line
adds, T-346) and `ECH` (auto, yes, no or strict, as `PODSSH_ECH`: Encrypted
Client Hello, T-642; `auto` by default, T-1173). It has `Keyword value` lines, `Keyword=value` too, and `#`
comments, read as an `ssh_config` line is; the first value of a keyword
wins. The file is the one that `PODSSH_SETTINGS` names, an absolute path
that must exist (`none` reads none); else the first that exists of
`$XDG_CONFIG_HOME/podssh/settings` (`~/.config/podssh/settings`, and
`%APPDATA%\podssh\settings` on Windows) and `podssh.settings` beside the
binary. It is never read from the working directory or `/tmp`, as a file
that names relay hosts decides where tokens go. A symbolic link, a file of
another user than you or root, one that others can change, an unknown
keyword and a bad value are refused (78, with the file and the line) by each
command that reaches the relay. podssh never writes the file, and no
keyword holds a token. `podssh status` gives its path as `settings` and
`relays_from: "the settings file"`, and `podssh doctor` names it.

After a line `[groups]`, to the next table or the end of the file, each line is
`NAME HOSTS` (or `NAME=HOSTS`): a group of hosts for `podssh each`, named
`@NAME` (T-184). A name has letters, digits, `.`, `_` and `-`, and does
not start with `.` or `-`; its hosts are a word of `podssh each`, with commas or blanks between
items (a group's line alone may part its hosts with blanks), braces, and other groups. The settings
come before the table: a line of the table that is a setting's keyword is
refused, and so are a group given twice, another table, and a group that
names one that is not there or itself, through others or not (78, with
its line), as each bad line of the file is.

After a line `[snippets]`, each line is `NAME COMMAND`: a command for
`--snippet NAME` (T-187, "Snippets" above). The two tables can come in
either order; a table other than `[groups]` and `[snippets]` is refused.

## The log of the sessions

When the user asks for it, podssh keeps a line for each session of this
host (T-056): `PODSSH_SESSION_LOG=1` (or `yes`) keeps it in the cache, as
`sessions.jsonl` in the first directory of the cache that takes it; an
absolute path keeps it in that file; `0` or `no` keeps none, also over
`SessionLog` in the settings file, which takes the same values. It is off
by default, and another value is refused (78) before anything connects.

Each run of `podssh ssh` and `podssh proxy` that named a destination adds
one JSON line at its end: `start` (UTC), `duration_ms`, `verb`, `host`,
`port`, `via` (the relay host, or `direct`, `node`, `iroh`, `cloudflare`,
or `relay` when no relay host answered), `end`, `exit`, `failure` and
`bytes` as `--result-file` has them (T-054; a proxy ends `closed` or
`failed`), and the relay's `close_code`. A line never holds a command, an
environment value, a token or a password; an `-O` request, `-G` and a usage
error add none.

The file has mode 0600 (on Windows, an access list of its own), is opened
to append with no symbolic link followed, and takes each line in one write,
so that two runs at once give two whole lines. A file that is another
user's, or that others can read, is refused, and the run says so on stderr
with its exit code unchanged. At 1 MiB the file becomes `sessions.1.jsonl`
(the name with `.1` before its extension), and a new file starts.
`podssh status` gives the file and the last line, in short, as
`session_log`.

## The report of a failure

When podssh itself fails, it gives a report of the failure to a program
that the user names in `PODSSH_ERROR_PROGRAM` (T-195): a script that files
a ticket, or a tool that asks an AI for the cause. podssh calls no AI
service and no network address for this; the program decides what to do
with the report (`docs/decisions.md`, 2026-10-08).

- **The program.** podssh starts it as it starts `SSH_ASKPASS`: by its
  name, with no shell and no argument. A variable, and no flag, so that it
  reaches each command, also `podssh proxy` under the `ProxyCommand` of
  OpenSSH. The program's environment has no `PODSSH_ERROR_PROGRAM`, so a
  podssh that it runs starts no program of its own, and no credential
  variable (`PODSSH_RELAY_TOKEN` and the tokens of Cloudflare Access); the
  proxy variables stay, for a program that needs the proxy. Its stdout and
  stderr go to podssh's stderr, as stdout is data. After 30 s podssh stops
  it. Its status is ignored, and podssh's exit code does not change. A
  program that does not start gives one line on stderr.
- **When.** Only when podssh itself fails: each exit code that is not 0,
  but a status that podssh passes on and a stop that the user asked for.
  The code path decides, not the number. `podssh ssh` passes on the remote
  command's status (255 too) and a session's end with no status: each
  run whose `--result-file` has no `failure`. `podssh each` passes on the
  statuses of its hosts when each host had a session; `podssh ping` the
  status of the remote program of a measure; `podssh pipe` a child's
  status; `podssh edit` the editor's. 130 and 143, which podssh gives after
  SIGINT and SIGTERM, start no program.
- **The report.** One JSON object and a line break on the program's stdin:
  `schema` (1), `podssh` (the version), `os`, `arch`, `verb` (the
  command's canonical name, or null for a word that names no command),
  `exit`, `cause` (the fixed word of a byte pipe's failure, "Exit codes", or
  null), `messages` and `relay`. `messages` holds the last 64 lines of
  podssh's own messages, 16 KiB at most, each line 2048 bytes at most:
  what podssh wrote to stderr, or to the file of `-E`, and the errors that
  `-q` hides. `relay` is the relay host of the run with its `close_code`
  and `reason`, or null. The lines that `podssh node`, `operator`, `chat`,
  `pipe` and `agent` write while they serve are not kept; a server's banner
  and the bytes of a session never are.
- **No credential.** A report never holds a token, a proxy URL or its
  password, a key, the environment, the command line as typed, or a byte
  of a session. podssh's messages hold none (`SECURITY.md`), and each line
  also goes through a mask: the value of each credential variable and of
  each proxy variable, with its user and its password, becomes `<hidden>`,
  so does the user and password of each URL, and the controls of a
  terminal are dropped, as in the lines of `podssh doctor`.

## Variables that a release stopped reading

podssh refuses a flag and a keyword that it does not take, by name and
with what to use instead; a `PODSSH_` variable that a release stopped
reading is refused the same way (T-634, GitHub #132), so that a service
whose file still sets it does not start, look healthy, and do something
else than its owner believes. `crates/podssh-cli/src/retired.rs` holds each
such name, the release that stopped reading it, what replaced it (or that
nothing did), and why.

- **A run.** While one is set to a value that is not empty, each command
  ends with 78 before it tries anything, with a line for each name on
  stderr: `podssh: NAME is no longer read (since vN): use OTHER instead;
  remove it (why)`. Its order is what the name is not, what took its
  place, what to do, and only then why. `--help`, `--version`, `podssh
  man` and a usage error still answer, so that `podssh man environment`
  can say what replaced the name. An empty value is unset, as for each of
  podssh's variables.
- **A service's file.** `--env-file` refuses one with its line and the
  same words (78), and `--install` leaves one out with a line. A unit
  stops on 78 (`RestartPreventExitStatus`), so an upgrade with a stale
  file is an outage at once rather than a setting that does nothing.
- **Only the table.** A name that podssh never read is not refused, so a
  stray variable of a shell changes nothing and a misspelt name is still
  ignored: this is never a list of allowed names. A name that a release
  reads again loses its row in that release; the manual's tests refuse a
  row whose name a source reads, or that the manual lists as read.
- **Empty.** No release has stopped reading a name: each `PODSSH_` name
  that the manuals and the sources of the releases from `v1.0.0-beta.1` to
  `v1.1.0-beta.2` read is read still (read on 2026-11-04). `podssh man
  environment` lists the rows, after the variables that are read.

## Exit codes

`podssh man exit-status` gives each code. The rules behind them:

- A usage error is 64 (`EX_USAGE`) for each command, before podssh does
  anything. A configuration error is 78 (`EX_CONFIG`): a variable of the
  environment that cannot be used, such as `PODSSH_RELAY` (also set and empty,
  T-1008) or `PODSSH_RELAY_ADDR` (also for `podssh ssh`). The same value as a
  flag is a usage error. The shell statuses 1 and 2 are not used for these, because a
  script cannot tell them from other programs' failures.
- A secret file that a flag or a variable names (a token, a credential, a
  shared secret, a file of share links) is read by one reader,
  `crates/podssh-cli/src/secret_file.rs` (T-1081): a regular file of the
  user, closed to the others (on Unix no bit of `0077` in its mode), whose
  last name is no symbolic link and, on Unix, that has no second name (a
  hard link, `st_nlink > 1`). The open refuses the link (`O_NOFOLLOW`, and
  `O_NONBLOCK` so that a FIFO does not hang the run), and the owner, the mode
  and the count of names come from the open file, so the file checked is the
  file read. The directories above the last name are not checked, as
  OpenSSH does not check those of a key; on Windows the handle of the link itself, and its access list
  as OpenSSH for Windows reads a key. Each other file is 78, by one line
  that names the file and its cause and never a byte of it. A private key of
  `-i` is not such a file: it is used after a warning, as before.
- `podssh ssh` uses the codes of OpenSSH, so it can replace `ssh` in
  scripts: the remote status unchanged (0 and 127 included), and 255 for a
  failure of podssh. A remote command stopped by a signal gives 128 plus the
  signal number (OpenSSH gives 255), and podssh names the signal on stderr.
  A file that the run writes, `--result-file`, `-E` or `--record`, in a
  directory that is not there is 73, before anything connects, in one set
  of words; so is a file of `-E` or `--record` that cannot be made (T-1048).
- `podssh proxy` is not an SSH client: its failures use sysexits (64 to 78).
- A command that carries stdin and stdout for another program (`proxy`,
  `operator`, `pipe`, `mux connect`, `ts TARGET`) gives the code of the cause only
  while no byte was read from stdin and none was written to stdout. The
  caller can then take another way, and nothing is lost. After the first
  byte each failure is 74, as bytes can be missing and it is not known what
  ran at the far end. The last line then ends with the cause as one fixed word,
  as `[cause: refused]`, and the report of `PODSSH_ERROR_PROGRAM` has the
  word in `cause`, with each code. `podssh ssh` keeps 255.

  | Code of the cause | Word |
  | --- | --- |
  | 64 a usage error | `usage` |
  | 65 a stream that is not its framing (`udp:`) | `data` |
  | 66 an input that is missing | `no_input` |
  | 69 a road, a node or a target out of reach, or a session that was cut | `unavailable` |
  | 70 a fault of the session, or a node that did not reach its TARGET | `session` |
  | 74 stdout could not be written | `output` |
  | 75 a later try can work | `try_again` |
  | 77 a key, a token or a login refused | `refused` |
  | 78 a setting that cannot be used | `config` |
  | another code | `failed` |

  | Command | When it reads stdin | A failure after that |
  | --- | --- | --- |
  | `operator`, `proxy node://`, `pipe - node:` | with the channel, beside the node's verdict, a round trip before the yes; with `--no-e2e`, while the layer starts | 74 |
  | the same with `--hold-stdin` | after the node let this key in and reached its TARGET; with `--no-e2e`, after the first byte of the TARGET, or 5 s of its silence | 74; each failure before the yes has its own code |
  | `proxy HOST PORT`, `pipe - relay:` | once the relay opened the session: it dialed HOST before that | 74 |
  | `proxy` with a road in the relay's place, or in the resumable layer of the relay | once the road is open, which can be before the target answered; with `--hold-stdin`, after its first byte or 5 s of silence | 74 |
  | `proxy --exit`, `pipe - exit:` | after the exit reached the target | 74 |
  | `mux connect` | once the mux took the stream; it has no `--hold-stdin`, as it never reads before | 74 |

  Give `--hold-stdin` where the caller has another way. It costs one round
  trip. A child's own status (`pipe exec:`) and the codes of a signal (130,
  143) stay as they are.
- `podssh cp` and `podssh mv` use sysexits too: 64 a usage error, 66 a
  source that is missing or cannot be read (for `mv`, also one that changed
  during the move), 69 no connection, or neither SFTP nor a copy by exec,
  70 digests that differ or a session that broke (the destination is
  unchanged), or a verified move whose source could not be removed, 73 a
  destination that cannot be written, 75 the `--timeout` passed, 77 a login
  or a host key refused, 78 a setting of the environment.
- `podssh chat` uses sysexits too: 0 when each message was acknowledged
  and the one thing of `--send` or `--file` is done, 64 a usage error, 66 a
  file of `--file` or `--sendfile` that cannot be read, 69 the relay out of
  reach, or a message with no acknowledgement, 70 a peer that broke the
  protocol, a failed channel, or a file that arrived damaged, 73 a missing
  `--accept-dir`, 75 the `--timeout` passed, or the peer talks with
  another, 77 a key or a pair refused, or the file of `--file` declined, 78
  a setting or a pair that cannot be used.
- `podssh ping` gives 69 when no relay host answers, and with a
  destination the codes of `podssh ssh`: 255 for a failure of podssh, and
  the status of the remote program of a measure (127 when the host lacks
  it). `ping --nodes` gives 0 when each node answered, 69 when none did,
  and 1 when some did (T-946).
- `podssh verify-access` uses sysexits: 0 when each required road passed,
  else the code of the first required road that failed: 64, 69 (also
  `true` refused or not 0), 70 a failed end-to-end channel, 75 a road's
  bound, 77 a key or a login refused, 78 (T-1077).
- `podssh net` uses sysexits: 65 a file or a document that cannot be used,
  a key of another member at `add`, a document that `take` refuses, a false
  case of `policy test` and a widened policy of `policy diff --exit-code`;
  66 a FILE of `take`, `policy set`, `test`, `diff` or `gateway set` that is
  missing or cannot be read (T-946).
- `podssh each` gives the largest status of its hosts: 0 only when each
  host gave 0, and 255 for a host with no session; 64 and 78 come before
  anything connects, and 73 when a file of `--output-dir` cannot be made,
  or the directory of `--result-file` is not there (T-977).
- `podssh mux` with a home (`--home`) uses sysexits: 69 nothing runs, 75 try again, 78 a configuration
  ("A home of machines"); and 79 where a stop or remove left commands that may still run or start (T-1383).
- `podssh mux` gives 255 when no mux of HOST answers, for a refused
  forward, and at `start` for a connection or a login that failed, as
  OpenSSH's `-O` and `-f` do; `exec` gives its command's status; 77 a pipe
  of another user on Windows; 78 `PODSSH_LISTEN=no` (T-1082).
- `podssh session` uses sysexits: 69 no session of that name, or one that
  ended; 75 a `--timeout` that passed; 77 a bind that the host refuses; 78
  `PODSSH_LISTEN=no`; and `start` gives 255 for a connection or a login
  that failed, as `podssh ssh` does.
- `podssh run` gives the status of its command, as `podssh ssh` gives it,
  and 255 when the copy failed, which runs nothing. 73 is a `--result-file`
  whose directory is not there, before anything connects (T-977); 66 a
  `--from` that is not there, in the words of `cp` (T-1048); a
  `--dry-run` whose plan cannot be written is 74 (T-983), and one whose reader went away (`| head`) is 0, as for each output (T-1059).
- An output that could not be written is 74 (`EX_IOERR`, pod-core's `Class::IoErr`, T-965, T-1120), for each
  command whose answer is its stdout: `keygen`, `doctor`, `man`, `status`,
  `config`, `agent`, `update` and `node` or `serve` with `--print-unit`;
  since T-1046 also `health`, `ping`, `play`, `relay`, `job`, `net`,
  `share`, `session`, `detached`, `containers`, `sftp`, `verify-access`, `--help` and
  `--version`, each through the one helper, and `pipe` and `proxy`, whose
  pump says which side's output failed (`job log --follow` checks its own
  writes, as T-603 made it, and now ends 74). `relay serve` writes its own
  lines as a server; `funnel` is left out, as its run goes on for hours
  after its URL's line, and the helper says a failure only at the end
  (T-1046's Decision). `ssh` and `run` say a failed write of the remote
  output at once, end the session as a closed stdout does, and give 74
  where the command gave 0, or no status (T-1047); a reader that went
  away stays the wait of T-026. One line says so ("the output could not
  be written: No space left on device"), where the command would exit 0;
  a command that failed first keeps its own code. A stdout closed at the
  start (`>&-`) is not told apart: Rust's runtime puts `/dev/null` there,
  as a daemon and `--detach` do for an output meant to be thrown away. A
  reader that went away (`| head`) is no failure.
- `podssh agent` uses sysexits: 65, 66, 69, 77 and 78, as its section says
  (T-969).
- `podssh tx` uses sysexits: 0 the file kept, 64, 65 a size or a SHA-256
  that differs, 66, 73, and 75 a transfer refused, cancelled or out of time.
- `podssh job` uses the codes of `podssh ssh`: 255 for a failure of podssh,
  a host with no tmux or no such job among them. `job wait` gives the job's
  status, and 75 when its `--timeout` passed; `job fetch` gives 75 for a
  job that has not ended, and 255 for a lost one, after it copied what the
  job wrote (T-986).
- A command that is not implemented exits 70. It never exits 0.
- A drop of the relay before any request reached the destination is tried
  again (T-025): during the SSH handshake or the login, before the
  command, the shell, the subsystem, `-W`'s connection, `-R`'s forwards or
  `-N`'s wait. A drop of the link to the relay goes to the next relay
  host, and one of the relay's link to the target tries once more (by the
  close, as `docs/relay.md` classifies it). A close at the relay's limits
  (1001, 1009) or for a backlog (1013), and each drop after a request, end
  the run with 255 as before: a command never runs twice. Each try says
  why on stderr, with the backoff of a failed upgrade; a try after the
  first asks nothing (a key that a passphrase opened and a password that
  the server took are used again), so a login that needs a prompt stops.
  The tries are at most `ConnectionAttempts` times the relay hosts.
- `podssh ssh` never ends as a success with no exit status (T-026). When
  stdout closes (EPIPE), podssh stops writing, sends the end of input, and
  waits 5 s at most for the status: it gives that status, or 255 with a
  note. `-N` ends only when the server or the network ends it: 255, with
  the server's words when it sent some. `-W` gives 0 when the far end
  closes and when stdout closes, and 255 when the connection died. These
  are the codes of OpenSSH's `ssh`, and the gate compares both clients
  (`scripts/interop-status.sh`). A status above 255 gives 255: OpenSSH passes the
  value to `exit()`, where 256 reads as 0.
- A link lost after the exit status and before the end of the output (the
  channel's EOF or its Close) is no success (T-461, GitHub #84): a server
  may send the status while its last output still waits for the window,
  and the relay's cap at 64 MiB can come between them. podssh exits 255
  with "the connection to HOST was lost before the output ended (the remote
  command had exited with N)", then the relay's close and its remedy; with
  the EOF before the cut, the status holds. OpenSSH's client gives the
  status there, but the bytes after the cut are lost, and a script reads
  the code. The copy by exec and the probes take the same rule, and so does
  a session through a control master, which then tells no status. Through
  the relay, once a session has carried 60 MiB (or the budget under the cap that
  the relay publishes: none, at a relay with no cap; or
  `PODSSH_SESSION_BUDGET`), podssh says once that the relay ends it at
  64 MiB and that `podssh cp` copies more on new sessions (not with `-q`). `podssh sftp` says
  the same at 80 % and at 95 % of that budget, once each, before its meter stops a transfer
  (T-700, GitHub #167); `cp` and `scp` rotate sessions before the cap and say nothing.
- A session that does not open after the login says why (T-464, GitHub
  #104), and its open has `ConnectTimeout`: a refusal of the server in
  OpenSSH's words of its reason ("the server refused to open a session:
  open failed: administratively prohibited"); a connection that ended
  first is none: "the server ended the connection right after the login,
  before a session opened", then the server's words of its DISCONNECT, or
  the cause that russh gave, and a line of what it may mean (the far host
  may be stopped, the login may no longer be valid, or the server takes no
  more sessions). The copy by exec, SFTP, a control master's session and
  `podssh ping` read an open the same way, so a copy or a job never reads
  a connection that ended as a server that runs no command.

## Prompts and time limits

- Prompts (host key, passphrase, password, keyboard-interactive) go to the
  controlling terminal, as with OpenSSH. Thus
  `echo x | podssh ssh host cat` can still ask for a password.
  `SSH_ASKPASS` with `SSH_ASKPASS_REQUIRE` works as in OpenSSH.
- A key file is read in the format of OpenSSH, PEM (RSA or ECDSA), PKCS#8 or
  PuTTY, and its passphrase is asked when it is encrypted, in each of them
  (T-287): a PEM key of AES-128-CBC, AES-192-CBC, AES-256-CBC or
  DES-EDE3-CBC, as OpenSSH's `ssh-keygen -m PEM` and OpenSSL write them; a
  PKCS#8 key of PBES2, with PBKDF2 or scrypt, as `ssh-keygen -m PKCS8` and
  OpenSSL's `-v2` write them; and an encrypted PuTTY key. A key that no
  passphrase would open (DSA, a PEM key of another cipher, a PKCS#8 key of
  PBES1 or of a scheme of PKCS#12) is skipped before the question, and
  podssh says why.
- With no terminal and no askpass program, a prompt becomes a refusal that
  names the remedy. For an unknown host key: its fingerprint and
  `-o StrictHostKeyChecking=accept-new`. For a password: a key file.
- podssh asks on `/dev/tty` only when the kernel names it as the controlling
  terminal: the descriptor is a terminal of this process's session, and
  `/proc/self/stat` (when it can be read) names a terminal. In a measured
  sandbox, `/dev/tty` opened with no controlling terminal, and a read
  blocked for ever.
- When stdin, stdout and stderr are all redirected, a prompt on the terminal
  waits 60 s at most (`terminal::UNWATCHED_PROMPT`), then refuses with the
  remedy. A person at the terminal can still answer; a terminal that nobody
  watches does not stop podssh for ever. So does a console of Windows since
  T-588: a console with no window, as an agent's, opens, and its question
  waited for ever (GitHub #114). A key is the console's answer; a focus, a
  mouse or a size is taken from it, and the wait goes on.
- `-o BatchMode=yes` makes each prompt a refusal.
- `-o NumberOfPasswordPrompts=N` bounds the questions for a password, for
  each key's passphrase and for keyboard-interactive, 3 by default; 0 asks
  none, as OpenSSH (T-1237). A password that the server refuses is followed
  by OpenSSH's `Permission denied, please try again.` before the next
  question. The last line names the server's methods, also when the server
  ended the connection after too many failures, whose words follow it; a key
  whose passphrase was refused is named with that cause.
- A changed host key is refused, also on a terminal.
  So it is under `StrictHostKeyChecking=no`, where OpenSSH warns, turns off
  passwords and forwarding, and logs in with a key (T-225).
- A host that a `@cert-authority` line names is asked for a host
  certificate (T-027), which is checked as OpenSSH checks it: from a CA of
  such a line, signed, within its validity window, a host certificate,
  with the host (or `HostKeyAlias`) as a principal, and no critical option.
  Then it is accepted, also under `StrictHostKeyChecking=yes`, and nothing
  is recorded. A certificate that fails a check is refused with the check
  (an expired one names this host's clock, which `podssh doctor` checks),
  and one from a CA that no line names is checked as its plain key. podssh
  asks for a principal where OpenSSH takes a certificate with none.
- Off port 22 a host is filed as `[HOST]:PORT`. When no line for that
  name knows the key, or no `@cert-authority` line for it names the CA, the
  lines for `HOST` alone are read too, as OpenSSH reads them "without port
  identifier" (T-1236): a key known there is accepted and not recorded, one
  revoked there is refused. `HostKeyAlias` has no port, and no second read.
- Under `accept-new` and `no`, a key that podssh cannot verify is refused
  (T-028): one that no readable file knows while a user `known_hosts` file
  exists and cannot be read (a directory, a FIFO, no permission), as a key
  recorded there is not seen. OpenSSH reads a directory there as empty, and
  logs in (T-225). A key that is accepted and not recorded
  (`HOME` is not set, `UserKnownHostsFile none`, or the write failed) holds
  for this connection only, and podssh says so: the next run cannot tell a
  changed key from a new one. `UserKnownHostsFile /dev/null` reads as empty.
- `-o KnownHostsCommand='PROGRAM ARG...'` names a program whose stdout is
  known_hosts lines (`crates/podssh-cli/src/ssh/dial_program/host_keys.rs`).
  They count beside the files, as in OpenSSH: a `@revoked` key is refused
  first, then a key that any line has is known, then another key of its type
  is a changed one; hashed names and `@cert-authority` too. It is asked at
  each login of the destination, before the handshake
  (`%I` is `ORDER`) and for the key that came (`HOSTNAME`). Off port 22 it must
  give lines for `[HOST]:PORT`: the bare host is read from files alone, as in
  OpenSSH. PROGRAM is a whole path, and runs with no shell and no stdin. Each argument takes the tokens of
  a key file and `%H` (the name looked up), `%I`, `%t`, `%f` and `%K` (the
  key's type, fingerprint and base64; `NONE` before one came). Another exit
  code than 0, more than 30 s or more than 1 MiB end the login with one line
  that has its last word on stderr; OpenSSH has no limit, and goes on where
  the program does not start, which podssh does not. `none` asks nobody. The
  words are split as OpenSSH splits them (`argv_split`). A file's needs the
  consent of "A program of ssh_config" below, else it is refused (78). With
  `ProxyCommand=exec:` it may stand in the place of the pin file
  (`UserKnownHostsFile=none`). A jump host is not asked about, as in OpenSSH:
  there the `KnownHostsCommand` of its own block of a file counts. A
  mux (`start`, and the words of `mux add`) asks again at each new login: a
  failure and a key that is refused are 77 there. A machine's `--host-key`
  must hold as well.
- Two runs that meet a new host at once record its key once (T-029): the
  first user file is locked for the write, and read again under the lock. A
  second key of the type that another run recorded meanwhile is refused as
  changed. The lock refuses no reader, OpenSSH included: an advisory `flock`
  on Unix, and on Windows one byte past any end of the file.
- A duration is parsed as a whole string. A malformed duration is an error,
  never zero. A time limit applies to the whole operation, not only to the
  dial.
- `PODSSH_TIMEOUT` gives `--timeout` its default, for each command that has
  the flag (GitHub #12): the flag wins, and an empty value is no value. A
  bad value of the variable exits 78 and names it; a bad `--timeout` exits
  64. It never bounds `ssh`, which has no `--timeout`. For `operator`,
  `proxy` and `pipe`, whose `--timeout` is another name of
  `--ConnectTimeout`, it bounds the session's open alone, and is never
  required (T-613). A command that is not implemented exits 70 first.
- A first login to `node://NAME` waits up to 45 s when every road tried
  reports that the node is away. This covers the measured 7–30 s return to
  a relay. A line on stderr gives the time left. Attempts start at about
  0, 11 and 33 s when roads answer promptly. A configured `ConnectTimeout`
  sets the whole road budget. It includes pauses and dials. A shorter command
  timeout limits the notice and the wait, and reports its usual exit code.
  This applies to SSH, file transfers, run, job and a standalone mux's first
  login. A mux that already schedules dials keeps its backoff and `--wait`.
  The wait ends before SSH or the command starts. Key and node-door refusals
  retain their diagnostics and exit codes. The existing restrictions on `--persist` with a
  node destination still apply.
- `ConnectTimeout` (60 s by default) limits the SSH handshake, and each
  answer of the server while podssh logs in: a server that stalls after the
  key exchange ends the run with 255 and names the request that it did not
  answer. A prompt runs before its request, and the time that the agent
  spends signing (`ssh-add -c`) does not count, nor does the time of a
  security key, whose touch has 30 s (T-229). Nor, since T-588, does the
  question of a new host key, which runs inside the handshake: the
  handshake's limit stops while it waits, and the question has its own
  bound, as each prompt has.
- A handshake that does not finish within `ConnectTimeout` names what came
  (T-588, GitHub #114), one form for each case: "HOST: the SSH handshake did
  not finish within N s: no byte came from the server"; "... N bytes came
  from the server, with no SSH version line: the first line was "TEXT"";
  "... SSH-2.0-OpenSSH_10.0p2 came, then nothing after this side's KEXINIT";
  "... VERSION came; the last messages were the server's KEXINIT and this
  side's KEX_ECDH_INIT". Through a node, the far end is the node's TARGET
  after the layer opened, and the bytes of the layer and of the end-to-end
  channel follow each way: "(through the layer: N bytes from the node, M
  to it; through the end-to-end channel: N from it, M to it)", or "the
  resumable layer to the node did not open". The record reads the stream
  between russh and the road (`crates/podssh-ssh/src/handshake.rs`): the
  lines before the version line, the version line, and the header of each
  packet up to NEWKEYS, after which the packets are encrypted.
- 10 s into a handshake that has not finished (through a node, 10 s after
  its layer opened: the node's own bound on its TARGET's answer), one line
  says where it is, as above, and that it waits until `ConnectTimeout`; so a
  long `ConnectTimeout` is no long silence. While the question of a host
  key waits and none of stdin, stdout and stderr is a terminal, the line
  says that the question waits, its bound, and
  `-o StrictHostKeyChecking=accept-new`; a person at the terminal gets no
  line in the middle of the question.

## `ssh_config` (milestone M8)

`podssh ssh` reads `~/.ssh/config` and then the system's file
(`/etc/ssh/ssh_config`, `%ProgramData%\ssh\ssh_config` on Windows), or only
the file of `-F FILE`, or of `PODSSH_SSH_CONFIG` when `-F` is not given;
`-F none` reads no file (T-043, T-044).
So do `cp`, `mv`, `scp`, `sftp` and the `ssh:` address of `pipe`, which reach
a host as `podssh ssh` does. A line goes through the same parser as `-o`,
and an error names the file and the line. The command line beats the file:
`-l`, `-o User` and `user@host`, then the file's `User`; `-p`, `-o Port` and
`host:PORT`, then the file's `Port`. A missing `-F` file exits 78; a missing
`~/.ssh/config` is no error. On Unix, `~/.ssh/config` must be the user's or
root's, and no one else may change it, checked on the file that a link
names; a file that `-F` names is the user's choice, and is not checked.
`ProxyCommand podssh proxy %h %p`, which a user of OpenSSH writes for
podssh, is accepted, as `podssh ssh` takes that road anyway, and so is
`ProxyCommand none`; `-v` names the file and the line of one that podssh
does not run. The first `ProxyCommand` holds, as OpenSSH reads the first
alone (T-502): either value, on the command line or in an earlier block,
goes past a later block's command, so `-o ProxyCommand=none` goes past a
`Host *` that names a jump host for OpenSSH, and keeps each other setting
of the file; it holds for each hop of `-J` too. A `ProxyJump` after the
`ProxyCommand` that holds is not read, as OpenSSH 10.3p1's `parse_jump`
does not read it then (`readconf.c`); one given before it keeps its hops.
A command with no value before it that the user did not allow ("A program
of ssh_config" below) is refused with its file and line (78), and the refusal
names `-o ProxyCommand=none` (Q70); `cp`, `mv`, `scp`,
`sftp` and each verb that reaches a host read it the same way. `Include` is
read where it stands, with each file that it reads checked as
`~/.ssh/config` is. A `Match` line starts a block that applies when each of
its criteria holds (T-045): `all`, `host`, `originalhost`, `user`,
`localuser`, `tagged`, `command`, `sessiontype`, `version` (it matches
`OpenSSH_10.3p1`, the release whose reading podssh follows), `final` and
`canonical`, each with `!`, and each with a comma list of patterns but the
last two and `all`. `Match exec` and `Match localnetwork` are refused by
name with the file and the line (78), and run nothing, where they would
decide the block: podssh runs no program for a configuration, and probes no
interface. `Tag` and `-P` set the tag of `Match tagged`. The keywords of the GSSAPI patch of Debian and Fedora
(`GSSAPIKexAlgorithms` in Fedora's crypto policy) are accepted with no
effect, as podssh has no GSSAPI. The rest of Fedora's crypto policy
applies (T-505): its `Ciphers`, `MACs`, `KexAlgorithms`,
`HostKeyAlgorithms`, `PubkeyAcceptedAlgorithms`, `CASignatureAlgorithms`
and `RequiredRSASize`, read in the final pass of its `Match final all`,
restrict what podssh offers as they restrict OpenSSH, with no note, as
they come from the system's file.

Each hop of `-J` or `ProxyJump` reads the blocks of its own name, as
OpenSSH's jump host does (T-290): its `HostName`, `Port`, `User`,
`IdentityFile`, `HostKeyAlias` and the settings of its host keys and login.
Its `user@` and `:PORT` beat the file; with neither a `user@` nor a `User`,
the hop logs in as the local user, never as the destination's: `-l`, `-p`
and the destination's blocks are the destination's alone. The `ProxyJump` of
the first hop of a list puts its own chain before it; a later hop's is not
read, as OpenSSH gives that hop the hops before it as its `-J`. A chain that
comes back to a hop is refused (64), and so is one of more than 16 hops. The
settings of host keys, authentication, keys and time of `-o` and `-i` hold
for each hop too, where OpenSSH's command line holds for the destination
only.

These are the rules of OpenSSH 10.3p1, measured with `ssh -G`, and podssh
follows them; `crates/podssh-cli/tests/ssh_config_file.rs`,
`crates/podssh-cli/tests/ssh_config_include.rs` and
`crates/podssh-cli/tests/ssh_config_match.rs` hold OpenSSH's results:

- The first value obtained wins, from top to bottom. The most specific block
  does not win.
- A `Host` pattern matches the host as typed, with its case: `Host MyHost`
  does not apply to `myhost`. A negated pattern excludes the host from that
  block only, and a line of negated patterns alone matches nothing.
- `IdentityFile` and `-i` add up; they do not replace each other.
- A `#` that starts a word outside double quotes starts a comment, also
  after a value.
- `IgnoreUnknown` holds for the keywords after it. Only the first one
  counts, and `-o IgnoreUnknown` beats the file's.
- `HostName` takes `%h`, the host as typed, and `%%`; another token is an
  error. The result is lowercased.
- `Include` is expanded where it appears, its arguments in order and the
  names of a glob sorted; a wildcard may be in a directory part too. A
  relative `Include` starts from `~/.ssh` (a user's file, also one of `-F`)
  or `/etc/ssh` (the system's), not from the directory of the file that
  includes it. It takes `~` and each `%` token but `%T`, with the values of
  the moment: `%p` the port of `-p` or of an earlier `Port`, else 22; `%r`
  the user of `-l` or of an earlier `User`, else the local user; `%h` an
  earlier `HostName` as written, else the host as typed.
- A file that an `Include` reads is checked as `~/.ssh/config` is, also
  from a file of `-F`. A missing file is no error, and a directory that a
  glob names is skipped. A `Host` line in an included file holds to the end
  of that file. A chain of more than 16 includes is an error.
- `*` matches across dots.
- `Match` never overrides a value that is already set. Its block applies
  when each criterion holds. `host` and `originalhost` match with no regard
  to case, the others with it, and `criterion=patterns` reads as `criterion
  patterns`. `host` is the host after a `HostName` read so far, also one
  that a `Match` block set; `user` is the user of `-l`, `-o User` or
  `user@host`, else of a `User` read so far, else the local user; `tagged`
  with no tag, and `command` with no command, match `""`. `RemoteCommand` is
  no command for `command` and `sessiontype`. `all` stands alone, or after
  one criterion: `Match all host h` is an error.
- A `Match` with `final` and no `!`, also one whose other criterion fails,
  asks for a final pass: each file is read again, `Host` lines and `Match
  host` see the host after `HostName`, lowercased, `final` and `canonical`
  hold, and the blocks that apply then fill what is still unset; a
  `HostName` in that pass is not taken. A `HostName` alone asks for no final
  pass, and with none `canonical` never holds. A key file and a forward
  given twice are kept once, `SendEnv` adds up, and the first `SetEnv` line
  holds whole.
- Debian 13 starts its system file with `Include
  /etc/ssh/ssh_config.d/*.conf`; Fedora 42 includes its crypto policy from a
  `Match final all` block.
- A missing `-F` file is an error (255), and `-F` stops the reading of each
  other configuration file. A missing `~/.ssh/config` is not an error.
- `~/.ssh/config` that is another user's than the user's or root's, or that
  the group or others can change, is an error; a link is followed. A file
  of `-F` is not checked.

One difference, on purpose: OpenSSH checks each line, also in a block that
does not apply. podssh reads only the blocks that apply, as it refuses some
keywords that OpenSSH runs (`LocalForward`), and a block for another host
must not stop each connection.

NOTE: In its recommended parsing mode, `ssh2-config` 0.8.1 drops
`ProxyCommand` and `StrictHostKeyChecking` silently (read 2026-10-01). Do not
use it.

## The status of the net

`podssh ping NAME`, `podssh status --net` and the sections `carriers` and
`net` of `podssh doctor` (T-435, milestone M10, [mesh.md](mesh.md)) are
Tailscale's `ping`, `status` and `netcheck` for the net of `podssh net`.

- **`podssh ping node://NAME`**, and `podssh ping NAME` of a member with the
  role `node`, read as `podssh ssh` reads the destination, race the roads
  that `ssh` races to that node, chosen as it chooses them, in its order and
  with its delays (`crates/podssh-cli/src/ssh/road_probe.rs`): the pair's
  road, with the Piping Server road behind it when no other road races, as
  `ssh` takes the pair's road alone; and the iroh road, the DERP road, the
  OpenTunnel road, the record's roads and the transit road where `ssh` has
  them. The race is measured, not won: each road that starts runs on to the
  far end's first bytes, so each has its time
  (`PodUtils/podcrates:crates/pod-session/src/race.rs`, `each_timed`); a road whose
  wait came after another answered still starts at its wait, as the race
  would have started it had the first been slow; a fallback that waits for
  each road before it to fail does not start once one answered, and says so.
  The road that answered first is the first far end that spoke, from the
  start of the race, as `ssh -v` names it. The whole measure has a bound of
  45 s, above each road's own limits.
- **What `ping NAME` opens.** Each road that starts opens its one connection,
  as a race of `ssh` opens it, and its link ends as soon as the far end
  spoke, before a byte is sent on it: no `OPEN`, so the node opens no session
  and dials nothing at its TARGET, and no end-to-end channel is made, as no
  session goes above the roads. Nothing logs in, so `ping NAME` needs no key
  of the node's server; the login, the echo and the throughput stay a host's
  measures, and `--size`, `--count` and `--target` with a node are 64.
- Its lines: one for each road, `node://NAME: ROAD: answered in T ms`, with
  `, started S ms into the race` for a road that did not start first, or
  `failed after T ms: WHY`, or `not started`; then `node://NAME: ROAD answered
  first, in T ms`, or `node://NAME: not reached: no road answered`. `--json`
  gives one object: `node` (`name`, `roads`, each with `road`, `started`,
  `started_ms`, `ms`, `answered` and `error`, then `won` and `won_ms`) beside
  `schema`, `podssh`, `relays` (empty), `destination` (null) and `exit`. 0
  when a road answered, 69 when none did or with `PODSSH_OFFLINE`, the
  refusal's code of the node's resolution before anything connects.
- **The record of the roads** (`crates/podssh-cli/src/net/reached.rs`).
  Each race to `node://NAME` keeps its end in `net-roads.json` in the cache,
  by the label: the road that answered first, its time and when, written by
  `ssh`'s race and each of its resumes, a copy's race, `ping`, and the
  pair's road alone where `ssh` and the copies take it; and the race that
  found no road, with why. At most 256 labels, the oldest word going first;
  two runs at once may each lose the other's word, which costs a status line
  its newest race and nothing else. It holds no secret.
- **`podssh status --net`** (`crates/podssh-cli/src/net/state.rs`). The line
  of `status` has `net` in each run: the net held, read with no connection
  (`name`, `serial`, `owner`, `expires_ms`, `ended`, `file`, `count`), null
  when this host holds none or `PODSSH_NET=no`, and `error` when its file
  does not read, which never stops the line. With `--net`, `net.members`
  too: each member's `name`, `roles`, `key` (its fingerprint), `tickets`
  (their kinds, never a ticket) and `routes`, and of the record `reached`
  (`road`, `ms`, `ago_s`), `missed` (`why`, `ago_s`) and `last`, `reached` or
  `missed`, whichever came last, or null. `status` still opens no connection
  and writes nothing.
- **`podssh doctor`'s section `carriers`** (`crates/podssh-cli/src/doctor/carriers.rs`):
  the public carriers of Q65 that this host reaches, as the roads of a node
  try them unasked, one connection through the proxy each, one after
  another: the transit relay of `PODSSH_TRANSIT` (Least Authority's), its
  WebSocket opened and closed with no line said, so that it pairs nothing;
  each mailbox of `PODSSH_PAIR_MAILBOX` (magic-wormhole's, then Least
  Authority's), its welcome read and podssh's application bound, no
  nameplate claimed; and each Piping Server of `PODSSH_PIPING` (`ppng.io`,
  then `piping.onrender.com`), asked its `/version`, which waits for no
  sender; and croc's bridge of `PODSSH_CROC` (getcroc.com's, from
  `pod-services`, a third party's, which `PODSSH_LAST_RESORT=no` turns off
  too; T-694), its WebSocket to the first relay opened and closed with no
  frame, so that it joins no room. A variable's `no` asks
  none of its carrier (`????`), a value that its road refuses is `FAIL`. The
  Wisp demo server is a forwarder: the line `fallback` names it, and
  `--forwarder wisp` asks it.
- **The section `net`** (`crates/podssh-cli/src/doctor/members.rs`): the net
  held, read with no connection, `FAIL` for a file that does not read or a
  net that ended; then `/health` of each member with the role `relay`, at
  most 8, one after another, at the host that its object names in the
  document (the field `relay`, T-617), verified with doctor's trust, as the
  relay section asks the relay hosts; one with no host is `????`. With
  `PODSSH_OFFLINE`, the net's line comes and no member relay is asked.
  `--quick` leaves out both sections.

## The shares of a node

`podssh share` (T-433, milestone M10, [mesh.md](mesh.md), section 5)
offers a running node's local services by name to its net, as Tailscale's
serve offers a node's; `podssh serve` is M5's server in the cage (T-248), so
this one takes another word. A share is a route of the node (T-089) that
the node reads from a file for each session, so that it is added and
removed while the node runs.

- **The commands**, on the node's host: `podssh share add NAME=HOST:PORT`
  shares a TCP service as `node://NODE/NAME`, or gives a share a new
  target; `podssh share rm NAME` takes it away (64 when there is none);
  `podssh share ls` writes each share on stdout, its name and its target
  apart by a tab. Each says on stderr what it did, the file and the address
  that reaches it. A name has the form of a route's; a `udp:` target is
  refused (64), as a UDP flow is a node's one TARGET (T-168).
- **The node of this host**: `--node NAME`, the label of `podssh node
  NAME`; with none, the one node whose key or shares are in the cache, else
  a refusal that names them (64). `--shares FILE` names the file in place
  of the cache's, as the node's own `--shares FILE` does.
- **The file** (`crates/podssh-cli/src/share/file.rs`): `node-NAME.shares` in
  the cache, beside the node's key, or the file of `podssh node --shares
  FILE`; one `NAME=HOST:PORT` on each line, `#` before a comment, mode 0600.
  A change takes the lock of `FILE.lock` beside it, reads the file again
  there, and replaces it whole by a rename, so that two changes at once both
  count and a node never reads half a file; a lock that another change
  keeps for 5 s fails this one (75), and a file system with no locks takes
  the change with none. The lines that a change does not touch stay, a
  person's comments with them. 256 shares at most. `PODSSH_CACHE_DIR=none`
  keeps no file: `--shares FILE` names one, on both sides (78 with neither).
- **The node** (`crates/podssh-cli/src/share/serve.rs`): a node of the
  end-to-end channel reads its file again for each session that names a
  route of no target of its command line, on each of its roads but the
  quick tunnel's, which serves one TARGET with no route; a route of the
  command line wins over a share of its name. So it serves routes on each
  road from its start, the share file empty or missing. Its first lines
  say where the file is and what it holds; a line that is no share, or a
  file that it refuses (one that others may change, a link), is said once,
  until what it reads changes, and serves nothing. A share's target is
  dialled at its session alone, never at the start, and checked as an
  sshd on a roost (`--sshd`). `--shares` is refused (64) with `--no-e2e`,
  `--temporary`, `--quick-tunnel` and a `udp:` TARGET, whose sessions carry
  no route; `--install` keeps it, by its absolute path.
- **Who reaches a share**: as a route. An allowlist's `routes=` names it;
  the net's policy names it as `NODE/ROUTE`; a grant used once names it as
  its route; with no allowlist and no net, each operator with the pair's
  connect token. A share that the node does not hold, and one that the key
  may not use, are refused with the same words, before any dial.
- **The net's list** (T-429): the owner lists a node's shares by name in
  the net's document, `podssh net add lab KEY --roles node,share --shares
  web,db`, only with the role `share` (64), each a route's name; a member's
  object then has `"shares"`, and one with none is written as before.
  `podssh share ls --net` writes each share that the net held here lists,
  the member, the name and `node://NODE/NAME` apart by tabs. The list is
  the net's directory; each node serves what its own file holds.
- **The budget of the layer** (T-300): a node's session through routes now
  counts against the budget once the channel let its key in and its route
  and grant passed, as a session of a node with no route did; before, a
  routed node counted a visitor before its key was checked.

## TUIC servers: `--tuic FILE`

T-581, the operator's ruling Q82: a TUIC server that the user runs
(sing-box, mihomo, shoes, Itsusinn's tuic) takes the destination over QUIC
and is the road in place of the relay where UDP passes. `--tuic FILE` makes
it the road for `ssh` and each command that reaches its server as `ssh`
does (`podssh_ws::tuic`, with the feature `quic`, which the binary turns
on).

- FILE is private (as a pair file): a share link on each line,
  `tuic://UUID:PASSWORD@HOST:PORT?sni=&alpn=#TAG`, tried in order; the UUID
  and the password never go to argv, a log or a message.
- A probe first (`pod_quic::probe`, as the quick tunnel's): one QUIC packet
  of a reserved version to HOST:PORT; with no Version Negotiation within 1 s
  the server is not tried, and the line says that UDP does not pass (69).
  QUIC is UDP, which no HTTP proxy carries: the road goes beside
  `HTTPS_PROXY`, and `-v` says so.
- QUIC on noq (`pod_quic::connect`) with podssh's provider, TLS 1.3 checked
  for `sni` (else HOST) with podssh's trust (`--ca-file`), ALPN `h3` unless
  the link names others; under `PODSSH_ECH=strict` a server whose `sni` is a
  dotted name (no address) is not tried, and nothing is sent (69): QUIC's
  hello is never sealed. `Authenticate` on a unidirectional stream: the
  UUID's 16 bytes and 32 bytes of TLS's keying material exporter, with the
  UUID's bytes as its label and the password as its context. `Connect` on a
  bidirectional stream, the session's bytes after it at once; a
  `Heartbeat` datagram each 10 s, beside QUIC's own keepalive.
- The server never answers a command: a session waits up to 10 s for the
  target's first bytes. A closed connection is a UUID or a password that the
  server did not take, said with the server's code and words (77 in
  `exit_code`; `ssh` exits 255); a stream ended with no byte is a target
  that the server could not reach, or whose address its rules refuse (69).
- Refused by name (78): `allow_insecure` (and `insecure`, `allowInsecure`),
  a `version` other than 5, a `congestion_control` that names no
  controller. `congestion_control`, `udp_relay_mode`, `disable_sni` and
  `reduce_rtt` pass: the first is the sender's own, and the road carries no
  UDP of its own.
- `podssh proxy --tuic FILE HOST PORT` is the pipe of `ProxyCommand`
  through the same servers: TUIC's server never answers a request, so a
  pipe takes the stream after 3 s of silence. `podssh doctor --tuic FILE`
  checks each server: UDP to its port, then GitHub's host key through it.

## A TURN server: `--turn turns:HOST[:PORT]`

T-621, the operator's rulings Q66, Q93 and Q95: a TURN server that the user
runs (coturn, as a server of calls or chat often has one on 443) dials the
TCP target that its client names, a TCP allocation of RFC 6062, so it is a
road in place of the relay. `--turn turns:HOST[:PORT]` (RFC 7065; 443 when
no port is named) makes it the road for `ssh`, each command that reaches its
server as `ssh` does, and `proxy`; `PODSSH_TURN` names it where the command
line names no other road; `doctor --turn` checks it.

- The control connection: TLS to HOST, through `HTTPS_PROXY` when one is
  set, checked with podssh's trust (`--ca-file`); an Allocate with
  REQUESTED-TRANSPORT 6, answered by the server's 401 with its realm and
  nonce, then again with the long-term credential (MESSAGE-INTEGRITY over
  MD5(user:realm:password)); a stale nonce (438) is tried once again.
- Connect names the target's address, which podssh resolves in its own
  order of resolvers (`podssh_ws::resolve`); a server waits at least 30 s
  for the target before its 447, so the Connect's answer is waited for 40 s.
- The data connection, the second connection that RFC 6062 needs to the
  same server, an exception of rule 2 of `AGENTS.md` (Q93), only with
  `--turn`: ConnectionBind with the CONNECTION-ID, then the target's bytes
  as they are. The control connection stays open and sends a Refresh a
  minute before the lifetime ends (at its half for a lifetime of two
  minutes or less); the end of the session closes both.
- `--turn-auth-file FILE` (`PODSSH_TURN_AUTH_FILE`): a private file of one
  line, `USER:PASSWORD`, or `auth-secret SECRET` for a coturn of
  `use-auth-secret`, from which podssh makes a user and a password of a day;
  never the URI or argv.
- `turn:HOST[:PORT]` (3478) has no TLS and goes to this host alone (64).
- The refusals: no TCP allocation (442 or 508, or 400 to the Allocate: "the
  server offers no RFC 6062", 69); a credential refused twice (401) and a
  target that the server's policy refuses (403) (77); a target that the
  server did not reach (447, 69).
- The code: `crates/podssh-ws/src/turn/` over STUN's codec of `pod-proxy`
  (`podssh_ws::stun`), which MESSAGE-INTEGRITY and FINGERPRINT complete
  here; `crates/podssh-cli/src/turn/`; a stand-in server in
  `crates/podssh-ws/tests/turn.rs`; the test against coturn
  `crates/podssh-cli/tests/turn_road.rs` and `.github/workflows/turn-interop.yml`.

## Microsoft Dev Tunnels: `devtunnel://TUNNEL[:PORT]`

T-755, GitHub #215: a host whose only way out is TCP 443 reaches a port of
the host of a Microsoft Dev Tunnels tunnel through the service's relay, with
no relay of podssh's. The protocol is `pod-devtunnel` of PodUtils/podcrates
(`v0.33.0`); podssh's glue is `crates/podssh-relay/src/devtunnel/` and
`crates/podssh-cli/src/ssh/cloud/devtunnel.rs`. The road is in a build with
the feature `devtunnel` alone (off by default until its live run); in
another build a `devtunnel://` destination and `doctor --devtunnel` exit 70
before anything connects.

- `podssh ssh [user@]devtunnel://TUNNEL[:PORT]`, as a road of a provider's
  own tunnel (`crates/podssh-cli/src/ssh/cloud.rs`): TUNNEL is the tunnel's
  name, or `ID.CLUSTER` as the vendor's tools show it; PORT is 22 by default,
  and `-p` and `Port` give it. `--direct`, `-4`, `-6`, `HostName` and a `-J`
  hop before it are refused (64); `-J devtunnel://TUNNEL` makes the tunnel
  the first hop of a chain. The host key is recorded under
  `devtunnel://TUNNEL`. `podssh proxy devtunnel://TUNNEL:PORT` is the same
  pipe.
- The steps: the management API (`GET /tunnels/NAME` with the scope
  `connect`) with the user's token; the relay's WebSocket with the
  subprotocol `tunnel-relay-client` and the connect token, through
  `HTTPS_PROXY` when one is set, with podssh's TLS and trust; SSH to the
  tunnel's host inside it, its key one of the API's `hostPublicKeys`, with
  the user `tunnel` and no authentication; a `direct-tcpip` channel to
  `127.0.0.1:PORT` of that host. A relay session that ends is opened again
  with a fresh connect token, at most four tries, and never after a refused
  token (401, 403) or a tunnel that is gone (404).
- The token: `PODSSH_DEVTUNNEL_TOKEN_FILE` names a private file of one line,
  `SCHEME TOKEN` (`github`, `aad` or `bearer`). Or (T-785)
  `PODSSH_DEVTUNNEL_ACCESS_FILE` names a private file of a tunnel's access
  token alone (`devtunnel token TUNNEL --scopes connect`), for a tunnel that
  its owner shares; with neither set the road asks with no token, which a
  tunnel with anonymous access takes; both set is refused (78). Creating a
  tunnel needs a login or a token: Microsoft refuses anonymous creation
  ("Anonymous does not have 'create' access scope"), `--allow-anonymous`
  grants anonymous clients only, and a host with no login runs with a token
  that an account makes (`devtunnel host -t TOKEN`, T-1177). A refusal
  names the form that was sent, never a token, and a refusal of the
  management API (401, 403) or a missing tunnel (404) adds a one-line hint
  (`crates/podssh-relay/src/devtunnel/hints.rs`). A token is never in argv, a
  line, the journal or `--json`. `PODSSH_DEVTUNNEL_API` names another base of the
  management API (`http://` to the loopback alone, for a test).
- A failure names its stage (`management`, `websocket`, `ssh`, `channel`,
  `reconnect`, or `setup` for the token file) and exits by its class: a
  refused token or a host key that is not the tunnel's 77; a tunnel that does
  not exist, no host connected or a refused port 69; a time limit or 429 75;
  a token file or a setting that cannot be used 78.
- `podssh doctor --devtunnel TUNNEL[:PORT]` runs the same steps and reads
  the host key of the SSH server at the port; its line names the stage of a
  failure, and the form of the credential that it sent.
- The tests: `crates/podssh-relay/tests/devtunnel.rs` against the crate's
  stand-in (feature `devtunnel-standin`): a session of SSH to a server of
  the test behind the tunnel runs a command; a relay that goes away ends a
  stream with the named error, and a new stream after it works; no token is
  in a line, a `Debug` or a failure. `devtunnel_credentials.rs`: an
  anonymous tunnel with no token file, a refusal that names "no token", an
  access token from its file, and both files refused.

## The GSRN road: `--gsr` (T-707)

A build with the feature `gsr` (`cargo build -p podssh-cli --features gsr`)
has a road through the relay of gsocket, hackerschoice's Global Socket
Relay Network, where two ends that share a secret meet with no account and
no token. Another build refuses `--gsr` and `--gsr-secret-file` with 70,
and passes `PODSSH_GSR_SECRET_FILE` over. The protocol is `pod-gsr` of
PodUtils/podcrates (`crates/podssh-gsr` is podssh's glue), and the relay's
host and facts are the data file `hackerschoice-gsr` of `pod-services`.

- The secret: the first line of a private file, from `--gsr-secret-file
  FILE` or `PODSSH_GSR_SECRET_FILE` (the flag wins), never from argv. It is
  read only as a regular file of the user's that nobody else can read; a
  file with no secret, a second line, a control character, or a secret
  longer than the relay's 32 bytes is 78, in words that never hold it. The
  secret gives the address at the relay and its shard; the relay never
  sees the secret.
- `podssh node NAME TARGET --gsr --allow FILE`: the node keeps one
  registration at that address, by one TCP connection to the relay's port
  443, directly or through `HTTPS_PROXY`'s CONNECT, with a ping each 5 s
  (a proxy was seen to cut an idle tunnel at 15 s). Each client of the same
  secret pairs with it, and the node registers again at once. TLS with SRP
  of the secret (OpenSSL, built from source and linked static, as rustls
  has no SRP suite) keeps the bytes from the relay; the resumable layer and
  the end-to-end channel run above it. Whoever holds the secret reaches the
  door, so the road needs one: `--allow`, or the net's members. The road is
  served alone; `--plain`, `--no-e2e`, `--exit`, a `udp:` TARGET,
  `--spares` and each other road's flag are 64. A first registration that
  fails within 10 s ends the node (69); a later failure is retried after a
  pause that grows to 30 s. A line names the relay as a third party that
  nobody vouches for.
- `podssh ssh node://NAME --gsr-secret-file FILE`: the client races the
  road once each road before it failed, after the bore road and before the
  file hosts' road, with no pair needed here; the end-to-end channel checks
  the node's key by the pins of NAME or `--node-key`. Never with
  `--no-e2e`. A line names the relay before the first link. `cp`, `scp`
  and `sftp` take the road by the variable.
- `podssh doctor`: the section `gsr` says whether TLS with SRP builds
  (`gsr tls`); with `PODSSH_GSR_SECRET_FILE`, one control round trip at the
  shard of that secret by a secret that nobody holds (`gsr`), so that no
  node is disturbed; with `--full`, whether a registration with the pings
  alone lives 20 s (`gsr idle`). With no secret named, no byte goes to the
  relay.
- The tests: `crates/podssh-gsr/tests/stand_in.rs`, a stand-in of the relay
  on the loopback: two ends of one secret move bytes both ways; two ends of
  different secrets, which the stand-in pairs anyway, get no connection.

## SSH through an operator-named command

Use the command-line form below with a known_hosts file supplied by the
lease owner. The example uses a separate SSH configuration for this road.
Give the same connection options to `mux start`, `run`, or `session start`.

```sh
podssh ssh -F none -i "$CLIENT_KEY" -o BatchMode=yes \
  -o 'ProxyCommand=exec:transport-helper connect %n' \
  -o StrictHostKeyChecking=yes -o GlobalKnownHostsFile=none \
  -o "UserKnownHostsFile=\"$PIN_FILE\"" -o "HostKeyAlias=$HANDLE" agent@build.example
```

The pin file must authorize the server under the host key alias. A missing
entry, a changed key, a revoked key, or an unreadable sole source fails
the login. The road requires exactly one user file, strict checking and
disabled global files. A separate fingerprint override is refused.

Name a nonempty program literally so a host or port cannot choose what runs.
On Windows the name and resolved target must identify a native `.exe` or
`.com` file. A name without an extension selects an `.exe`. Batch files
(`.cmd` and `.bat`) pass through `cmd.exe`, which can interpret argument
text as commands. Single or double quotes group arguments.
The whole arguments `%n`, `%h` and `%p` expand to the requested host,
resolved host and port. Other percent expressions are refused. The helper
owns the byte stream and uses stderr for diagnostics. A failed helper ends
this connection. The caller may try another authorized route separately.

**The end of the helper.** The road is there once the first byte of the SSH
server came through the helper. `ConnectTimeout` bounds that wait, else 240 s.
A helper that ends before it fails the connection with one line: its name, its
exit code and the last line of its stderr, which is also shown as it comes.
A mux of a home takes its codes 75 (try again), 77 (not allowed) and 78 (a
wrong setting) as its own. `podssh cp` does so with 77 and 78, and each other
code is its 69; `podssh ssh` ends with 255.
The helper ends with its connection and with podssh:

| | podssh ends | podssh is killed | What the helper started |
| --- | --- | --- | --- |
| Linux | killed | killed by the kernel | killed with it, but not after a kill of podssh, nor at a terminal: there it reads the end of its stdin |
| macOS, BSD | killed | reads the end of its stdin | as on Linux |
| Windows | killed | killed (a job) | killed with it |

At a terminal the helper of `podssh ssh` can ask for a password there. The
helper of a mux has no terminal, as the mux starts it again at any time: one
that needs a person ends with 77 or 78 and says so in its last line. On Windows
no helper has a console window.
The helper of a mux reads the mux's name in `PODSSH_MUX_MACHINE`.

CAUTION: The helper has the environment of podssh, and the one of a mux that of the program which started the
mux or its home, for as long as it runs: `SSH_AUTH_SOCK`, `PATH`, proxies and each other variable. Where the helper is stock `ssh`, it
asks the agent that `SSH_AUTH_SOCK` names before it logs in. An agent that gives no answer, as one of a session that ended or
was restored with the PC, then makes each dial stand still with no word. Give such an `ssh` the option
`IdentityAgent none` in its own file, or start the home with no `SSH_AUTH_SOCK`.

The first ProxyCommand wins. One of ssh_config needs a consent (below). An
earlier value such as `-o ProxyCommand=none` skips it. Shell commands remain
refused. The exec road takes one plain destination. It refuses jumps, a second explicit
road, an address family and a ControlPath that would attach to a preexisting
connection.

For a managed lease, the caller resolves both the handle and the guest
alias to the current lease before each operation. Give `mux start`
`--mux-key HANDLE` with the SSH options and the destination. Then
`podssh mux exec HANDLE COMMAND` and
`podssh mux exec --mux-key HANDLE build.example COMMAND` select the same master.
When you supply both a handle and a destination, spell the startup alias or
resolved host exactly. An omitted login or port inherits the master's value.
A conflicting destination fails with 255, including on `stop` and `forward`,
and with 78 for a mux of a home, where 255 says that a command may have run.
Handles are case sensitive on both platforms. On Unix, `podssh ssh` refuses
a keyed master through `-S` or ControlPath, including `-O` operations (255).
Use `podssh mux` with the exact handle. The socket is still private to this
OS account. A client that speaks the OpenSSH protocol can still address
the socket directly. Only give socket access to programs you trust.

A repeated keyed start checks the host key alias, pin file contents, helper
arguments and effective `HostKeyAlgorithms`, `CASignatureAlgorithms` and
`RequiredRSASize`. A difference returns 255. The master hashes the same
bounded file contents it uses to check the host key. Use a unique handle for
each lease, validate admission before using it, and stop that mux when the
lease ends or the pin changes. A warm channel uses the authentication of
its existing connection.

### Login without a credential

Select `--jump-login none` for the first jump or `--login-method none`
for the destination. Each sends only the SSH none request, even after
a successful key login on a previous connection. Refusal ends that login.
No key, agent or password is offered for it. Other hops keep their methods.

### A program to the first jump

A dial program can carry SSH to a first server (the carrier), behind which
the machine itself has its SSH server on the loopback. podssh then does both
logins itself, with no stock ssh, no shell and no file for each machine:

```
podssh mux add --home DIR NAME --host-key KEYFILE.pub -- -F none -J USER@HOP \
  --jump-proxy "exec:'C:\Program Files\Dial\dial.exe' tunnel --id ID" \
  --jump-login none --jump-host-key any --dial-env NAME=VALUE \
  -i C:/keys/id -p 2222 user@127.0.0.1
podssh mux start --home DIR --all --processes solo --wait 120
```

- `USER@HOP` is the user at the carrier and a name for it. The name goes
  into messages, and to the program as `%h`, `%n` and `%p`. It is not looked up.
- `exec:` is followed by the program and its arguments, split by the quotes
  `"` and `'` alone. A backslash stays as it is. Name the program itself, not
  a script or a `.cmd`.
- `user@127.0.0.1` and `-p` name the machine as the carrier sees it. `-i` and
  `--host-key` are for it alone. Nothing of the carrier's rules holds for it.
- `--jump-login none` and `--jump-host-key` are both needed. Give
  `SHA256:HASH`, the carrier's fingerprint. Give `any` only where the program
  itself makes sure which host it reaches: it takes an unknown or changed
  carrier, and records nothing. A carrier that answers in the place of the
  machine is refused, as it does not have the machine's key.

`podssh ssh` and `mux start` with a handle take the same words. There is no
home then, so the machine's key comes from a file: give
`-o StrictHostKeyChecking=yes -o UserKnownHostsFile=FILE
-o GlobalKnownHostsFile=none`. podssh writes nothing into it. The words also
go into a `--fallback`, which stands alone: each way has its own carrier, key
rule and environment. An implicit earlier jump is refused.

In a mux:

- The carrier is kept in use: a question goes out after 15 s with no byte of
  it, also where the machine behind it says nothing.
- A line that stands still is a pause. A command waits up to
  `--silent-limit` (10 minutes by default) for a silent connection, also
  beside another one that answers. It is lost when the program
  ends, or closes its output: then the answer is that it may still run.
- 8 logins at most are under way at one carrier. A usual sshd drops some from
  the eleventh on.

### Environment of a dial program

Use `mux start --env-keep NAME,NAME` or `mux add --env-keep NAME,NAME`
to restrict what a new mux inherits. An empty list drops every inherited
variable except SystemRoot on Windows. List PATH, HOME, proxy settings or
other names explicitly if the mux needs them. Prefer absolute program paths.
A registered home shares one list across its guard and machines. It saves
only names and reads their values at startup. Stop the home before changing
the list. A single-host mux must also be stopped before setting its list.
Explicit dial environment entries are applied after inheritance.

The child inherits the environment of the process that starts it. podssh
sets PODSSH_MUX_MACHINE for a mux and removes it otherwise. This is not
the short list saved by service installation. Repeat `--dial-env NAME=VALUE`
for **public** values only. These words are visible in argv and saved in
a mux home. `--dial-env NAME` requires a variable of the dialing process.
Set it before starting the guard, including after a restart. An already
running guard does not see changes in the caller's shell.

For secrets give `--dial-env-file ABSOLUTE_PATH`. Make this file private
to the account: one that others can read is refused. Each dial reads it
again after the command line settings. Use UTF-8, up to 64 KiB, one literal
NAME=VALUE per line. Later entries win. Only the path is saved. Restore the
file before restarting. With a file or a required inherited variable, the
program's stderr is discarded to keep private values out of diagnostics. Its
exit status still counts.

On Windows the jump program starts detached with three redirected handles
and no console. Use a native program that works with pipes alone. A console
program that it starts by itself would get a window of its own. Existing
destination ProxyCommands retain their hidden console.

### One carrier for several machines

Where several servers are behind one carrier, as a container and a guest in
it, add `--share-carrier` to the way of each. Ways with the same program,
arguments, environment, first hop, key rule and handshake settings then share
one login at the carrier, up to 32 connections. So the second machine saves
that login. Each machine keeps its own key, user and host key, and a fault of
one is nothing to the others. The end of the carrier ends each connection on
it, and each comes back by itself over one new carrier. A carrier that stands
still takes no new login. The program gets no PODSSH_MUX_MACHINE: leave the
flag off where it needs that.

Only double quotes group the words of a fallback string, also a path with
spaces after `-i`. Quote the entire program with them **inside** the string,
and a program path with spaces inside that with `'`.
For example, pass `--fallback '-J USER@HOP --jump-proxy "exec:PROGRAM ARGS" --jump-login none --jump-host-key any -i KEY USER@TARGET'`
before the primary way's `--`. Give paths that are valid from the mux home.

### One process for a home

On a stopped home, use `mux start --all --processes solo --wait 120`.
The home remembers this choice. The same process serves both the guard
and the machines. A broken connection still reconnects. If the process
dies there is no independent supervisor to restart it immediately.
Start it again with `mux start --all`. Live takeover with `mux restart`
requires a separate supervisor. For a new binary or a change to or from
solo mode use `mux stop --all` then start again. The default remains
`--processes one`, one engine plus a separate guard.

### Reading the capabilities of this build

Run `podssh compat --json` before choosing a command. It reads no settings
and opens no connection. The object gives the package version, supported flags
by command, stable ability words, JSON form versions, exit codes and mux
reason words. A client can ignore new fields and check the abilities it uses.
Versioned JSON Schema documents are in `docs/schemas/`. A remote command
can return any exit code, including one also used by podssh.

### Mux failure words

With `--json` or `PODSSH_ERRORS=json`, a failed mux operation writes one
JSON diagnostic on stderr. Read `source` (podssh or remote), `exit_code`,
`reason_code`, `error` and `sent`. Only false proves the command was never
sent. A confirmed remote exit gives true. A lost answer can give the string
`unknown`. Never retry an uncertain command automatically. Exec and connect
keep their byte streams. The existing result file retains its boolean sent
field, where true includes commands that may have run.

Published reason words:

`busy_elsewhere`, `command_record`, `command_refused`, `config_bad`, `connecting`, `connection_lost`, `dial_failed`, `dial_queued`, `dial_refused`, `dial_timeout`, `down`, `drain_incomplete`, `expired`, `forward_refused`, `forward_target_down`, `host_key_changed`, `host_key_missing`, `internal`, `interrupted`, `locked`, `login_refused`, `machine_silent`, `no_answer`, `no_status`, `no_such_machine`, `not_running`, `output_closed`, `output_unwritten`, `port_held`, `refused`, `remote_exit`, `session_refused`, `sessions_full`, `silent`, `unknown_op`, `unknown_version`, `usage`, `waiting`.

## A program of ssh_config

A `ProxyCommand` or a `KnownHostsCommand` of `~/.ssh/config`, of a file that it
includes, of the system's file or of the file of `-F` can start a program, once
you allowed it (#462, T-1300, T-1351):

```sh
podssh ssh --allow-proxy-command build.example
```

shows the program and its arguments, keeps the consent and connects. After it
each command goes over the program: `ssh`, `cp`, `mv`, `scp`, `sftp`, `each`,
`run`, `job`, `mux start`, `session start`, `edit`, `containers`, `ping` and
`health`. Each of them takes the flag.

- **A consent is for one file, one host, one keyword and the exact words.** The
  same line in another file, as in the `ssh_config` of a repository, needs its
  own: the `HostName` and the `User` of that file would go into it. A later
  `HostName`, `User` or `Port` in the same file asks nothing, and nor does a
  change of the program itself: allow none in a file that others change for you
  (a `git pull`). The record
  holds the SHA-256 of the words, in `allowed-programs` beside podssh's settings,
  mode 0600. The record is the only gate: the flag writes it, and a run that
  does not find the words there starts nothing. `mux add` with the flag among
  the words of the way records the consent and does not keep the flag.
  Where the words changed, each command ends with 78 and names the first word
  that differs; `--allow-proxy-command` allows the new words in place of the
  old. Another host of the same `Host *` block needs its own. With `-f`, `--detach` and
  `mux start` the flag shows and records the words before the run goes to the background. From
  there on, also where `--restart` starts it again, the record alone counts: words that changed
  since are shown to nobody, and are refused. The record keeps the newest 500.
- **With no record** podssh asks at a terminal (`[y/N]`). With no terminal, or
  with `BatchMode yes`, it ends with 78 and names the program.
- **No shell.** OpenSSH gives the words of `ProxyCommand` to your shell; podssh splits them
  itself, with single and double quotes, and starts the program. A first `~/`
  is the home, a first `exec` is passed over, and `%h`, `%n`, `%p`, `%r` and
  `%%` are replaced inside a word. `;`, `|`, `&`, `<`, `>`, `$`, a backquote,
  parentheses, `*`, `?`, `[`, `{`, a line break and, but on Windows, a `\` are
  refused outside single quotes: put such a command in a script and name that.
- **A name stays a name.** A host or a user that starts with `-`, or that holds
  a space or a character of a shell, is refused where it would go into the
  command, as the program may itself be `sh -c '... %h'`.
- **The program** is an absolute path or a name of `PATH`. A path from the
  working directory is refused: it would be another file in another directory.
  On Windows it must be an `.exe` or a `.com`.
- **The file** must be yours or root's, and nobody else may change it, also the
  one of `-F`, which is else not checked.
- **Jump hosts.** The first host of `-J` or `ProxyJump` may have a
  `ProxyCommand` of its own, with the consent of that host. That of a later
  host is not read, as OpenSSH does not read it.
- **`KnownHostsCommand`** runs with no shell in OpenSSH too, and is split and
  filled as there; its program is a whole path. A name that would put an option
  in the place of a token (`HostKeyAlias --x`) is refused. That of a jump host is asked
  for that host.
- The host key is checked as on each other road, by `known_hosts` and
  `StrictHostKeyChecking`. The strict pin of `exec:` on the command line is not
  asked for. The end of the program, its limit and its stderr are as in the
  section above. A `KnownHostsCommand` has 30 s, whatever `ConnectTimeout` says.
- `-v` says "connected in 2.0 s, of which the proxy took 1.1 s".
- `-G` shows the command only where it would start. `podssh mcp` gives its
  clients no way to allow one.
