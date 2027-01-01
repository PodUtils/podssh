//! The notes of `podssh pipe` (T-174 to T-177, T-181, T-168), of its proxy
//! `http-listen:` (T-367) and of its WebSockets (T-368), apart from the
//! others so that each file stays short.

pub const PIPE: &[&str] = &[
    "podssh pipe A B joins two byte streams, as socat does, with no listener unless one side asks for one: what A \
     gives goes to B, and what B gives goes to A. Each address is KIND:REST: - or stdio (stdin and stdout), fd:N (a \
     descriptor that podssh inherited, 3 or more, on Unix), or exec:CMD (a program). relay:HOST:PORT is TCP through \
     the relay on the contract's road, whose half-close is the relay's Close (see below). tcp:HOST:PORT is TCP from \
     this host, through HTTPS_PROXY when it is set. \
     ssh:[USER@]HOP[,HOP...],HOST:PORT is TCP that the last SSH hop opens, as -W asks. node:NAME is the TARGET of the \
     node of a pair, and udp:node:NAME is UDP through a node; see below. The others are iroh:TICKET (the TARGET of a \
     node of the iroh road), unix-connect:PATH (a local socket; @NAME in Linux's abstract namespace; on Windows a Unix \
     socket or a named pipe, \\\\.\\pipe\\NAME), or serial:PATH[,BAUD] (a serial line, on Unix). Both are checked \
     before anything starts, and stdio on both sides is refused.",
    "unix-listen:PATH (by the names of unix-connect:) and tcp-listen:[ADDR:]PORT (on 127.0.0.1, or on \
     ADDR, an address of this host; port 0 asks for a free one) listen, one side at most. The bind is \
     the probe: a host that refuses it gives 77, and the line names the error. Any other fault of the bind, \
     as an ADDR that is not this host's, gives 69. A Unix socket is made \
     mode 0600 and takes only this user's programs: a client of another user is closed. A TCP port \
     takes each user of this host, and other hosts too when ADDR is not loopback; podssh says which. \
     The first client is joined to a new instance of the other side, then the listener closes and its \
     file goes; --keep-listening takes each client in turn, 8 at once, until SIGINT or SIGTERM, after \
     which the file goes too. A path that is a file and not a socket is kept (64), and a socket that \
     answers is another program's (69). PODSSH_LISTEN set to no turns listening off (78).",
    "--via https://[USER@]HOST[:PORT] carries tcp:HOST:PORT and the first hop of ssh: through a forward \
     proxy over TLS, as podssh ssh --via does (see its notes), with the credentials of --via-auth-file; \
     tcp: takes the flag alone, as PODSSH_VIA names a road in place of the relay.",
    "--detach sends a listening pipe into the background once it listens, as podssh ssh -f does (see its \
     notes): this program again, its log detached/pipe-PID.log in the cache; its other side may not be \
     stdio (64), as the background has neither stdin nor stdout. --detach-name NAME names it, and a second \
     start of a name that runs refuses (75); see podssh detached.",
    "http-listen:[ADDR:]PORT, as tcp-listen: takes it, or http-listen:PATH, a socket by the names of \
     unix-listen:, is an HTTP CONNECT proxy, for a program that knows only HTTPS_PROXY: set it to \
     http://127.0.0.1:PORT. Each CONNECT HOST:PORT opens the other side with that target, which the other \
     side names as %h:%p: relay:%h:%p, tcp:%h:%p or ssh:[USER@]HOP[,HOP...],%h:%p. A side with no %h and no \
     %p is read with its target, and podssh says the reading before it listens: ssh:HOPS alone takes \
     ,%h:%p at its end, each of its words a hop, and relay and tcp take :%h:%p. Another kind, as exec:, \
     stdio or node:, is refused (64): each CONNECT names its own target, which it does not take. A client \
     on a socket of http-listen:PATH needs one that speaks to a proxy there; curl's --unix-socket goes past \
     its --proxy. Each request is a road \
     of its own, 32 at once, until SIGINT or SIGTERM; podssh's line names the value of HTTPS_PROXY. The \
     client hears 200 once its road is open, so that it learns whether its target was reached; 403 when \
     a policy refuses the target, with its words (the relay's, an upstream proxy's, or an SSH server's \
     administratively prohibited); 502 with the reason of a dial that failed; 504 for one past its limit.",
    "A proxy takes CONNECT alone, in HTTP/1.1 or HTTP/1.0, as many clients send it. Another method gets 405, \
     another version of HTTP (HTTP/2) 505, and a request line with no version 400. A head over 16 KiB gets 431. \
     Nothing is dialed for them. With --proxy-auth-file FILE, a \
     private file of lines USER:PASSWORD, each client gives one of them in Proxy-Authorization (Basic), \
     which podssh checks first, in constant time: a request with none, or with a wrong one, gets 407 and a \
     challenge, and nothing is dialed. A port on an ADDR that is not loopback needs the file (64): other \
     hosts reach it, and each request spends this host's road. The bytes that a client sends after its \
     CONNECT, before the 200, go to the road once it is open.",
    "ws://HOST[:PORT]/PATH and wss://HOST[:PORT]/PATH are a WebSocket by the URL that a user copies, \
     reached through HTTPS_PROXY when it is set: wss: checks the certificate for HOST with the trust of \
     --ca-file, and ws: is in the clear, as tcp: is. No token goes on them, but for --access-host; the path \
     and its query are the user's, and podssh's lines show the URL without its query. Bytes go out in binary frames, and text and \
     binary frames come in as bytes. At the end of this side's input podssh sends a Close, and what the \
     other end sends before its own Close still comes; the other end's Close ends the pipe, and a code other \
     than 1000 is on stderr with its reason (69). A refused upgrade gives its status: 77 for 401 and 403, \
     else 69.",
    "--access-host HOST, repeatable, or AccessHost in the settings, names a host for the credentials of \
     Cloudflare Access. A ws: or wss: side to HOST then sends them in the headers that cloudflared sends. \
     Those are the service token of PODSSH_CF_ACCESS_CLIENT_ID and PODSSH_CF_ACCESS_CLIENT_SECRET, or of their \
     files, and the token of PODSSH_CF_ACCESS_TOKEN. No other host gets them. ws: takes them to this host's \
     loopback alone (64 else), and a flag that names no side is refused (64). With no credential set, the \
     run is refused (78). A refusal of Access (401 or 403) gives 77 and names the variables; a value that the \
     far end quotes is not shown.",
    "ws-listen:[ADDR:]PORT or ws-listen:PATH is a WebSocket server, by the rules of tcp-listen: and unix-listen:, \
     whose clients are joined to the other side as given. A client's upgrade is checked as RFC 6455 asks (GET, \
     Upgrade, Connection, version 13, a key of 16 bytes). A bad one is refused with its status (405, 400, 426); a \
     request with an Origin is a browser's, and is refused (403), so that no page that the user opens reaches the \
     other side. The other side opens before the client hears 101, and 502 when it does not. podssh's frames are a \
     server's, unmasked, and a client's unmasked frame closes the session with 1002. One client by default, the first \
     whose upgrade is good; --keep-listening takes each in turn.",
    "--cover DIR gives ws-listen: a page for a visit. A GET or HEAD that asks for no upgrade, as a browser's, gets the \
     file of DIR that its path names, typed by its name. It gets index.html for / and for a directory, which is never \
     listed; 404 when there is none. A path with .., a name that starts with a dot (.git, .env), or an escape that \
     hides a separator gets 404. So does a link whose file is out of DIR, a file over 1 MiB, or one that is not a \
     regular file. Another method gets 405, and a request of HTTP/1.1 with no Host 400. A page is no session: the \
     connection closes after it, and the other side opens for an upgrade alone, with the refusals above. DIR must be a \
     directory, and the flag is for ws-listen: alone (64).",
    "--raw-upgrade lets ws-listen: answer an upgrade with no Sec-WebSocket-Key, the request of a client of WebTunnel's \
     shape, as podssh's own: GET with a Host, Upgrade: websocket and Connection: Upgrade, and no key or version. It \
     hears 101 with those two headers and no Sec-WebSocket-Accept, and then its bytes go both ways as tcp-listen: \
     carries them, the ones it sent after its request first: no frames, so no close code and no Ping, and no idle \
     bound; TCP alone finds a path that died. A request with a key is framed as above, its version and its key checked \
     (a key that is not 16 bytes 400). An Origin is 403 with or without a key, so no page reaches the other side. \
     Without the flag a request with no key gets 426. What it admits: each program that sends such a GET reaches the \
     other side, as at tcp-listen:, which has no check at all; ws-listen: has no authentication either way. There is \
     no TLS on ws-listen:: a client of https:// needs a front that ends TLS before it. The flag is for ws-listen: \
     alone (64).",
    "The hops of ssh: log in as podssh ssh logs in: through the relay, or with --direct, with -i and \
     -o; an -o of a session (RequestTTY, RemoteCommand) is refused. node: takes the pair stored under \
     NAME, or the one of --pair-file. iroh: takes this client's key of --iroh-key, and the relays of \
     --iroh-relay after the ticket's.",
    "With --carrier ADDR, node:NAME and udp:node:NAME take the node at the other end of a stream that exists already. \
     That road has no relay and no pair, as with podssh operator --carrier (see its notes): exec:CMD, a program that \
     podssh starts with no shell, or fd:N (Unix); NAME is the label under which the node's key is pinned. stdio is \
     refused (64), as the pipe's own stdin and stdout are a side or none. --pair-file is refused too, and so is a pipe \
     with no node side and no --exit. Each node side, and each client of a listening side, is a session of its own on \
     the one stream, which ends with the pipe: the node hears a Close, and the program of exec: ends. The other side \
     keeps its road. podssh pipe tcp-listen:2222 node:box --carrier 'exec:ssh -T sandbox podssh node --carrier stdio \
     box 127.0.0.1:22' --keep-listening gives a port here for the node's sshd.",
    "exec:CMD starts the program with no shell: its words split at blanks, with single and double \
     quotes, and no variables, globs or escapes; exec:sh -c 'CMD' names a shell. The program gets one \
     end of a socketpair as its stdin and stdout, or two pipes where a socketpair is refused and on \
     Windows. Its stderr is podssh's. In a pipe that does not listen, SIGINT, SIGTERM and SIGHUP end the pipe: the \
     program gets the same signal, and 10 s to exit. A program still there then is killed (SIGKILL). podssh says so \
     in one line and exits 128 + N: 130, 143 or 129. On Windows, Ctrl-C and Ctrl-Break reach the program from the \
     console; podssh ends it after 10 s, and exits 130.",
    "udp:node:NAME carries UDP through the node of the pair under NAME, whose TARGET is udp:HOST:PORT \
     (see podssh node): the relay carries TCP only, and this host sends no UDP. Each datagram is its \
     length in two bytes, big-endian, then its bytes, 65,507 at most; the other side gives and takes \
     that framing on stdin and stdout, a descriptor or a socket. A program of exec: beside it gets one \
     end of a Unix datagram socketpair as its stdin and stdout on Unix, which needs no bind: each \
     send is one datagram at the target, each receive one answer; where that is refused, and on \
     Windows, its stdin and stdout carry the framing. The node's session has no half-close: after the \
     end of this side's input it waits for answers until none came for 5 s. A datagram socket has no \
     end of input either: when the other side ends, the program gets 10 s to exit, then SIGTERM. A \
     length over 65,507 in the stream exits 65; a longer datagram of the program is counted and \
     dropped. Over the relay, datagrams wait for each other: a lost segment delays each later one.",
    "When one side's input ends, the other side gets the end of its input. The other direction goes on, so that a \
     reply still comes back: tcp:, ssh: and unix-connect: pass it on as a half-close. A relay: side sends the \
     relay's Close, its one half-close: the target gets the end of its input from podssh's relay role. Its \
     bytes still come until it closes, or until it is quiet for 15 s. A named pipe's bytes come until it closes, \
     as its listening side closes it at its end of input; node: and iroh: end their session. With a node: side, \
     SIGHUP, SIGTERM and SIGINT end the node's session as an end of input does, so that the node keeps nothing of it. The \
     road's status is then 0 when the node took the session (see podssh operator). --no-resume ends the session of \
     each node:, udp:node: and iroh: side with its link, as podssh operator --no-resume does, and a pipe with none of \
     them refuses it (64). The pipe ends when both have ended, or when a side's reader is gone. It also ends when a \
     program has exited and its output has ended, or when a road has ended. podssh waits for each program, as a shell \
     does.",
    "A road that failed gives the exit status, as podssh proxy gives it: 69 for a road out of reach, and 77 for a \
     refusal (of the relay, a proxy, a host key or a login). It is 78 for a setting that cannot be used. A read of a \
     side that failed (a socket that was reset) is no end of its input: one line names the side and the bytes \
     carried before it, and the status is 69. Once a byte of stdin or stdout moved, each such \
     failure is 74. Its line then names the cause (see --hold-stdin in the notes of podssh operator). Else the \
     status is the program's (B's when both are programs), or 128 + N for a signal. It is 127 for a program that is \
     not found and 126 for one that cannot run; with neither, 0. 65 for a stream of udp: that is not its framing.",
    "serial:PATH[,BAUD] opens a serial device of this host, such as /dev/ttyUSB0, at BAUD (115200 when none is \
     given). The line has 8 data bits, no parity, 1 stop bit and no flow control, in raw mode. A PATH with a comma \
     takes a BAUD after it. BAUD is one of the rates that Linux has a code for: 1200, 1800, 2400, 4800, 9600, 19200, 38400, 57600, \
     115200, 230400, 460800, 500000, 576000, 921600, 1000000, 1152000, 1500000, 2000000, 2500000, 3000000, 3500000 \
     or 4000000. Another rate is refused (64). The path must be a character device that is a terminal (else 64), \
     and one that this user may open: a refusal is 77 and says whose the device is, as podssh assumes no group; another failure is 69. \
     podssh holds the line alone while the pipe runs, and puts its settings back at the end. It does so at SIGINT and \
     SIGTERM too, which then exit 130 and 143. The line has no end: the end of the other side's input leaves it open. \
     The pipe ends when the other side ends it, at a signal, or when the device fails (69). On Windows, serial: is \
     refused (64).",
    "--ConnectTimeout SECONDS bounds the open of a node: or relay: side as podssh operator and podssh proxy \
     bound theirs, the other side's open with it, and never the bytes after it; past it one line names the \
     step that waited, and the exit is 69. Each hop of an ssh: side takes it as its own ConnectTimeout too \
     (the SSH handshake, and each answer while logging in), and alone where no side is node: or relay:. A \
     listening side refuses it (64), as each client opens a road long after the start, and so does a pipe \
     with no node:, relay: or ssh: side. --timeout DURATION is another name of it, a duration (30s, 2m, 1h) \
     rounded up to whole seconds, with the same refusals, and each ssh: hop's ConnectTimeout too; \
     --ConnectTimeout wins when both are given. PODSSH_TIMEOUT gives the bound of a node: or relay: side its \
     default where no side listens; it refuses no pipe, as it bounds whole runs of other commands, and is no \
     hop's ConnectTimeout.",
    "--exit NAME starts relay:HOST:PORT, and each relay:%h:%p of http-listen:, at NAME in place of the relay. NAME is \
     a node of your net that lends its egress (see podssh node --exit and podssh exit). It is reached over the pair \
     kept under NAME: the node resolves HOST and dials it from its own host. A pipe with --exit and no relay: address \
     is refused (64). With --carrier ADDR, the exit is the node at the other end of that stream, with no pair (podssh \
     node NAME --exit --carrier stdio). Each relay: session is then a session of the one stream; a node: side beside \
     it is refused (64), as one node is at the other end of a stream. With --exit cf://HOST, the exit is the node \
     behind that quick tunnel, each relay: session a WebSocket of the tunnel (see podssh exit); --pair-file and \
     --carrier are refused with it (64).",
    // A grant used once for a node: side (T-226).
    super::notes_grant::PIPE,
];
