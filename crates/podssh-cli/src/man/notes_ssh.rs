//! The notes of `podssh ssh`, apart from the others so that each file stays
//! short; the last of them are in `notes_ssh_more`.

use super::notes_ssh_more::MORE;

/// The notes, in order: these, then those of `notes_ssh_more`.
pub const SSH: &[&str] = &join::<{ FIRST.len() + MORE.len() }>(FIRST, MORE);

/// Two lists of notes as one, in order, at compile time.
const fn join<const N: usize>(a: &[&'static str], b: &[&'static str]) -> [&'static str; N] {
    let mut out = [""; N];
    let mut i = 0;
    while i < a.len() {
        out[i] = a[i];
        i += 1;
    }
    let mut j = 0;
    while j < b.len() {
        out[a.len() + j] = b[j];
        j += 1;
    }
    out
}

const FIRST: &[&str] = &[
    "podssh ssh reaches the host through the relay (see THE RELAY), or over TCP with --direct. It needs \
     no installed ssh, no pty and no user database entry.",
    "The direct road is a fallback of podssh ssh. It goes when no relay host opened a session, or one closed a session \
     to an IPv6 target before any byte came. It goes only when the user named no relay (--relay-host, PODSSH_RELAY or \
     RelayHost). podssh ssh then tries it once, as the road table gives it, of the family of -4 or -6 when one is \
     given: one line says that the \
     relay hosts failed and that it tries HOST:PORT directly. It goes through HTTPS_PROXY when one is set, whose \
     CONNECT then names the target. The server's version line must come within 10 s, \
     as a proxy that takes the CONNECT and carries no SSH sends nothing; the proxy is then named. When \
     both fail, the relay's lines come first, then one that names both roads with their times, and the \
     exit is the relay's. -v gives the relay's lines when the direct road carries the session, and says \
     so. --direct is the direct road alone, and a relay that the user names is the relay alone: neither \
     falls back. PODSSH_DIRECT=no, or Direct no in the settings file, turns the fallback off. The commands that reach \
     a server as podssh ssh does (cp, each, job, health, containers, ping, pipe ssh:) do the same. So does the first \
     hop of -J.",
    "Each host that is dialed, the destination after HostName and each hop of -J, is checked before anything connects. \
     The check runs on each road, by the rule of the relay: letters, digits, dots, hyphens and underscores, not first \
     a \
     - or a ., at most 253 characters, or an IPv4 or IPv6 address; else the exit is 64. A name beyond \
     ASCII goes in its ASCII form, whose labels begin xn--. An IPv6 address with a zone (fe80::1%eth0) is \
     taken where this host dials it (--direct) or a jump host does, and refused through the relay.",
    "node://[user@]NAME reaches the node of the pair under the label NAME (see podssh node), through the \
     relay. Its host key is recorded and checked under the name node://NAME. --pair-file gives the pair, \
     or its operator's part, in a file. The session runs the end-to-end channel, with the node's key \
     pinned and this client's key, as podssh operator does: --node-key, --client-key and --no-e2e as \
     there; a changed node key, and a key that the node refuses, exit 255. iroh:TICKET runs the channel \
     too, to the key that the ticket names. A node has no port, and -J, -W and --direct cannot go with \
     it as the destination. -J node://NAME makes the node the first hop of a chain: its roads reach its \
     TARGET, an sshd, whose key is checked under node://NAME. Each later hop is inside that connection, and a node \
     cannot be a later hop. \
     podssh sends nothing until the node's first bytes (30 s at most), to learn whether the node offers \
     the resumable layer; -v says whether it does. With the layer, a lost link to the relay is replaced by a new one. \
     That goes on for as long as the node keeps the session (10 minutes, or its --resume-deadline; -v \
     says it), and the SSH session goes on where it was; one line on stderr tells of each loss and each \
     resume. --resume-deadline TIME waits at most TIME, never longer than the node keeps the session. \
     --no-resume asks the node to end the session with its link: a lost link ends it, with a line, no \
     spare link or move goes beside it, and the node keeps nothing of it; -v says that the node took the ask. A line \
     says that a node of an earlier podssh does not know it and keeps the session as before. \
     When the node forgot the session, as after a sleep of this host longer than its deadline, the line says so. It \
     says how long this side was away by the wall clock. SIGHUP and SIGTERM end the \
     session with its end at the node, which then keeps nothing of it, 2 s at most after the signal; \
     Ctrl-C stays the remote command's.",
    "A spare link: with the resumable layer, podssh watches for a silent node. The node is silent when it has not \
     answered a key or a check of the link for three round trips. That wait is 1 s at least and 3 s at most. The node \
     is silent too when it has said nothing for 20 s. podssh then opens a new link beside the silent one, one each 10 \
     s at most, and checks the old one at once. When the old link speaks first, the new one closes \
     before its handshake; else the new one resumes the session. So a new address of this host costs seconds, not the \
     30 s after which a silent link is dead. -v says each spare link, and which link went on; PODSSH_SPARE_LINKS set \
     to no turns them off. The iroh road opens none: QUIC carries its session across a new address by itself.",
    "A notice while the node is silent: with the resumable layer, a key or a check of the link may wait 5 s for the \
     node's answer. podssh ssh then says how long the node has said nothing, counting up, and how to end the session \
     (~.). With a pty, it shows in the window's title. podssh saves the title first on the terminal's stack of \
     titles and takes it back before the node's next bytes; the screen is not written, and the lines of a loss and a \
     resume are left out meanwhile. That is done only on a terminal known to keep such a stack: xterm \
     (XTERM_VERSION) and VTE (VTE_VERSION), not inside tmux or screen, or another with PODSSH_TITLE_STACK set to \
     yes; elsewhere the lines stay as they are. With no pty, it is a line on stderr, and another when the node \
     answers again. Never in a pipe, nor with -q. When this host wakes from a sleep, podssh checks the link at once. \
     So the spare link and the notice of a link that the sleep took count from the wake. On the forward road \
     through the relay, the same notice tells the relay's silence: with SSH's bytes up, or at a wake, while no \
     question waits, podssh sends a WebSocket Ping. The relay's Pong or the target's bytes answer it, so a key that \
     nothing echoes is no silence; a link that stays silent ends the session about 30 s after its last frame. \
     With --direct, and on a road that tells no silence of its own, the question is SSH's: with a key, podssh sends a \
     keepalive that asks for a reply (keepalive@openssh.com). The reply, even a failure, or any byte of the session \
     answers it; through -J, the target's own, through the hop.",
    "iroh:TICKET, or user@iroh:TICKET, reaches a node of the iroh road (see podssh node), in a build with \
     the feature iroh, as each release binary is. The ticket is the address that the node prints, not a credential: the node lets in \
     only the client keys of its allowlist. This client's key is made on first use, in the cache \
     (client.key, or iroh-client.key of an earlier podssh) or in the file of --iroh-key; podssh prints \
     its fingerprint when it is new, and when a node refuses it, as the line that the node's operator \
     adds. The host key is recorded and checked under \
     the name iroh:KEY, the node's key, which stays when the ticket changes. A node has no port, and -J, \
     -W and --direct cannot go with it yet. The session runs the resumable layer: a lost link is \
     replaced by a new one, for 10 minutes. podssh asks the ticket's relay first, then those of \
     --iroh-relay (see THE RELAY). When the ticket's relay does not reach the node, podssh asks for the node's record \
     of pkarr. It dials the relay that the record names, and says the node's ticket there (see iroh record in THE \
     RELAY).",
    "cf://[user@]HOST reaches a service that Cloudflare's cloudflared publishes under HOST, the name of \
     a tunnel's ssh:// or tcp:// rule: over the WebSocket that cloudflared access tcp opens, through \
     HTTPS_PROXY when one is set, with no relay and no program of Cloudflare's. A name behind Cloudflare \
     Access needs a service token (PODSSH_CF_ACCESS_CLIENT_ID and PODSSH_CF_ACCESS_CLIENT_SECRET) or a \
     token made where its login runs (PODSSH_CF_ACCESS_TOKEN or PODSSH_CF_ACCESS_TOKEN_FILE); a refusal \
     of Access says so. The id and the secret may come from the files of PODSSH_CF_ACCESS_CLIENT_ID_FILE and \
     PODSSH_CF_ACCESS_CLIENT_SECRET_FILE instead. The host key is recorded and checked under HOST. A tunnel has no port here, and \
     -J, -4, -6, HostName and --direct cannot go with it. -J cf://HOST makes a tunnel the first hop of a chain, the \
     hops after it in its channels. So a jump host whose sshd a tunnel publishes reaches the rest; a tunnel after the \
     first hop is refused. podssh proxy cf://HOST is the same pipe. A \
     podssh node that makes the quick tunnel of HOST itself sends the resumable layer's greeting first, \
     where cloudflared's service speaks SSH first: the session then runs in the layer, with the \
     end-to-end channel above it, and a new WebSocket to HOST carries it after each lost one. The node's key is the \
     one of --node-key, the key that the node prints as it starts. Else it is pinned under cf://HOST at its first \
     sight; --node-key with a far end that greets with no layer is \
     refused. SSH's keepalives are off there unless ServerAliveInterval is given. podssh proxy \
     cf://HOST carries the bytes as they are, for cloudflared's services.",
    "iap://[user@]PROJECT/ZONE/INSTANCE[:PORT] reaches a port of a VM of GCP, 22 by default, through \
     Google's Identity-Aware Proxy for TCP, as gcloud compute start-iap-tunnel reaches it: a WebSocket to \
     tunnel.cloudproxy.app through HTTPS_PROXY when one is set, with no relay and no program of Google's. \
     It needs an account with the role IAP-secured Tunnel User (roles/iap.tunnelResourceAccessor), and a firewall rule \
     that lets TCP in from 35.235.240.0/20. It needs a token in the file of PODSSH_IAP_TOKEN_FILE or \
     GOOGLE_APPLICATION_CREDENTIALS (see ENVIRONMENT). The token goes in a header, never in a URL. podssh \
     waits 20 s for IAP to open the session, and a refusal names its step: the token, the upgrade, or the \
     VM, its port or its name. A lost link is taken up on a new one at the bytes that each side had, as gcloud takes \
     it up. A new token goes when the old one expired; a line tells of each. IAP is not made \
     for bulk transfer, and ends a session after an hour with no traffic. The host key is recorded under \
     iap://PROJECT/ZONE/INSTANCE, and the blocks of ssh_config are those of INSTANCE. -p and Port give the \
     port; --direct, -4, -6 and HostName cannot go with it. -J with it first makes the VM the first hop of \
     a chain, as with a Cloudflare tunnel.",
    "eice://[user@]ENDPOINT/ADDRESS[:PORT] reaches a port of an EC2 instance by its private address (an IPv6 one in \
     brackets), 22 by default. It goes through an EC2 Instance Connect Endpoint by its DNS name, which aws ec2 \
     describe-instance-connect-endpoints gives. It reaches the port as aws ec2-instance-connect open-tunnel reaches \
     it: \
     a WebSocket to the endpoint through HTTPS_PROXY when one is set, with no relay and no call to the API \
     of EC2. It needs the permission ec2-instance-connect:OpenTunnel and a credential of AWS in the file of \
     PODSSH_EICE_CREDENTIALS_FILE or AWS_SHARED_CREDENTIALS_FILE, else ~/.aws/credentials (see \
     ENVIRONMENT). Each connection signs a new URL, good for 60 s, which carries the credential: the one \
     URL of podssh that does, by the operator's ruling, and podssh never prints it. A tunnel lasts an hour \
     at most, or PODSSH_EICE_MAX_TUNNEL_DURATION, and an endpoint takes 20 at once; podssh cp goes on in a \
     new tunnel before the end. A refusal gives this host's clock, as a signed URL is checked against \
     AWS's. The host key is recorded under eice://ID/ADDRESS, ID the endpoint's. -p and Port give the \
     port; --direct, -4, -6 and HostName cannot go with it, and -J with it first makes the instance the \
     first hop of a chain.",
    "warp://[user@]HOST[:PORT] reaches a port of any host, 22 by default (an IPv6 address in brackets), inside WARP's \
     tunnel. It needs a build with the feature warp, as each release binary is: MASQUE over HTTP/2 to Cloudflare's \
     endpoint \
     162.159.198.2:443 (or PODSSH_WARP_ENDPOINT), through HTTPS_PROXY when one is set, with no relay and no \
     account; Cloudflare's network reaches HOST, whose name is asked of 1.1.1.1 inside the tunnel. Each \
     endpoint of the device goes in turn, one at a time, the dial of each but the last within 3 s: the one \
     that last opened, 162.159.198.2:443, then the peers that WARP's API gave, on port 443; one that the way out does \
     not reach, or whose edge fails or carries nothing, gives way to the next. The device's record keeps the one that \
     opened. The \
     first run registers a device with WARP's API (api.cloudflareclient.com, else api.devices.cloudflare.com, \
     or PODSSH_WARP_API first; a failure names each), once PODSSH_WARP_ACCEPT_TERMS=yes accepts Cloudflare's \
     Terms, and keeps its record in the cache (see FILES); each run then reads it. The proxy must take a \
     CONNECT to that address: one that allows listed names alone refuses it, and podssh doctor's line \
     egress takes names the case. A certificate of another key than the endpoint's pinned one sends podssh \
     to WARP's API for the device's record again: a new key that the API gives is kept in the record and \
     tried, and once more a second later; a key that the API never gave is never taken. Else the \
     certificate is a proxy's that re-terminates TLS: it is named by its issuer, and the road is not \
     tried again in the run. Once the tunnel opens, one TCP connection inside it to 1.1.1.1:443 must be \
     answered through it, tried twice 700 ms apart: a front door that takes TLS and relays nothing is \
     named so (69), not left to time out each stream; PODSSH_WARP_PROBE=no skips the probe. Where a \
     probe of UDP to the endpoint answers, the same tunnel goes over HTTP/3, each packet in a QUIC \
     datagram: after HTTP/2 failed to reach it, or first (PODSSH_WARP_H3). TCP \
     inside the tunnel is smoltcp's, in this process, with no TUN device. The host key is recorded under \
     warp://HOST. -p and Port give the port; --direct, -4, -6 and HostName cannot go with it, and -J with \
     it first makes HOST the first hop of a chain.",
    "ssh+tls://[user@]HOST[:PORT], as the destination or as any hop of -J, is SSH inside TLS, as stunnel \
     serves it, port 443 by default: TLS goes over the stream that reaches the hop (the relay's, --direct's through \
     HTTPS_PROXY, or the channel of the hop before it). Its certificate is checked for HOST with podssh's trust \
     (--ca-file, SSL_CERT_FILE, CaFile, else the system's). SSH then runs inside it, the host key checked as for each \
     hop and recorded under [HOST]:PORT. A proxy that waits for TLS on port 443 carries \
     it where it ends plain SSH. A failure names its step: the connection, TLS (an unknown issuer, or a \
     certificate for another name), or SSH. podssh doctor --hop ssh+tls://... probes it inside TLS.",
    "tor://[user@]HOST[:PORT] reaches a port of any host, 22 by default (an IPv6 address in brackets), through the Tor \
     network. It needs a build with the feature tor: Arti in this process, with no relay and no \
     account, and no program besides; each of its connections to a Tor relay goes through HTTPS_PROXY when one is set. \
     In that case it goes to a relay on port 443 alone, or on the ports of PODSSH_TOR_PORTS. An exit \
     resolves HOST and connects to it; an exit's policy, or the host, may refuse Tor. The first run fetches \
     Tor's directory, which can take a minute; Arti keeps it and its guards in the cache (see FILES), and \
     later runs start sooner. With PODSSH_TOR_BRIDGES, the first hops are the bridges of that file alone, plain or \
     through meek_lite or WebTunnel. podssh speaks those in this process, and they pass where HTTPS passes (see \
     ENVIRONMENT). The host key is recorded under tor://HOST. -p and Port give the port; \
     --direct, -4, -6 and HostName cannot go with it, and -J with it first makes HOST the first hop of a \
     chain.",
    "-f, --detach and ForkAfterAuthentication yes send the run into the background once its request went \
     (after the login; -L and -D are bound before it), with a command or -N, as OpenSSH's -f; a shell or -W \
     is refused (64). A command then reads no stdin (-n), and its output goes to the log. podssh does it \
     itself, with no other program: it starts this program again (as podssh --detach-child ..., a form that podssh \
     alone writes). Its prompts (a password, a passphrase, a host key) use this terminal until it is ready; then it \
     leaves this terminal and its session (setsid, SIGHUP ignored; on Windows its console, and the caller's job: \
     where the job lets no process leave, Windows' WMI service starts the run, and a line says so). It keeps no descriptor that it inherited, so that a caller that reads its pipes to their end \
     ends with the parent. The parent prints the child's pid \
     and its log (detached/ssh-PID.log in the cache; see FILES) and exits 0; a failure before then is its \
     code, its lines on stderr. On Linux, from a login session's scope, the run then asks the user's systemd for a \
     scope of its own (podssh-detached-PID.scope). It asks over D-Bus on this host. So a logout does not end it where \
     logind ends a session's processes. The run says the outcome in its log; \
     the user's last logout still ends it where lingering is off (loginctl enable-linger), as it ends \
     the user's systemd. PODSSH_SYSTEMD=no asks nothing. At ready the run leaves the caller's working directory for \
     the root. It keeps the caller's directory when a word of the run is a relative path or a command that runs here \
     (exec: of pipe, LocalCommand). \
     Where the sandbox has no /dev/null, its stdin is a pipe that is closed. As the first process of a namespace it refuses (69); a unit of systemd, \
     WSL and Termux, which may end it still, are named first. A CI's job ends it at the job's end: podssh \
     touches no variable by which a CI finds its processes. --persist keeps the forwards going across a \
     lost relay. With --restart a small process stays in the background between the parent and the run (the \
     pid printed is its own): once the run is ready, it starts the run again whenever it ends (a crash, a kill, an \
     abort), after the relay's backoff. It does not start it after 64, 77 or 78, which a new start would repeat. Nor \
     does it after its own SIGTERM, which it passes on; a run that lasted 30 s starts the count again, and it \
     never gives up. It holds no connection, and killed, it leaves the run going. Each run beats each 10 s \
     from its runtime (the time of detached/NAME.alive); one that beat, then gave no beat for 90 s (a hang, a stopped \
     process), is ended (SIGTERM, then SIGKILL after 10 s). It is started again, with a line in the log; one that \
     never beat is not ended for it. node and pipe take it too. \
     --detach-name NAME names the run (else its verb and its pid): a second start of a name that runs refuses \
     (75), and podssh detached lists the runs, says the state of one and stops it.",
    "--forwarder TEMPLATES reaches the first hop through WebSocket forwarders of other products, in place \
     of the relay: services that dial the host and the port that a client names and carry its bytes. They are the \
     plumbing of a MUD client or of an SSH client in a browser. A template is a ws:// or wss:// URL with {host} and \
     {port} once each, in its path or its query. podssh fills them with the target, checked as each target of the \
     relay is and then percent-encoded, as in wss://web-proxy.mudlet.org/?host={host}&port={port}; or a URL with \
     neither, and then podssh sends the target in a \
     first text frame, {\"Host\":HOST,\"Port\":PORT}. It takes the forwarder's answer {\"status\":\"ok\"} before the \
     target's bytes, as ssheasy's proxy does. A list, separated by commas, \
     is tried in order: a forwarder that refuses the upgrade, closes within 3 s of it, or answers with a \
     failure gives way to the next. The dial is that of a WebSocket by its URL: TLS checked for the \
     forwarder's name, through HTTPS_PROXY when one is set, and no relay token, no mint and no pool. \
     Binary frames carry the bytes; a forwarder's text frames are its own words, shown with -v and never written into \
     the session. A close other than 1000 names the forwarder, its code and its reason. \
     A forwarder is another product's endpoint: it publishes no limit and can stop at any time, so name \
     more than one. PODSSH_FORWARDER and Forwarder of the settings file give the list too, below the \
     flag. A run has one road: --relay-host, --relay-failover, --direct, PODSSH_RELAY beside PODSSH_FORWARDER, -4 and \
     -6 cannot go with it. Nor can a destination with a road of its own (node://, iroh:, cf://, iap://, eice://). A \
     template may name a forwarder that you run yourself.",
    "wisp+wss://HOST/PATH/ (or wisp+ws://) names a server of the Wisp protocol, Mercury Workshop's. It carries TCP \
     streams over one WebSocket and takes the target in a CONNECT packet of its own. So its URL has no {host} and no \
     {port}, and its path ends with /. podssh opens one stream for each session: it \
     offers version 2 of the protocol and speaks version 1 with a server that answers so; it sends no data \
     past the credit that the server's CONTINUE gives; a stream that the server closes before its first \
     bytes gives way to the next forwarder, with the server's reason (0x42, unreachable; 0x48, blocked; \
     0x49, throttled; and the others of the protocol); the server's message of the day is shown with -v. \
     A server that requires a password or a key is refused, as podssh sends neither.",
    "Four words name public forwarders, which the binary carries by the operator's rulings: three that GitHub's issue \
     59 measured: mudlet, the Worker of Mudlet's web client, wss://web-proxy.mudlet.org/, on Cloudflare, whose runtime \
     refuses port 25, private addresses and Cloudflare's own; ssheasy, the proxy of ssheasy's SSH client in a browser, \
     wss://ssheasy.com/p, which takes the target in a first frame. It slows a connection to 100 KiB/s after 1 GiB and \
     takes one connection a second from each address; and \
     mudix, an older copy of Mudlet's Worker, wss://mudix.delwing.workers.dev/, on one person's name; then wisp, \
     Mercury Workshop's demo server of the Wisp protocol, wisp+wss://wisp.mercurywork.shop/, which is for demo and \
     testing. It allows 500 kB/s for each address and resolves names through a resolver that blocks malware and adult \
     names. They serve their own products' users. podssh falls back to them when each relay host failed with no word \
     about the target. Such a failure is a dial, TLS, a time-out, an upgrade, the relay's own 5xx or a refused token. \
     The relay must also be podssh's own choice: no --relay-host, PODSSH_RELAY or RelayHost, and no -4 or -6. podssh \
     then sends the target to them in that order, 10 s at most each, wisp last and never first. They come after the \
     direct road when that one is tried (PODSSH_DIRECT), as the direct road sends the target to no one else; podssh \
     proxy, which has no direct road, tries them \
     at once. The relay's 502 of a target that it could not reach, and its refusal of a target by its policy, end the \
     run. The run ends with the relay's words, as no forwarder reaches that target better. A line says what goes \
     to whom first, and one line gives each one's reason when none carries the session; a bad setting ends \
     the run as before, and no relay token goes to them. PODSSH_FORWARDER_FALLBACK=no, or ForwarderFallback \
     no, turns this off; doctor's line fallback says so, unmeasured, and doctor --forwarder WORDS asks them.",
    super::notes_public::PUBLIC,
    "--shadowsocks FILE reaches the first hop through Shadowsocks servers, in place of the relay: a server \
     that takes the target in an address header and dials it, with a key in place of a token. FILE must be \
     yours and closed to others (chmod 600), as each secret file is: each line is an ss:// URI of SIP002, \
     ss://USERINFO@HOST:PORT#TAG. Its USERINFO is method:password in base64url or percent-encoded (the older form, all \
     of it in base64, is read too); or subscription https://URL, a list that a provider serves; # \
     starts a comment. The methods are the AEAD ones, chacha20-ietf-poly1305, aes-256-gcm and aes-128-gcm, \
     whose key is a password; and those of Shadowsocks 2022 (SIP022), 2022-blake3-aes-128-gcm, 2022-blake3-aes-256-gcm \
     and 2022-blake3-chacha20-poly1305. Their key is the base64 of 16 or 32 bytes that the server's operator gives, \
     and their header holds this host's clock: a server more than 30 s \
     off is named, with this host's clock. A key of several users (iPSK:uPSK, SIP023) and a key that names a plugin, \
     another program, are refused (78). So is a line that cannot be read, named by its number and never its text. The \
     servers are tried in the \
     order of the file: TCP to the server, through HTTPS_PROXY when one is set, then the salt and the \
     target; a server gives way to the next when it does not answer with its salt and its first chunk within 10 s. So \
     does one that closes, or whose chunk does not open. Silence names the proxy as the likely cause when \
     one carried the TCP: a proxy that waits for TLS on port 443 carries no Shadowsocks. A subscription is fetched \
     over TLS, checked with podssh's trust (--ca-file), at most 1 MiB. It is read as lines of ss://, the same lines in \
     base64, or SIP008's JSON; its list is kept in the cache (see FILES), read for a day, and \
     fetched again when each kept server failed; at most 16 servers of a list are tried. The password \
     goes into the key and nowhere else, and a line shows a subscription by its host alone. The host key \
     of SSH protects the session, as on each road: the server sees the target's name and SSH's encrypted \
     bytes. A published key is shared with strangers, has no operator who answers for it, and changes: \
     podssh names no server and no list. A run has one road: --relay-host, --relay-failover, --direct, \
     --forwarder, -4, -6, and a destination with a road of its own cannot go with it (64).",
    super::notes_outline::OUTLINE,
    "--via https://[USER@]HOST[:PORT] reaches the first hop through a forward proxy over TLS that you run \
     (Caddy's forwardproxy, squid's https_port, h2o), in place of the relay; the port is 443 when none is \
     named. podssh opens TLS to it, through HTTPS_PROXY when one is set, checked for HOST with podssh's trust \
     (--ca-file). It then sends CONNECT HOST:PORT of the first hop inside: HTTP/2's CONNECT when the \
     proxy chooses h2 by ALPN, so that the sessions of one run (podssh each) are streams of one \
     connection, else HTTP/1.1's; a proxy that resets the CONNECT on HTTP/2 gets HTTP/1.1 on a connection \
     of its own, and -v says which carried it. PODSSH_VIA_HTTP=1.1 or 2 offers one version alone. Basic \
     credentials come from --via-auth-file FILE (or PODSSH_VIA_AUTH_FILE), a file of yours that others \
     cannot read: one line, USER:PASSWORD, or the password alone when the URL names USER. A URL that holds \
     a password is refused (64), as argv would show it. A 407 says the schemes that the proxy asks for and \
     whether credentials went (77, as a refusal of the proxy's, 403 too). PODSSH_VIA names the proxy where \
     the command line names no other road; beside PODSSH_RELAY or PODSSH_FORWARDER it is refused (78). \
     A run has one road: --relay-host, --relay-failover, --direct, --forwarder, --shadowsocks, -4, -6, and \
     a destination with a road of its own cannot go with it (64). The host key of SSH protects the \
     session, as on each road.",
    super::notes_vless::SSH_VLESS,
    super::notes_vless::SSH_TROJAN,
    super::notes_hysteria::SSH,
    super::notes_turn::SSH,
    super::notes_devtunnel::SSH,
    "node://NAME with --iroh-ticket TICKET races the two roads to the node: the iroh road starts first, the pair's \
     road 250 ms later, or at once when the iroh road fails. The first far end that speaks carries the session; the \
     other link ends before it sends anything, so it opens nothing at \
     the node's TARGET. Each resume races them again, and -v says which road answered first.",
    "[user@]derp:TICKET[/ROUTE] reaches a node of the DERP road (see podssh node --derp), in each build: the ticket's \
     server first. The rest of the list follows in its order, when the list holds that server. The list is that of \
     --derp-server, PODSSH_DERP_SERVER or Tailscale's fleets (tailcat's, then the main fleet unless \
     PODSSH_DERP_MAIN=no). On that list a node whose home went away calls the next server home. This client's key on \
     the servers is new for each run; the end-to-end channel runs to the node's key that the ticket names. The node \
     lets this client's key (see --client-key) in by its allowlist, so --no-e2e is refused (64). The host key is \
     recorded under derp: and the node's key, which stays when the ticket changes. -J, -W, -p, -4, -6, HostName and \
     --direct cannot go with it. -v says each server tried or missed, and which carried the session. A node silent for \
     15 s may be offline, and its home server's answer that it is not there says it is: ssh exits 255 with a line that says so.",
    "node://NAME with --derp-ticket TICKET adds the DERP road to the race: the iroh road of --iroh-ticket first, the \
     pair's road 250 ms later, the DERP road 250 ms after that. Each starts at once when the roads before it failed. \
     The DERP road stops when the node does not answer in 15 s, or at once when its home server says it is not there; then the \
     next road starts. The tickets name one node, or the run is refused (64). The ticket is kept under NAME in the \
     cache (derp-NAME.ticket). A later podssh ssh node://NAME that gives none dials it only once the roads before it \
     failed. It dials it as the only road, too, when no pair is stored under NAME: the fallback that podssh takes, \
     which PODSSH_DERP=no turns off. -v says the order of the roads, and which answered first.",
    "node://NAME of a member of the net that the net names by its key races the roads of the member's record of pkarr \
     too. That needs a build with the iroh road, and comes after the roads of its tickets: once each of them failed \
     (at once, with none), the record is asked, and kept 30 s. Then comes the iroh road at its home relay, and the \
     DERP road at its DERP home. Then come its quick tunnel and its OpenTunnel name (where no name is given or kept). \
     Each goes 250 ms after the one before, for each road that no ticket gave; never with --no-e2e, as the end-to-end \
     channel checks the member's key on each (see iroh \
     record in THE RELAY). -v says what the record named, and which road carried the session.",
    "node://NAME also races the transit road of its pair, last, and only once each road before \
     it failed: the magic-wormhole transit relay where the node waits, Least Authority's by default. PODSSH_TRANSIT=no turns it off, a ws:// or wss:// URL there names another \
     relay, and --no-e2e leaves it out, as the relay is a stranger's. A resume tries the session's own roads first, \
     each for 6 s at most. Once none answered for 12 s, the last fallbacks of the pair join, 15 s each at most, the \
     transit relay first. The own roads go on being tried beside them. The next such try comes after 1 min, then after \
     twice as long each time, up to 15 min. One line names the last fallback that the session goes on over. One says \
     that it is back on a road of its own, at a later resume.",
    super::notes_croc::SSH,
    super::notes_zerotier::SSH,
    super::notes_tox::SSH,
    super::notes_ygg::SSH,
    super::notes_hyperdht::SSH,
    super::notes_strelay::SSH,
    super::notes_onion::SSH,
    super::notes_smee::SSH,
    super::notes_pair::SSH_OPENTUNNEL,
    super::notes_pinggy::SSH,
    super::notes_serveo::SSH,
    super::notes_sshj::SSH,
    super::notes_ssh_http::SSH,
    super::notes_localtunnel::SSH,
    super::notes_bore::SSH,
    super::notes_filehost::SSH,
    super::notes_gsr::SSH,
    super::notes_frp::SSH,
    super::notes_pair::SSH_CARRIER,
    super::notes_grant::SSH,
    super::notes_legs::SSH,
    "Host keys are checked against the known_hosts files. On a terminal, podssh asks about an unknown key. With no \
     terminal and no SSH_ASKPASS, it refuses the key and names the remedy: -o StrictHostKeyChecking=accept-new records \
     a new key with no question. A changed key is always refused, and podssh shows both fingerprints. Under accept-new \
     and no, a user known_hosts file that exists and cannot be read makes an unknown key a refusal. A key recorded \
     there is not seen. A key that cannot be recorded (no HOME, UserKnownHostsFile none, a failed write) holds for \
     this connection only, and podssh says so. A host that a @cert-authority line names is asked for a host \
     certificate. The certificate is accepted with no record when that CA signed it for this host and it is valid now. \
     Else it is refused with the check that failed. Each hop of -J checks its own key, under its own name, [HOST]:PORT \
     off port 22; HostKeyAlias names the destination's key alone, with no port, as OpenSSH files it. Where no line for \
     [HOST]:PORT knows the key or names the CA, the lines for HOST alone hold, as in OpenSSH. The settings of host \
     keys and authentication of -o and -i hold for each hop, where OpenSSH's command line holds for the destination \
     only.",
    "Authentication tries the agent and the identity files, then keyboard-interactive and password. \
     Prompts go to the terminal or to SSH_ASKPASS. With -o BatchMode=yes, each prompt is an error. A missing -i \
     file is said before the connection, as OpenSSH warns (-q hides it), and the login goes on with the other keys.",
    "A key file of a security key (ED25519-SK, ECDSA-SK) signs in its device: podssh first looks for a device that it \
     may reach. With none it skips the key, and says why with -v and in the message of a login that fails. When the \
     server takes the key, podssh asks for a touch of the device on stderr, and \
     waits 30 s for it, also with BatchMode; BatchMode forbids only the question of the device's PIN, which \
     a key made with verify-required needs.",
    "-t asks for a pty when there is a local terminal. -tt asks for one also when there is none, so \
     interactive programs work from a host with no pty.",
    "What podssh reads from the terminal: in a session with a pty, the escape character (~, or that of \
     -e; -e none turns it off) at the start of a line, and the key after it: ~. ends the session; ~R asks for a \
     re-key; ~C opens a command line that adds and stops forwards (below); ~# lists the forwards of the session with \
     the connections, bytes and state word of each (below; with -v, the end of a run prints the same lines); ~d leaves the shell to a far \
     end that keeps shells (see --attach) and goes as typed elsewhere; ~Z sends a file by ZMODEM (below); ~? lists the \
     escapes that this session offers, and ~~ sends one ~; another key \
     goes with the ~ before it. Each other byte passes unchanged, as the remote \
     side reads it: Ctrl-C, Ctrl-Z, Ctrl-D, Escape, the sequences of the keys, the mouse and a paste; only \
     a question of ZMODEM, and a transfer, take the keys. A resize of the terminal sends the new size. With \
     no pty, podssh reads no byte: stdin is the command's data, and Ctrl-C is the local terminal's signal \
     to podssh (below). A session through a control master has its escapes at the master.",
    "Ctrl-C in a session with no pty that runs a command or a shell (not -N, -W or -s): the first sends signal INT to \
     the command, as OpenSSH's sshd ends the command and its process group by it. podssh then waits 2 s for the \
     command's end, whose signal or status is the exit code (130 for INT). A second \
     Ctrl-C, or the end of the wait with no end, ends podssh with 130; -v says each step. A server may \
     ignore the request: Dropbear signals only the process that it started. --no-signal keeps OpenSSH's \
     way: no request, and Ctrl-C ends podssh at once. A SIGINT that was ignored when podssh started stays \
     ignored. With a pty, Ctrl-C is a byte for the remote pty, as before. Ctrl-C ends a run of -N, also with \
     --persist, as interrupted with 130; no request goes. --no-signal there keeps SIGINT's default, which kills \
     podssh.",
    "ZMODEM, for a server that gives a shell and nothing else: in a session with a pty and a local \
     terminal, podssh watches the output for the start of sz or rz of lrzsz. When sz sends, podssh asks \
     where the files go (Enter takes the directory of the last answer, at first the current one; Ctrl-C \
     refuses and cancels sz). Each file comes to a temporary name beside its own, the CRC of each frame and the length \
     checked. Then a rename gives it its name; a name that the server sends is one component, \
     and a file that exists is replaced only after the answer y. When rz waits, podssh asks which local \
     file to send; ~Z asks first, then types rz on the server. Each wait for the other side has 10 s, and \
     after 4 waits with no answer the transfer ends and the session goes on. Ctrl-C during a transfer \
     stops it, and a file that did not end is removed. A file of 4 GiB or more cannot cross: the \
     positions of ZMODEM have 32 bits. A command that the server sends (sz with a command) never runs \
     here. With no terminal, through a control master, or with PODSSH_ZMODEM set to off, nothing is \
     watched, and the bytes go to stdout as they come. The same watch finds podssh tx at the far end, which \
     carries a file where tmux or another terminal between breaks ZMODEM (see podssh tx).",
    "--sudo runs the command as root with sudo -S, with no pty, and --su with su -c, in a pty: the password \
     is asked here, on the terminal or through SSH_ASKPASS, never taken from the command line. podssh \
     answers one prompt, holds its input until the command starts, and asks nothing when sudo asks \
     nothing; a second prompt, a wrong password, ends the input. A password that cannot be given (a \
     question cancelled, an SSH_ASKPASS that exits non-zero, BatchMode or nothing to ask on) is never \
     sent: podssh says why and ends the command's input, for su also its line on the pty. That takes the pty's kill \
     and end-of-file keys, Ctrl-U and Ctrl-D by default. So sudo or su refuses with its own words and status. A \
     command that neither starts nor ends within 30 s ends podssh with 255. The \
     remote shell must read POSIX quoting.",
    "--snippet NAME runs the command NAME of the settings file (see FILES): after a line [snippets], each \
     line is NAME COMMAND. The placeholders of a command get these values: {{host}} the host that podssh \
     connects to, after HostName; {{user}} the user; {{port}} the port; {{1}} to {{9}} the words after the \
     host, which must be as many as the highest of them. Each value goes in quoted for a POSIX shell, as one \
     word that runs nothing. Thus a placeholder must not be inside the command's own quotes: the file \
     refuses that, and an unknown placeholder, with exit 78. \\{{ gives {{ as text. podssh shows the whole \
     command, with its values, and asks on the terminal or through SSH_ASKPASS: only y or yes runs it. \
     --yes runs it with no question, and shows it on stderr (not with -q). podssh exits 64 before anything connects \
     for each other answer, and for a name that the file does not have. It exits 64 too when nobody can answer, or \
     when BatchMode is on and --yes is not given. A word that no placeholder takes, and -N, -s, -W or -O, with \
     --snippet are refused (exit 64).",
    "With no destination, and stdin and stdout both terminals, podssh lists the literal Host names of ssh_config, each \
     with a number. Beside each name are the user, host, port and jump that it resolves (see --list-hosts). They are \
     those of -F, or of ~/.ssh/config and the system's file, with their Include lines. podssh logs in to the one \
     picked, as if it were typed. A number picks; other text narrows the list to the names whose line holds it; an \
     empty line or the end of input picks none (exit 64). The first word after the flags is the destination, as in \
     OpenSSH. So the command of several hosts comes by -o RemoteCommand=COMMAND or --snippet NAME. Then several \
     numbers (1 3, or 1,3) run it on each host picked, as podssh each runs it; with neither, one host is picked. A \
     pattern, a negated name, a name of many hosts (a comma, a brace, a leading @) and a name of known_hosts are \
     never listed. In each other case, and with no name to list, a missing destination is a usage error (exit 64).",
    "--record FILE keeps what the session showed, with its timing, as asciicast v2, for podssh play: never \
     what was typed, and never the command line. The file is closed to others and never written over (exit \
     73, before anything connects); the output can hold a secret that a program printed.",
    "--expect TEXT --send KEYS are given once or more, in this order. Each pair is a rule of a session with a pty (-t \
     on a terminal, -tt with none): each rule waits for TEXT in the output, as it is written, then sends KEYS, \
     where \\r, \\n, \\t, \\\\ and \\xNN are read. The next rule reads only what came after the match, and \
     the last 64 KiB at most. Until the last rule sent its keys, podssh holds its own input. A rule waits \
     the time of --expect-timeout (30 s); when it sees no match, the session ends with 255 and the message \
     names the rule. Each process of this host can read the command line: a password comes through \
     SSH_ASKPASS, never in KEYS. -T, -N, -W, -s, --sudo, --su and --persist cannot go with the rules (64), \
     and a session with no pty runs nothing (255).",
    "LocalCommand runs a command here after the login and before the session, only with \
     PermitLocalCommand=yes, as OpenSSH runs it: SHELL -c COMMAND, else /bin/sh -c COMMAND, else exit 78 \
     before anything connects. It takes the % tokens, and %T, which is NONE. podssh waits for its end, and \
     its exit status changes nothing; its input is none, and with -W its output goes to stderr. It runs \
     once, after the first login of --persist; podssh each, podssh containers, podssh cp and the other \
     commands run none, as OpenSSH's scp runs none.",
    "--persist runs the shell in tmux on the server, as tmux new-session -A -s NAME with a pty. NAME is podssh, or the \
     one of --persist-name. podssh looks for tmux after the login and refuses without \
     it (exit 255): a new shell after a lost link would look like the old one. The refusal names the \
     command that would install it, from the first package manager on the server's PATH, as podssh job \
     does; podssh runs none. When the link is lost \
     (no exit status; through the relay, a broken link or a close for its limits or its link to the server), podssh \
     connects again. It tries 10 times at most in 5 minutes, and attaches the same session; one \
     that is gone is not started again. A connection that lasted less than 30 s starts no new count. \
     An exit status, a detach, ~., a refused host key or login, and Ctrl-C during the wait end the \
     run. The logins after the first ask nothing (as BatchMode=yes); a key that a passphrase opened \
     and a password that the server took are kept for the run. Keys typed meanwhile go to the \
     session after the attach. With a command, -W, -s, -T, node:// or iroh:, --persist is refused \
     (exit 64). --persist-forever lifts the limit, for a tunnel that must not end: podssh connects \
     again for as long as it takes, about 30 s apart at most, and a first connection that failed is a loss \
     too; it says each of the first 10 attempts, then one in 10. A refused host key or login still \
     ends the run. Without --persist it is refused (exit 64).",
    "--upgrade logs in as each run does, then asks the server for podssh --version. When a podssh answers, it runs a \
     temporary podssh node there in the same SSH session. The node takes this client's key (client.key in the cache, \
     or --client-key): a node in front of the sshd of that session, with a pair \
     that no file keeps. The node's one line, the pair's connect token and the node's key, comes back in \
     the SSH channel, encrypted, and is on no argv. podssh then logs in again through that node, with the resumable \
     layer and the end-to-end channel. The host key is the same, so known_hosts needs no change; the first connection \
     closes once that login is done. The session then resumes after a lost \
     link, as one to a node does. When no podssh answers, it starts no node, it offers no layer, or the second login \
     fails, one note says so. The session then stays on the first connection. podssh never \
     copies itself to the server: install it there, on the PATH of a command that sshd runs. The node ends \
     with its last session, or 10 minutes after its start with none. --upgrade with node://, iroh:, \
     cf://, --persist, a remote forward or -O is refused (exit 64); ControlPath has no effect with it.",
    "-L [BIND:]PORT:HOST:HOSTPORT listens here, and each connection that it takes goes on from the \
     server; HOST:HOSTPORT may be a socket path on the server, and the listening side a socket path here \
     (mode 0600). -D [BIND:]PORT, or a socket path, is a SOCKS4, SOCKS4a and SOCKS5 proxy, CONNECT only \
     and no authentication; podssh answers a SOCKS client once the server opened its channel. A port with \
     no address listens on 127.0.0.1 and ::1, or with -g (GatewayPorts) on each address; localhost is \
     loopback, and an empty address or * each address, as in OpenSSH. Each listener is made before \
     anything connects: one that cannot be made ends the run (exit 255), with the system's words and \
     -W HOST:PORT, which needs none; PODSSH_LISTEN set to no turns listening off (exit 78). \
     ClearAllForwardings yes drops each forward, and -W implies it, as in OpenSSH. -W /PATH reaches a \
     Unix socket on the server, as OpenSSH's -W does.",
];
