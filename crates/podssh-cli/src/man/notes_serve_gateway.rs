//! The note of `podssh serve --gateway` (T-836): the route table, the login
//! upstream by a certificate of the route's CA, and what is carried; and
//! the routes of the net's signed document, `--gateway net:NAME` (T-902);
//! and the logins that an approval service decides, `--gateway approve:URL`
//! (T-1087).

pub const GATEWAY_NET: &str = "--gateway net:NAME takes the routes of the gateway NAME from the net's signed \
     document that this host holds (see podssh net). Its owner signs them with podssh net gateway set NAME FILE. \
     FILE holds the blocks of a route file, but each ca-key is the CA's public key, TYPE BASE64. The CA's private key \
     never leaves the gateway's host: name it with --gateway-ca FILE, repeated for each CA. A route whose CA is none \
     of them is refused, with one line; the other routes are taken. With --net-url URL and --net-owner KEY, serve \
     fetches the document as podssh node does. It fetches nothing at the start while the copy from URL is younger \
     than --net-ttl. So a ProxyCommand's serve sends one GET each TTL, however many clients come. A fetch or a \
     document that fails, a bad signature among them, keeps the routes in force, with one line. A newer serial that \
     reads takes their place at the next look, each 5 s, or at SIGHUP. So does a section that the owner removed: \
     nobody passes by it then. A section that this podssh does not read lets nobody in by it either. A document past \
     its end, or a copy past --net-stale, refuses each login until a newer one comes. These refuse the start: no \
     --gateway-ca (64), or a --gateway-ca, --net-url, --net-owner, --net-ttl or --net-stale with no net:NAME (64). \
     So do no document, no route taken, or a document past its end (78). A file whose name begins with net: is \
     given as ./net:NAME.";

pub const GATEWAY: &str = "--gateway FILE makes serve a gateway in front of private hosts. The login name picks a \
     route of FILE, a block that starts with route PATTERN (* and ?, case-sensitive) and gives on its own lines: \
     upstream HOST:PORT (22 with no port; [IPv6]:PORT), host-key TYPE BASE64, the upstream's key, which serve pins; \
     principal NAME, the user that serve logs in as there; ca-key FILE, a private key with no passphrase, mode \
     0600, beside FILE when its path is relative; one key TYPE BASE64 line for each key that may take the route; \
     and source-address LIST where the upstream must see the gateway's address. The first route whose pattern \
     matches decides; a key that it does not list is refused, and no later route is tried. A name that no route \
     matches is refused: nothing maps to none. A route with no upstream, host-key, principal, ca-key or key line refuses the start (78). One line names the \
     route and the missing part. A file that cannot be read refuses it too (78). A key that is only offered never causes a dial. After the client \
     signs with a key of the route, serve makes a fresh key and a user certificate of it by the route's CA. The \
     certificate names the principal alone and is valid from 60 s before now to 30 s after. It permits a pty \
     and port forwarding, nothing else. serve logs in at the upstream with it within 20 s. Its key id is \
     podssh-gateway route=PATTERN user=NAME key=SHA256:..., which the upstream's log names. The upstream must \
     trust the CA: TrustedUserCAKeys of a stock sshd, with the principal allowed for that user. An upstream whose \
     host key is not the pinned one, or that refuses the certificate, refuses the login, and serve's stderr says \
     why. Then each session is carried to the upstream, which answers it: pty, shell, exec, subsystem, env, window \
     changes, signals and the exit status. So is each forward of -L, -D and -W. Each -R is asked of the upstream \
     with the same address and port, and its answer is the client's: the port that it bound for -R 0, or its \
     refusal. Each connection that comes on that port at the upstream is carried back to the client. If the upstream's connection is lost before the session ends, the client gets one line on stderr that says so. A \
     connection holds 8 forwards of -R at most. --accept-env and --no-forwarding hold at the gateway first. X11 \
     and agent forwarding are refused. When the upstream's connection ends, so does \
     the client's. SIGHUP reads FILE again; a file that does not read keeps the routes before. No private key of a \
     user reaches the gateway; a copy of a route's CA key mints logins for that route's principal until the \
     upstream stops trusting it. These refuse the start (78), with the file and its line: a FILE that others may write, that does not \
     read, or that holds no route, and a ca-key that others may read. --gateway with a flag of \
     serve's own sessions is a usage error (64). Those flags: --authorized-key, --authorized-keys, --shell, --pty, \
     --motd, --shell-integration, --share, --keep-lease, --totp, --publish-remote, --remote-listen, \
     --revoke-ends-sessions, --allow-vsock.";

pub const GATEWAY_APPROVE: &str =
    "--gateway approve:URL asks the approval service at URL for each login, in place of routes. URL is https://, \
     or http:// to a loopback address. Each call sends the token of --gateway-token FILE as Authorization: \
     Bearer. FILE is this user's, mode 0600, and its text is trimmed; the token is never printed. After the \
     client signs with a key, serve sends POST URL/login. It names the target, the login name, the lane, the key, \
     and the client's address and version. The target is the login name when it reads eph-NAME, keep-NAME, \
     shared-NAME or shared-keep-NAME (a-z, 0-9 and -, 1 to 40 after the prefix), else null. granted names the machine: its upstream IP:PORT, its pinned host key and the \
     principal. The upstream must be in a network of --gateway-upstream-net NET (repeated; 100.64.0.0/10 with \
     none). serve logs in there by a certificate of the one --gateway-ca FILE, as a route does. pending lets the \
     client in with no upstream. Its first shell, exec or subsystem is told on stderr where the operator \
     approves, and waits. It waits --gateway-hold SECS with no pty (30), and --gateway-hold-pty SECS with one \
     (600). serve polls GET URL/wait/REQUEST meanwhile. Once granted, the session runs with its pty and env, and \
     so do the later sessions of the connection. A denial, an expiry, the end of the hold or a service that fails \
     ends the session with its reason and 255. A forward while pending is refused with the URL. That holds for -R \
     too, which OpenSSH asks before its session waits: run it again once approved. denied, unknown, \
     a status other than 200 and an answer that does not read refuse the key. The client may then try its next \
     key; serve asks 8 times at most for a connection. A client with no key gets keyboard-interactive with the \
     URL as its instruction and no prompt. It waits up to --gateway-hold-pty, and its approval is for its \
     connection alone. Under --listen, give a --login-timeout longer than that hold. The first line of the stream \
     picks the lane. SSH- is the client itself. PODSSH-VIA v1 TARGET CLIENT-IP TIME NONCE MAC is the service's \
     WebSocket lane. MAC is an HMAC-SHA256 of the line before it, keyed with the trimmed text of \
     --gateway-via-key FILE. TIME is within 120 s of this host's clock, and the line is 256 bytes at most. A \
     serve of --listen takes each NONCE once within 240 s. Its TARGET and CLIENT-IP are the login's. Any other \
     first line, a mac that does not hold, or no line within 10 s closes the connection. --gateway-label WORD \
     starts each line that the client is shown (podssh). The audit log has a serve.gateway.decision line for each \
     answer. These refuse the start (64): no --gateway-token, not one --gateway-ca, and a hold out of 1 to 3600. \
     So do a network or label that does not read, a flag of the net, and these flags with another --gateway. \
     These refuse it too (78): a token or via key that others may read or that is empty. So do a via key of fewer \
     than 32 characters, and a CA that does not read.";
