//! The notes of `podssh mux` (T-1082), apart from the others so that each
//! file stays short.

/// The variable of a home, for ENVIRONMENT.
pub const VARIABLES: &[(&[&str], &str)] = &[(
    &["PODSSH_MUX_HOME"],
    "The directory of an installation of podssh mux, as --home DIR: its muxes are apart from those of each other \
     directory, and from this user's own (see podssh mux). --home wins; empty is as not set.",
)];

pub const MUX: &[&str] = &[
    "podssh mux start [OPTIONS] HOST opens one connection to HOST and holds it in the background, as OpenSSH's \
     ControlMaster does; Win32-OpenSSH has none. It logs in as podssh ssh does, with its connection flags and the \
     Host blocks of ssh_config. It asks a password, a passphrase or a new host key on this terminal. It returns 0 \
     once the connection is up, with the place of the mux on stdout. Its exit code is the connection's when it \
     fails first: 255 for a connection or a login that failed. The mux ends at podssh mux stop HOST, when its \
     connection ends, or after --control-persist TIME with no client. With yes (the default) only the first two \
     end it; no is the same, as a mux has no session of its own. -R, -L and -D of start are served by the mux on its \
     connection.",
    "A MUX THAT RUNS ALREADY: start says so in one line on stderr and returns 0 at once. That mux keeps the \
     forwards and the flags of its own start. So the line names each -R, -L, -D, --control-persist and connection \
     flag that this start gave and the mux did not take, -p among them. With -p, it says the port that the mux \
     runs for, where its KEY.flags keeps it. podssh mux forward add adds a forward to it.",
    "A NODE: start takes the flags of a node, --pair-file, --client-key, --node-key, --no-e2e and --no-resume, with \
     the words of podssh ssh. So podssh mux start --pair-file FILE node://NAME needs no pair in the cache. \
     On Unix, KEY.flags beside the socket keeps them and -p, mode 0600. A key's words are not kept. check -v and exec -v \
     say them in one line on stderr. exec, check and stop refuse them.",
    "STARTS AT ONCE: two starts of one host take turns by the lock KEY.lock, in the mux directory of the cache. \
     The second waits while the first connects, then finds its mux and says so as above, with 0. When the first \
     failed, the second connects itself. A start that waits 120 s for another, which may wait at a prompt, gives \
     75 and names its pid. A program that is no mux and listens on the socket's place keeps start out, with its \
     line and 255.",
    "podssh mux exec [OPTIONS] HOST COMMAND runs COMMAND on HOST through its mux: no new connection and no new \
     login. stdin, stdout and stderr are this process's; -n gives no stdin. The exit code is the command's, or 255 \
     when no mux of HOST answers or the mux ended before the command's status. A connection lost in the command \
     says so in one line, as podssh ssh says it. When stdout cannot take the output, a command that gave 0 gives \
     74, with one line, as in podssh ssh. -t asks for a pty, on Unix only.",
    "podssh mux forward add -L SPEC HOST opens a local forward on the mux of HOST. podssh mux forward rm -L \
     SPEC HOST closes it; -D SPEC does the same for a SOCKS proxy, and -R SPEC for a remote forward. The other forwards and the commands that run \
     stay as they are. A forward that the mux refuses gives 255 and the reason. Each of them exits 255 when no \
     mux of HOST answers.",
    "A TUNNEL THAT STANDS: a -R of a mux of a home, and of each mux on Windows, lives until it is removed. After a \
     break the mux asks for each of them again at once, with no command. A port that is held is asked for each second at \
     first and then slower, up to 15 s, until rm. So forward add -R waits up to 8 s for the result, and gives 75 when \
     the tunnel is not up yet: it is kept. The same -R again is no error. The same port with another target moves it: \
     the open streams stay, and each new one goes to the new target. rm returns once the port is free. With no \
     bind address the server listens on 127.0.0.1 alone. A target that is down closes the connection there at once.",
    "podssh mux forward list HOST, for the same muxes, writes a line of five fields for each -R, -L and -D, with a tab \
     between them: the forward, up, waiting or refused, its open connections, all its connections, and what went \
     wrong last, or -.",
    "A PORT THAT IS HELD: after a break an sshd can keep the dead session, and its port, for minutes or for ever. The mux \
     then ends that session, and no other. Each connection notes the process of its own sshd session: its pid, when it \
     started, and the boot of the machine. Only a process that has all three, of a connection that has ended here, \
     is ended, and only while your user has the port. It needs a plain sh and /proc there, and no root. A program, \
     another mux or another user's session is never ended: the tunnel says who has the port, and waits.",
    "A SERVER THAT FORBIDS FORWARDS (DisableForwarding yes, or AllowTcpForwarding no): the mux runs one small helper in one \
     session, which carries each -R, and each -L and -D to the loopback of the machine. It is podssh there, else \
     python3. With neither, the tunnel is refused and says so. The helper listens on 127.0.0.1 only, and ends with \
     its connection.",
    "CHECK AND LIST: podssh mux check HOST writes three fields on stdout, with a tab between them: running, the \
     pid of the mux and its place. podssh mux list writes a line of four fields for each mux of this user: its \
     host as start named it, running and the pid, and its place. A mux that does not answer has no-answer and - \
     in the middle. With no mux, stdout stays empty and one line on stderr says so.",
    "THE HOST: each subcommand names the host as start named it: the mux of example.org and the mux of \
     user@example.org are two. A host of at most 64 letters, digits, dots, underscores, hyphens and @ is the KEY \
     of its place. Another gets a part of it and a digest of the whole as its KEY. check, stop and the others \
     also take the KEY.",
    "ON UNIX the mux is the control master of podssh ssh: start runs podssh ssh -f -M -N -S SOCKET with \
     ControlPersist=TIME, and the others are its clients, as podssh ssh -S SOCKET and -O are. SOCKET is \
     KEY.sock in the directory mux of the cache (see FILES), made mode 0700, the socket mode 0600. Where that \
     path is too long for the address of a socket, the next directory of the cache takes it. That can be the \
     temporary directory, and last /tmp/podssh-UID/mux, whose path stays short. So start writes the place on stdout. KEY.host beside it keeps the host for list, mode \
     0600. A client of another user is closed. OpenSSH's ssh -S SOCKET works with it too. The background run \
     says its pid and its log as podssh ssh -f says them.",
    "ON WINDOWS a process cannot pass its stdin, stdout and stderr to another, as a control master needs. So \
     podssh ssh refuses -M, -S and -O there. The mux is then start itself, in the background as -f sends a run \
     there, on a named pipe of this user: \\\\.\\pipe\\podssh-mux-USER-KEY. Its access list lets this user \
     alone open it, and no client of another host is taken; the mux closes a client of another user, and a \
     client gives no command to a pipe of another user (77). exec carries the bytes of the command over the pipe, \
     with no pty.",
    "A HOME: with --home DIR, or PODSSH_MUX_HOME, each subcommand speaks of the muxes of the installation at DIR, \
     and of no others. start makes DIR when it is missing. The name of the socket or the pipe comes from DIR and \
     the host, so two homes never meet. On Unix the mux is then no control master: it runs as on Windows, carries \
     the bytes of exec itself, and listens on DIR/run/KEY.sock, mode 0600 in a directory of mode 0700. Where that \
     path is too long, it is a name of two digests in /tmp/podssh-UID/mux-homes. OpenSSH's ssh -S does not work \
     with it, and -t of exec is refused. With no mux of HOST there, the exit code is 69 in place of 255.",
    "MORE THAN ONE AT ONCE: a mux keeps 3 sessions open for the next commands. \
     So a command goes out in one round trip in place of two. --ahead N of start sets how many, from 0 to 8. No process starts on the \
     host for a session with no command. An open session counts for the server's limit, MaxSessions of sshd. At \
     that limit a command takes one of the open ones, or waits for a session to end. exec then says each 5 s why \
     it waits. A server that opens no session at all is said at once (255). On Unix with no home a command at the \
     limit gets the server's refusal (255), as from OpenSSH's master.",
    "THE RESULT OF EXEC: --result FILE writes one JSON object to FILE at the end, under another name first. sent says whether the command was sent: false is that surely nothing ran. exit_code or \
     signal are the command's. lost is true when the connection was lost after it was sent: it may still run. \
     error, reason_code and kind (retry, refused or usage) say why podssh failed. A field with no value is null. \
     With no FILE at the end, exec itself was killed. A directory that is missing gives 73 before anything runs.",
    "A LISTENER THAT YOU ASK FOR: start makes the socket or the pipe, and forward add asks the mux for a \
     listener. PODSSH_LISTEN set to no refuses both before anything connects or is asked (78), and the bind is \
     the probe. PODSSH_CACHE_DIR set to none leaves a mux on Unix no place (78). THE RISK: each program that runs \
     as you can run commands through the mux, as it can with your keys. No key, password or token crosses the \
     socket or the pipe.",
];
