//! The last notes of `podssh ssh` (`notes_ssh`), apart for the length of
//! that file.

pub(super) const MORE: &[&str] = &[
    "-R [BIND:]PORT:HOST:HOSTPORT asks the server to listen; each connection that it takes reaches \
     HOST:HOSTPORT from this host, as one more outbound connection, through HTTPS_PROXY when it is set, \
     within 20 s. A port of 0 lets the server choose, and podssh prints it. A forward that the server \
     refuses is a warning; with -o ExitOnForwardFailure=yes it ends the run (exit 255). -R takes \
     OpenSSH's other forms too: a socket path on the server (-R SERVERPATH:HOST:HOSTPORT), a socket \
     on this host as the target (-R [BIND:]PORT:LOCALPATH, -R SERVERPATH:LOCALPATH; on Unix), and a SOCKS proxy that \
     the server listens for and podssh serves (-R [BIND:]PORT, or -R SERVERPATH alone). Its targets are dialed from \
     this host, the answer after the dial.",
    "--persist -N keeps the forwards: no tmux runs, and after a loss, the server's own close too, podssh \
     connects again and asks for each -R again; -L and -D keep their listeners. A forward refused after a loss is \
     asked again for 2 minutes, as the server may hold its port for the old connection. Then it is refused as on the \
     first connection (see ExitOnForwardFailure); a port that the server chose may \
     change, and the new one is printed. The logins after the first ask nothing, unless \
     SSH_ASKPASS_REQUIRE is force and SSH_ASKPASS names a program to ask. With no forward, or \
     --persist-name, -N with --persist is refused (exit 64).",
    "-N with -L, -D or -R keeps its forwards through a loss with no flag, as --persist -N does, with no limit of attempts. \
     Each change of a state word is one line on stderr. --no-persist ends the run with its link instead. A first \
     connection that fails is still an error. A shell, a command, -f, a shared connection and node:// are not kept \
     this way; node:// has its own layer.",
    "A kept run reads the host's routing table while it waits to connect again. Where the default route changes, on Linux, it \
     connects at once and says so in one line. Where the table cannot be read, the wait runs out as before.",
    "--allow-open, in a session with a pty, acts on podssh open run in the shell of the host. It forwards a localhost URL and \
     opens URLs and files here. See podssh open.",
    "Each forward has a state word. It follows the counts in ~# and in the lines of -v, and is state in \
     --result-file. bound: the listener is bound, or the remote forward is asked for, and no link carries it yet. \
     waiting: the link was lost, and --persist connects again or asks again for a refused remote forward. up: it \
     serves on the link. refused: the server's policy refused it, as AllowTcpForwarding no does. A refused channel \
     gives the server's reason in parentheses: its code's words, then the server's own text where it sent more. \
     A refused remote forward has none, as SSH sends none. A target that \
     is down fails one connection and leaves the word. -W is one channel: a target that is down leaves bound, \
     with one failed connection, and the run fails as forward. A channel that did not open says its cause: the \
     server's policy refused it, or the server could not connect to the target. sshd's text open failed says \
     nothing more, and is left out. A forward that ~C stopped says closed instead, in \
     --result-file too. With --persist, each change of a word is one line on stderr, NAME: WORD; waiting ends with \
     the loss that names the hop that broke. At the end of a run each word is the last one that the forward had.",
    "~C, in a session with a pty, opens the command line of OpenSSH, ssh>, on the terminal. -L, -D or -R \
     with a spec of the command line adds that forward to the running session: the listeners of -L and -D are made as \
     those of the command line are (the probe, -g, PODSSH_LISTEN). -R asks the server and waits 20 s at most for its \
     answer. -KL, -KD or -KR with [BIND:]PORT, or a socket path for -KL \
     and -KD, stops one: a closed listener takes no new connection, and the connections that it took go \
     on; the server lets the port of -R go, and a channel for that port is refused from then on. help or \
     ? lists the commands; an empty line, Ctrl-C and Ctrl-D do nothing, and a line that starts with ! \
     runs no command (OpenSSH's PermitLocalCommand). After a forward that ~C stopped, ~# says closed. The \
     forwards that ~C adds last as long as the connection, and those that it stops stay stopped: a new \
     connection of --persist asks only for the forwards of the command line that ~C did not stop. A \
     session through a control master has no ~C, as with OpenSSH: the key goes to the server as typed.",
    "--attach NAME DEST joins the shell that the far end keeps as NAME. --attach DEST with no other word lists the \
     shells kept there, one on each line, then exits 0. A far end that keeps shells says \
     so in the resumable layer of node://NAME; a podssh node in front of an SSH server keeps none, and \
     then --attach ends with 255 before a session opens. In a session with a pty there, ~d asks the far end to keep \
     the shell. It prints the name that it keeps it as, and exits 0; elsewhere ~d is sent as \
     typed. The far end gives a shell to one client at a time: --take takes it from the client that has \
     it, whose session ends. A session there counts the shell's output that it got. After a lost link, ~., \
     a signal or ~d, podssh keeps that offset in the cache. The next --attach NAME from this host gives it, \
     and the far end replays what this client missed. With no offset kept, podssh reads the far end's list \
     first. Where the far end's ring no longer holds the offset, it says so and gives the last output. \
     --reset asks for that last output from a clean boundary in any case. The far end refuses an attach from \
     inside the shell itself: it puts PODSSH_SHELL_ID in each shell's environment, and podssh sends that \
     value. A refusal of the far end comes as its \
     words on stderr and its exit status. Another destination, a command, -N, -W, -s, -T or --persist \
     with --attach is refused (exit 64). Against a standard sshd, --persist keeps the shell in tmux.",
    "A first relay host may offer the resumable layer in its /relays.json, as podssh relay serve does. podssh reads \
     that offer at each run with PODSSH_RELAY_LAYER=yes, and keeps it for a day when it is unset (see ENVIRONMENT). \
     Where it is offered, podssh ssh carries the session to a standard sshd in the resumable layer at the relay: the \
     relay keeps its connection to the server while this host's link is lost. A new link resumes the session where it \
     was, for as long as the relay keeps it, 10 minutes by default. The new link goes to the same relay, or to the \
     process that its /relays.json names as forward.host; one line tells of each loss and \
     each resume. -v names the road of the first link: the upgrade of HTTP/1.1, HTTP/2, QUIC, cleartext, or the \
     HTTP road and its form where the way refuses the upgrade. It names each later link whose road differs. SSH's keepalives are off unless \
     ServerAliveInterval is given, as the layer's heartbeat finds a dead \
     link. -4 and -6 hold for each link. A host that offers none takes the contract's road, as podssh proxy does, with \
     one line under PODSSH_RELAY_LAYER=yes alone. So does a host that has no room for a new resumable session, with \
     one line. So does a host whose first link fails for a reason that another host may not share; so does \
     --no-resume. The \
     copies, run, each and job log in the same way.",
    "-A forwards the agent, off by default as in OpenSSH; -a turns it off, and the last of the two wins, \
     over the keyword ForwardAgent. podssh asks for it on the session, never on a jump host. It joins each agent \
     channel that the server opens to the agent that podssh logs in with (IdentityAgent, else SSH_AUTH_SOCK); \
     ForwardAgent with a path or $NAME names another agent. While the session lasts, the \
     server, and root on it, can use each key of the agent, though it cannot read one. podssh binds the agent to the \
     server's host key first, as OpenSSH does (session-bind@openssh.com). So an OpenSSH agent keeps from the server \
     each key that ssh-add limits to other hosts; an agent that refuses the bind \
     serves unbound. An agent channel that a server opens with no -A is refused, with a warning.",
    "-X and -Y forward X11 to the display of DISPLAY; -x turns it off, and the last of the three wins. The \
     server is given a spoofed cookie, and podssh puts the real one in each X11 channel's first packet. -Y \
     uses the cookie of XAUTHORITY or ~/.Xauthority, and gives the server's X clients full access; -X an \
     untrusted cookie that xauth makes, for ForwardX11Timeout, and with no xauth it is refused. With no \
     DISPLAY, no X server that answers, or no cookie that it takes, the run ends with 255 before anything \
     connects.",
    "-M with -S PATH (or ControlMaster and ControlPath) makes this run the control master, on Unix: other \
     runs with -S PATH go through its one connection, as with OpenSSH, whose ssh -O check and clients \
     work with it; a second -M asks before each request. -O check, forward, cancel, exit and stop speak to the \
     master. With no master there, a run connects alone, and ControlMaster auto makes it the master. \
     The socket is made mode 0600 before anything connects, and goes with the master. ControlPersist keeps \
     a -N master with no client for that long; podssh does not go to the background. On Windows, -M, -S \
     and -O are refused (exit 64).",
    "-P on ssh is the Tag of OpenSSH, which Match tagged reads, not a port; a tag that is a number gets \
     a note on stderr, which says that the port is unchanged, and it goes on; it is no refusal, as OpenSSH takes it too. On scp and sftp, -P is the port. Use -p for the port of ssh.",
    "-G prints the settings in effect, as ssh -G does: a line of keyword and value for each keyword of \
     OpenSSH that podssh applies, defaults included, then exits 0 with nothing opened. The defaults \
     that differ from OpenSSH's do on purpose: ServerAliveInterval and ConnectTimeout are 60, and no \
     identity file of a security key is tried; each list of algorithms is what podssh will offer, its own \
     unless a keyword gave one. podssh's own settings, such as the relay hosts, print no line, as OpenSSH \
     knows no keyword for them. Each keyword that podssh accepts with a note has its line too, in OpenSSH's place. \
     XAuthLocation prints xauth, which podssh finds in PATH.",
    "Ciphers, MACs, KexAlgorithms, HostKeyAlgorithms, PubkeyAcceptedAlgorithms and CASignatureAlgorithms \
     filter what podssh offers, as OpenSSH reads them: a list replaces podssh's own, one that starts with + \
     adds to it, with - takes from it, and with ^ puts its names first. A name that podssh does not speak \
     is left out, and -v says so; a list that leaves nothing is refused before anything connects (exit 64, \
     or 78 for a line of a file). The host key algorithms that known_hosts records for the host go first \
     within the list. RequiredRSASize is the least RSA key: a smaller key of the user is not offered. A smaller host \
     key, or key of the CA of a host certificate, ends the connection (exit 255). The other keywords of a restriction, \
     which podssh does not apply, such as VerifyHostKeyDNS and BindAddress, get one note when you give them. They get \
     none for the system's ssh_config and none with -q; the keywords that \
     change nothing get a note at -v that names their place.",
    "Paths in -i and in the IdentityFile, CertificateFile, UserKnownHostsFile, GlobalKnownHostsFile, IdentityAgent \
     and ForwardAgent keywords take the tokens of OpenSSH: %% %C %d %h %i %j %k %L %l %n %p %r %u, with \
     OpenSSH's values. %u is the local user and %r the remote one. An unknown token is refused: exit 64 for -o, \
     and 78 with FILE:LINE for a line of a file. \
     ${NAME} in them is the variable NAME, which must be set (exit 64); a whole $NAME as IdentityAgent or \
     ForwardAgent is the variable that holds the path, and no agent when it is not set. -E FILE is opened \
     as typed. A private key file that others can read is used after a warning, where OpenSSH refuses it: on some \
     hosts chmod changes nothing. A public key or a certificate named by -i is said as one, with the private key's \
     name.",
    "podssh ssh offers a user certificate before the key that it holds, as OpenSSH does. It goes in its own \
     algorithm, such as ssh-ed25519-cert-v01@openssh.com, signed by that key; the plain key goes after it. The \
     certificates are those of CertificateFile, which is repeatable. Each goes with the key file or agent key whose \
     key it holds. With no CertificateFile, KEY-cert.pub beside each key file KEY is read, as OpenSSH reads it. The \
     agent's certificates go before its plain keys; with IdentitiesOnly, only those of the key of a key file. A \
     certificate that is not valid now, or a host's, is said in one line with its ID and serial, and not offered. \
     Its start may be 60 s ahead of this host's clock; its end is strict. One of CertificateFile whose key no key \
     here holds is said when the keys run out. PubkeyAcceptedAlgorithms holds a certificate by its own name, as \
     OpenSSH does: a list that names ssh-ed25519 alone keeps its certificate back. A certificate of a key file \
     of a security key or a TPM is signed in that device, as the key is.",
    "A repeated value follows OpenSSH: the first -p and -l, the last -e, -E and -F, and the first value \
     of each -o keyword. A second -J or -W is refused, and so is a second --relay-host, --relay-addr or \
     --ca-file: give several hops, hosts or addresses as one comma list. A value in double quotes loses them, as \
     OpenSSH splits a line: Port \"2201\" is port 2201.",
    "ConnectTimeout bounds the SSH handshake and each answer of the server while podssh logs in. The time \
     that a question waits for its answer does not count, the question of a new host key included, which \
     runs inside the handshake: it has its own bound, 60 s when stdin, stdout and stderr are all redirected, \
     on a console of Windows too. A handshake that does not finish names what came: no byte, a line of \
     another service, or the server's version line and the last message of the key exchange each way; \
     through a node, also the bytes that its resumable layer and its end-to-end channel carried each way. \
     10 s in (through a node, 10 s after its layer opened), a handshake that has not finished says where it is. It \
     says so once, and waits on; a question that nobody can see says that it waits, and its remedy. \
     ConnectTimeout also bounds the wait for the node on derp:TICKET, on the DERP road of node://NAME, and on a \
     DNS carrier. The road's own limit holds when it is the shorter, 15 s for the DERP road and 20 s for the \
     carrier. The line past the bound says which of the two ended the wait. The exit stays 255.",
    "The version line that podssh sends is SSH-2.0-podssh_VERSION, each dash of the version written as an \
     underscore, as RFC 4253 allows none there: podssh names its own software, as each client does. A \
     server or a filter that lets in only the version lines of OpenSSH refuses it. podssh does not send \
     OpenSSH's line: a server reads the line to choose the quirks that it expects of a client (OpenSSH's own server so \
     treats its older versions). podssh is not OpenSSH.",
    "A node prints its ticket whole, scheme included. Pasted after the scheme again, as in derp:derp:WORDS, the repeat \
     is taken as one, in the destination and in --derp-ticket.",
    "Each later hop of -J is reached on a direct-tcpip channel of the hop before it, whose open has that \
     hop's ConnectTimeout. A hop that never answers the open is named so. A channel on which no byte of an SSH server \
     came within it, or that closed with none, is named so too: the hop, and the target of its \
     channel, never a handshake of the destination. With -v, podssh says the open, and each 10 s while \
     nothing came.",
    "When both ends of a relay WebSocket send faster than they read, answering a Ping no longer blocks the reader. \
     One updated end suffices. A write that makes no progress for 60 s fails. An idle session with nothing to write \
     does not start this timer.",
    "podssh sends keepalives (ServerAliveInterval), so the relay does not close an idle session. To a \
     node, the resumable layer keeps the link busy and finds a dead one, and SSH sends none unless \
     ServerAliveInterval is set: a keepalive with no answer would end a session that the layer carries \
     onto a new link. A relay can have a cap of a session: 64 MiB both ways together where it publishes none. \
     Once the session has carried 60 MiB (or the budget under the published cap, or PODSSH_SESSION_BUDGET), \
     podssh says so once (with -q, nothing); podssh cp copies more on new sessions. With keepalives off, or slower than the relay's \
     idle cut (180 s with no payload), podssh warns once 30 s before the cut. The warning shows in the window's title \
     where the notice of a silent far end shows, else as a line on stderr. It comes again only after a payload \
     crossed; --idle-warn SECONDS sets the lead, and 0, or -q, turns it off. The warning sends \
     nothing. With --persist each run that crosses the relay warns too, and adds that --persist attaches \
     again after the cut; --upgrade warns while its session crosses the relay.",
    "podssh reads options before and after the host, as OpenSSH does. So a host that a script did not write can be \
     read as a flag. Put -- before it: podssh ssh -- \"$HOST\" uptime. A host, or a \
     -o HostName=VALUE, that starts with - is refused (exit 64), as OpenSSH refuses it.",
    "An IPv6 address needs brackets only before a port: user@2001:db8::1 is port 22, and \
     user@[2001:db8::1]:2222 or -p 2222 gives another port. -4 or -6 with an address of the other family \
     is refused. The default relay takes an IPv6 address, but when this version was measured, its way out \
     reached no IPv6 host: it opens the session, then closes it at once (1011 target closed before \
     sending anything). podssh then tries the direct road once, as after a relay that failed, also under \
     -6, whose dial takes the name's IPv6 addresses alone; with a relay named, or PODSSH_DIRECT=no, it \
     ends, and the note names the roads that carry IPv6: a relay of yours on a host with IPv6 (podssh \
     relay serve, then --relay-host), a node with IPv6 egress (-J node://NAME), or warp://[ADDR]. podssh relay serve \
     dials an IPv6 target where its host routes IPv6 out. Where it does not, it refuses the target before the upgrade \
     (502, this relay's host has no IPv6 route out). So the next relay host is tried at once. --direct needs no \
     relay.",
    "--result-file FILE writes one JSON object to FILE at the end of each run, also of one that failed before it \
     connected: schema; exit (the code that podssh exits with); status (the remote exit status, or null); signal \
     (its name and core_dumped, or null); end (status, signal, no-status, lost, escaped, terminated, detached, \
     interrupted, failed or shared; interrupted is Ctrl-C with no pty and no end of the command, or of -N; shared \
     is a run through a control master, which tells the exit code alone; null with no session, as with -W); failure \
     (connect, host-key, auth, forward, policy, relay, session, usage, config or not-built, or null); bytes (stdin, \
     stdout and stderr, as they passed; null through a control master, which carries them), duration_ms, and relay \
     (its host, close_code and reason, or null with no relay). A run with forwards adds forwards, also one that \
     failed before its link. Each object has name as written, state (bound, waiting, up, refused or closed) and \
     reason (the server's, or null). It also has closed (stopped by ~C), connections, open, failed, bytes_up and \
     bytes_down. said, the server's own text of a refusal, is there only where it says more than reason. A link \
     lost after the remote exit status and before the end of the output ends lost, with exit 255 and the status \
     kept. stdout and stderr stay as they are; the command's output never goes into the file. A new file is made \
     for its owner alone; - is refused (exit 64). A FILE whose directory is missing is refused before anything \
     runs (exit 73). No file is written after a flag that podssh does not know, which \
     ends it before it reads the others. Nor is one written when a signal kills podssh: only a session on a \
     terminal ends at SIGTERM or SIGHUP, as terminated. One with no pty ends at Ctrl-C, by the command's end or as \
     interrupted. A run of -N, also with --persist, ends at Ctrl-C as interrupted, with 130 and its file.",
    "--install NAME, with -N, --persist and a forward, makes the tunnel a service of this user. The service starts it \
     again whenever it ends, as podssh node --install makes a node's, by the same ways: a user \
     unit of systemd (pod-agent-ssh-NAME.service), a LaunchAgent (dev.pod-agent.ssh.NAME), two lines of the \
     crontab, or a task of Windows. A server that only the tunnel reaches is locked out while it is down. \
     The service runs this program with the words of this command line but --install NAME. It runs in this directory, \
     so that each relative path means what it meant; after ssh come BatchMode=yes, ForkAfterAuthentication=no, \
     ControlPath=none and ExitOnForwardFailure=yes, each after -o. They win over the rest and over ssh_config. Nobody \
     answers a prompt there, and a run in the background or through a master would leave the service. A refused \
     forward serves nothing until a new start; \
     then --env-file with ssh-NAME.env, the private file of the variables that it reads, with no token. Last comes \
     --persist-forever, so that an outage of the relay never ends the tunnel between two starts. \
     The login needs a key with no passphrase, and the host key in known_hosts: run the same command \
     once in the foreground first. The command line is resolved first: a shell, a command, -W, -f, -G, \
     -O, --attach, --upgrade or --snippet is refused (64). So is a tunnel without --persist, or with no \
     forward. --uninstall NAME removes what --install NAME wrote, and nothing else. --env-file FILE \
     sets the variables of FILE first and holds FILE.lock while the run lasts, as for podssh node: a \
     second start of the same service ends at once with 0.",
    "A key's echo while a download runs: for 2 s after a key on a session with a pty, podssh grants each channel of \
     the connection a small window. The channels are the session's own, a forward of -L, -R or -D, SFTP, a command, \
     and the agent's. The window is what the path moves in its least round trip and 40 ms more. A third more is added, \
     as podssh tops a window up once a quarter of it is used; 16 KiB at the least, so that a key waits \
     behind little of the download; idle, 200 ms more. Each channel takes messages of 4 KiB at most \
     from the server, so that a slow path's window holds a few of them. podssh measures the rate and the round trip on \
     the connection itself, end to end, through any relay or proxy and against any sshd. To time the path and not its \
     queue, it lets the windows drain at the first key and each 10 s of a download. They drain until a round trip is \
     timed across an empty queue (10 s at most). Until it has \
     measured them, a channel has the window of before, 512 KiB, topped up once half of it is used. \
     Where nobody types, a window grows by the same rule, up to the cap of its road. A window is what a road may hold \
     for a slow reader: 16 MiB with --direct, on the iroh road and at podssh's relay role (podssh relay serve); 1.5 \
     MiB through the default relay; 768 KiB on a node's pair road, or three quarters of what its relay says that it holds; 512 KiB on each other; the channels that carry bulk \
     share it, each \
     with 512 KiB at least, and the requests in flight of cp, scp and sftp follow it. podssh's own \
     uploads (cp, sftp, and the local side of each forward) wait while a key waits for its echo, a \
     second at most. Each TCP socket that podssh dials keeps 16 KiB unsent at most, where the system \
     takes that option (Linux and macOS).",
    "upterm://SESSION@HOST[:PORT] reaches a session of upterm's host (owenthereal/upterm) as its guests \
     reach it: a WebSocket to the uptermd at HOST, port 443 by default, through HTTPS_PROXY when one is set, its TLS \
     checked with podssh's trust. Then SSH runs inside it as the user SESSION: the whole user of the ssh line that its host shows. \
     That user is an ID, often with a colon and the node's address in base64 after it. \
     It logs in with your keys, which uptermd checks against the host's list. uptermd's host key \
     is a certificate: known_hosts checks it under the @cert-authority line that upterm gives for its \
     server, for the name [HOST]:443, as upterm's own client keys it. \
     The certificate must name the HOST that you give, as upterm's own client checks. As the destination it is the \
     session, the host's shared terminal. As the first hop of -J it carries the next hop in a direct-tcpip channel to \
     the host's loopback. upterm host lets a guest forward there (its forwarding allowed to loopback). So the host's \
     own sshd checks you end to end: podssh ssh -J \
     upterm://SESSION@HOST user@127.0.0.1. A session that uptermd knows not is refused in its words (ssh's \
     exit 255, as for any first hop not reached; podssh proxy's 77), and a host that lets no forward refuses \
     the channel in its own. podssh names no uptermd: give \
     the server's name, the community server's too. upterm+ws://SESSION@127.0.0.1:PORT reaches an uptermd \
     of this host over ws://. -p gives the port; --direct, -4, -6 and HostName cannot go with it.",
    super::notes_tuic::SSH_TUIC,
    "--list-hosts prints a JSON array on stdout and connects to nothing. It holds one object for each literal Host \
     alias of the files that the picker reads, in their order. The keys are alias, host, port, user, \
     identity_files, proxy_jump and error. host is after HostName, in lower case, as -G prints hostname. \
     identity_files are the files that the login would try, expanded. proxy_jump and error are null when there is \
     none. Each object is what podssh ssh ALIAS resolves, with the other \
     flags of the command line, through the same code; an alias that resolves nothing has its reason in error and \
     null in the other keys, and the list goes on (exit 0). It holds no key and no passphrase. A destination or a \
     command exits 64.",
    "--list-hosts stops at a fault that each alias meets: exit 78, with nothing on stdout. It stops for a file of \
     the list that cannot be read, and for an Include of any host that others may change. It stops for a bad line \
     outside each block or under Host *, and for a bad variable, as PODSSH_RELAY. A fault in one alias's own block \
     is that alias's error, and the list goes on (exit 0). Such faults are a bad value (Port 99999, HostName with \
     no value), an Include of that block that others may change, and a usage fault. No name is resolved: \
     HostName 300.1.1.1 is listed as written, and fails when podssh ssh connects. The file of -F or \
     PODSSH_SSH_CONFIG is your choice: its owner and mode are not checked, as OpenSSH does not check them. Each \
     file that it includes is checked.",
    super::notes_predict::SSH_PREDICT,
    super::notes_frames::SSH_FRAMES,
    "vsock://[user@]CID[:PORT], as the destination or as a later hop of -J, is a guest of the jump host before it: \
     a virtual machine with no network, which the jump host reaches by its vsock, port 22 by default (systemd's \
     sshd listens there in a guest). podssh asks the jump host for a forward to the host vsock/CID, systemd's \
     spelling, which vsock/CID[:PORT] gives too; the session, its pty and its -L, -D and -R then run inside that \
     channel. The jump host must be podssh serve --allow-vsock on Linux: a stock sshd reads vsock/CID as a name \
     and refuses it, and the line says what opens a guest (exit 255). Where the jump host is podssh serve, the line \
     gives serve's own words after the code. podvm://[user@]BOX[:PORT] is a box of podvm on the jump host, port 22 \
     by default. podssh asks the jump host for a forward to the host podvm/BOX. The jump host must be podssh serve, \
     which finds the box's link with podvm inspect and needs no flag. A box that still starts can take 180 s: \
     raise ConnectTimeout above its default of 60 s for it. A guest is \
     never the first host, which this host would dial: podssh ssh vsock://3 with no -J is refused (64). So are a \
     CID of 0 or 4294967295, a CID that is no number, and a port of 0 or past 65535, before any connection. \
     So is a box's name that starts with no letter or digit, or that holds other than letters, digits, \
     hyphens, underscores and dots. The host key is \
     recorded under vsock/CID, or [vsock/CID]:PORT off port 22, and the blocks of ssh_config for vsock/* apply.",
];
