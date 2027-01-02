//! The notes of `podssh mux` (T-1082), apart from the others so that each
//! file stays short.

/// The variables of a home and of the program of a way, for ENVIRONMENT.
pub const VARIABLES: &[(&[&str], &str)] = &[
    (&["PODSSH_ERRORS"], "json writes the reason, process status, source and send state of each mux failure on stderr"),
    (
        &["PODSSH_MUX_HOME"],
        "The directory of an installation of podssh mux, as --home DIR: its muxes are apart from those of each other \
         directory, and from this user's own (see podssh mux). --home wins; empty is as not set. The commands of its machines, such as mux add and mux status, need the one or the other.",
    ),
    (
        &["PODSSH_MUX_MACHINE"],
        "Set by podssh for the program that is the way of a mux (-o ProxyCommand=exec:PROGRAM): the name of that mux. \
         podssh does not read it.",
    ),
    (
        &["PODSSH_MUX_WAIT"],
        "Set by podssh mux start for its own run in the background: what is left of --wait, in milliseconds. Do not set it.",
    ),
    (
        &["PODSSH_MUX_TAKE_OVER"],
        "Set by the guard of a home for a new process that takes the place of the one before. Do not set it.",
    ),
];

pub const MUX: &[&str] = &[
    "podssh mux start [OPTIONS] HOST opens one connection to HOST and holds it in the background, as OpenSSH's \
     ControlMaster does; Win32-OpenSSH has none. It logs in as podssh ssh does, with its connection flags and the \
     Host blocks of ssh_config. It asks a password, a passphrase or a new host key on this terminal. It returns 0 \
     once the connection is up, with the place of the mux on stdout. Its exit code is the connection's when it \
     fails first: 255 for a connection or a login that failed. The mux ends at podssh mux stop HOST, or after \
     --control-persist TIME with no client. yes (the default) sets no time; no is the same, as a mux has no \
     session of its own. On Unix with no --home it ends with its connection too. -R, -L and -D of start are \
     served by the mux on its connection.",
    "A KEYED MUX: start --mux-key HANDLE HOST assigns a case-sensitive handle. Use that exact handle in place \
     of HOST or give --mux-key HANDLE with the startup alias or resolved host. A conflicting login, port or \
     host fails with 255, and with 78 in a home. A repeated keyed start checks the original destination, trust settings and strict \
     pin file contents. Stop the mux when a pin changes. On Unix podssh ssh refuses a keyed socket, including \
     -O requests. Use podssh mux for these connections.",
    "A LOST CONNECTION: a mux of a home, and each mux on Windows, connects again by itself. It tries at once, then \
     after pauses that grow from half a second to a minute. A pause is a tenth of the time \
     that the host is away. A start or a \
     command that comes is a try at once, where the last one is over 5 s ago. \
     When this host wakes or changes its network, each connection is asked at once. A command that was not sent yet waits, and says why each \
     5 s. A command that was sent ends with 255 and a line that it may still run there. It is never sent again. A \
     host that gives no answer for 2 s has not lost its connection: its commands stay, and a second connection \
     takes the new ones. A command that comes after 2 s with no byte from the host is held back until the host answers a question. The silent connection ends after 10 min with no \
     answer, or once the second one answers for 30 s and it does not. After a long break that time is longer. \
     A session with the resumable layer, as on node://, can come back by itself. It stays with its \
     commands while its road is away, whoever else answers. It ends once the node's --resume-deadline (default 10 min) is \
     over, or once the node does not know the session. An explicit silence limit can end it sooner. \
     Up to eight connections can stay while roads are away. mux status and mux.log show how many commands wait, since \
     when and until when. A way through a program (exec:) keeps its commands as well while the program lives, for the \
     10 min at most. A connection that was silent twice in 10 min gets no new command. It ends once its own are over. Where \
     start gets ServerAliveInterval, that number times ServerAliveCountMax (3) is the limit in place of the 10 min; an \
     interval of 0 is no limit. -R, -L and -D serve on through all \
     this. With no --home, a login that is refused later ends the mux, as it may need a person. A mux of a home \
     stays, tries each minute, and gives 77 to each command, or 78 for a bad setting. A command or a start that comes \
     over 5 s after the last try is a try of its own. So a new sign-in is enough, and no stop is needed. A login that \
     the SSH server itself refuses is tried after 1, 2, 4, 8 and then each 15 minutes. A server can ban an address \
     that comes more often. There a command is no try: only a start or a changed key file is. The first start waits \
     for a host that is away, for --wait SECONDS where that is given: then it gives 75 and the reason. It gives 77 \
     for a login or a host key that is refused, and 78 for a bad setting. A start that fails, or that is killed before \
     the connection is up, leaves no mux and no program. start --no-reconnect ends the mux with its \
     first connection (255).",
    "A MUX THAT RUNS ALREADY: start says so in one line on stderr and returns 0 at once, where that mux is \
     connected. Else it asks that mux to connect and waits for it: 0 once it is, 77 or 78 when the host refuses, 75 \
     at the end of --wait. That mux keeps the \
     forwards and the flags of its own start. So the line names each -R, -L, -D, --control-persist and connection \
     flag that this start gave and the mux did not take, -p among them. With -p, it says the port that the mux \
     runs for, where its KEY.flags keeps it. podssh mux forward add adds a forward to it.",
    "A NODE: start takes the flags of a node, --pair-file, --client-key, --node-key, --no-e2e and --no-resume, with \
     the words of podssh ssh. So podssh mux start --pair-file FILE node://NAME needs no pair in the cache. \
     On Unix, KEY.flags beside the socket keeps them and -p, mode 0600. A key's words are not kept. check -v and exec -v \
     say them in one line on stderr. exec, check and stop refuse them.",
    "STARTS AT ONCE: two starts of one host take turns by the lock KEY.lock, in the mux directory of the cache. \
     The second waits while the first connects, then finds its mux and says so as above, with 0. When the first \
     failed or was killed, the second connects itself. A start that waits 120 s for another, which may wait at a prompt, gives \
     75 and names its pid. A program that is no mux and listens on the socket's place keeps start out, with its \
     line and 255.",
    "podssh mux exec [OPTIONS] HOST COMMAND runs COMMAND on HOST through its mux: no new connection and no new \
     login. stdin, stdout and stderr are this process's; -n gives no stdin. The exit code is the command's, or 255 \
     when no mux of HOST answers or the mux ended before the command's status. A connection lost in the command \
     says so in one line, as podssh ssh says it. When stdout cannot take the output, a command that gave 0 gives \
     74, with one line, as in podssh ssh. A reader that went away, as head does, is no failure: the command's status \
     stays. With a mux of a home and on Windows, --wait SECONDS \
     or -o ConnectTimeout=SECONDS bounds the wait until the command is sent: 75 then, and nothing ran. A command that \
     was sent has the time that it takes, and so has whoever reads its output.",
    "A TERMINAL: podssh mux exec HOST, with no command, opens the login shell of HOST through the mux. It has a pty \
     where stdin is a terminal. -t asks for a pty for a command too. With no terminal here -t gets none and says so, and \
     -tt gets one all the same. -T asks for none. An empty command, as from a variable with nothing in it, is refused \
     (64). While the session runs the terminal is raw: Ctrl-C and each other key go to HOST, and so does each change of \
     the window's size. At the start of a line ~. ends the session, ~? lists the escapes and ~~ sends one ~. -e CHAR \
     takes another character, and -e none takes none. The terminal is put back at each end: the end of the shell, ~., \
     a lost connection, the end of the mux, and SIGTERM, SIGHUP, SIGINT or SIGQUIT. Only SIGKILL leaves it raw, as with \
     ssh. An end that is not the shell's gives 255. --wait bounds the start of such a session, and not the session. \
     --record FILE keeps what it shows, for podssh play; it needs a mux of a home, or Windows.",
    "A CLIENT THAT IS KILLED: when podssh mux exec is killed, its command ends too, as does that of an ssh that goes \
     through the mux. It gets HUP, and TERM a second later if it still runs. When the reader of the output of podssh \
     mux exec goes, as head does, the command has 2 s to end first.",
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
    "podssh mux forward list HOST, for the same muxes, writes a line for each -R, -L and -D. It has five fields with a \
     tab between them: the forward, up, waiting or refused, its open connections, all its connections, and what went \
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
     pid of the mux and its place. It gives 0 only where a command goes out now. A mux of a home, and each on \
     Windows, that is not connected has its state in place of running: connecting, silent or down (75), or refused (77, \
     or 78 for a bad setting), and the reason is on stderr. A lock gives 77 and its reason. check --json writes one document in place of the line: ok, \
     state, pid and place, and error, reason_code and kind where ok is false. podssh mux list writes a line of four fields for each mux of this user: its \
     host as start named it, running and the pid, and its place. A mux that does not answer has no-answer and - \
     in the middle. With no mux, stdout stays empty and one line on stderr says so.",
    "A MUX THAT DOES NOT ANSWER: the process of a mux of a home, or of one on Windows, can stand still: it is \
     stopped, or this host is very busy. start, exec, check, stop and connect wait for it for 60 s, or for --wait SECONDS, and \
     say so each 5 s. stop NAME of a machine of a home waits for 10 s. An exec sends its command only after it answered the mux that it can go. Before that answer a timeout gives 75 and no_answer. \
     A mux that ends gives not_running there. Both have sent false: nothing ran. After it, the end is 255, sent true and kind unknown. \
     A mux of podssh 1.1.0-beta.5 or older asks for no answer: each wait there is unknown. They never say that no mux \
     runs, and start makes no second one.",
    "A LOCK FILE: start --lock-file FILE, for a mux of a home and each on Windows, and add and change of a machine. \
     A session start, direct channel open or remote listener request that observes FILE at its final check is refused before writer handoff. exec gives 77 with the \
     first line of FILE, and its reason_code is locked. At most 200 characters of it are given. A FILE that is empty \
     or cannot be read within 2 s locks too, and the reason says so. Stock ssh through the mux shows the line on its stderr and \
     gives 255. A later rename cannot recall an accepted request. Existing streams and SFTP sessions can carry more work. What runs goes on, and the connection stays. \
     Once FILE is gone the next command runs, with no restart. The path is made whole when start, add or change runs; \
     none is no file. check says locked and gives 77, and status has lock_file, locked and lock_reason. A start that \
     finds a mux without FILE gives 78. Write FILE under another name first, then rename it.",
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
     there, on a named pipe of this user: \\\\.\\pipe\\podssh-mux-USER-KEY~DIGEST. The digest keeps different spellings \
     separate even when Windows ignores case. Its access list lets this user \
     alone open it, and no client of another host is taken; the mux closes a client of another user, and a \
     client gives no command to a pipe of another user (77). exec carries the bytes of the command and of a \
     terminal over the pipe.",
    "A HOME: with --home DIR, or PODSSH_MUX_HOME, each subcommand speaks of the muxes of the installation at DIR, \
     and of no others. start makes DIR when it is missing. The name of the socket or the pipe comes from DIR and \
     the host, so two homes never meet. On Unix the mux is then no control master: it runs as on Windows, carries \
     the bytes of exec itself, and listens on DIR/run/KEY.sock, mode 0600 in a directory of mode 0700. Where that \
     path is too long, it is a name of two digests in /tmp/podssh-UID/mux-homes. DIR/log has the logs of its muxes, \
     mux-PID.log; a start removes those of a mux that ended which are older than 7 days. DIR/cache has accepted-keys.txt and \
     kex-first.txt of its logins (see FILES). OpenSSH's ssh -S does not work \
     with it. With no mux of HOST there, the exit code is 69 in place of 255.",
    "STOCK SSH: podssh mux ssh-config HOST [NAME] writes a Host block of ssh_config on stdout. It is for a mux of a \
     home, and for each mux on Windows. Put the block above each Host * of ~/.ssh/config, as ssh takes the first \
     value that it reads. Then ssh NAME uses the connection of the mux, with a terminal and with no login at HOST. So \
     do scp, sftp, rsync, git and an editor that calls ssh. -L, -D and -W work too. NAME is HOST with no login name \
     where none is given. A command waits for a machine that is away as long as it takes: the ConnectTimeout of ssh \
     ends at the mux. ssh-config --wait SECONDS writes a limit into the block, and ssh gives 255 past it.",
    "A BLOCK THAT STARTS ITS MUX: give ssh-config the flags of start, as in podssh mux ssh-config -i KEY -p PORT \
     HOST. Its block has them behind --start. Then an ssh or an editor that finds no mux starts one, and many at once \
     start one. That start asks nothing. A password, a passphrase or a new host key needs a podssh mux start by hand. \
     It ends after --wait SECONDS, or after 60 s with none. Then ssh shows the reason in one line and gives 255. A \
     mux that podssh mux stop HOST ended stays so until podssh mux start HOST. An automatic start cannot clear the mark. A single-host stop that cannot write it gives 73. Without --start in the block, ssh says \
     that no mux runs. ssh-config --no-start writes such a block. With --lock-file FILE in the block no mux starts \
     while FILE is there. Paths are written whole. A URL with a password is refused (64), as is -o SetEnv. A start \
     passes over each Host block of ssh_config that leads to a mux. So your own block of the same host can stand \
     below.",
    "The ProxyCommand of that block is podssh mux connect HOST. It joins its stdin and stdout to the mux, which is \
     an SSH server there. No key is asked, as the socket or the pipe lets this user alone in. The key of that \
     server is ssh_host_key beside the locks, made once. The file known_hosts beside it pins that key for the \
     block. Agent and X11 forwarding are refused.",
    "MORE THAN ONE AT ONCE: a mux keeps 3 sessions open for the next commands. \
     So a command goes out in one round trip in place of two. --ahead N of start sets how many, from 0 to 8. No process starts on the \
     host for a session with no command. In a home and on Windows, each command beside another first waits for its own SSH ping \
     reply. A break after an answer can still catch a command in flight. An open session counts for the server's limit, MaxSessions of sshd. At \
     that limit a command takes one of the open ones, or waits for a session to end. exec then says each 5 s why \
     it waits. A server that opens no session at all is said at once (255). On Unix with no home a command at the \
     limit gets the server's refusal (255), as from OpenSSH's master.",
    "MORE COMMANDS THAN THE SERVER TAKES: a mux of a home, and each mux on Windows, opens more SSH connections to \
     the server inside the first. It does so a little before the sessions run out, 4 times at most. Each logs in \
     with the same key and the same host key. So with sshd's own limit of 10, 40 commands and more run beside each other. No second \
     connection goes through the relay or the proxy. The mux reads the server's address once, with echo \
     $SSH_CONNECTION in a session. A server that forwards nothing gets one session for each that copies the bytes, \
     with socat, python3, nc or bash of the host. After a busy time up to 8 sessions stay open on each. All of \
     this ends after 2 quiet minutes. To a Windows server an upload of more than 8 MiB/s opens one such connection \
     too, and the commands beside it go there: that sshd sees their end late on the connection of the upload.",
    "THE RESULT OF EXEC: --result FILE removes an old FILE before anything is sent, and writes one JSON object to it \
     at the end, under another name first. Each end writes it, a usage error (64) too. A FILE that cannot be written \
     gives 73, and nothing was sent. id is the engine command name (--id or random), else null. sent says whether the command was sent: false is that surely nothing ran. exit_code or \
     signal are the command's. lost is true when the connection was lost after it was sent: it may still run. \
     error, reason_code and kind say why podssh failed. kind is retry (nothing ran, try again), refused (nothing ran, \
     and it will not until something changes), unknown (it was sent and may have run: do not send it again by \
     yourself) or usage. A field with no value is null. With no FILE at the end, the result is unknown and the \
     command may have run. A Unix master that loses the answer to exec gives 255 and kind unknown. The command \
     itself can exit with 69, 75 or 77. Check the result before deciding whether anything ran.",
    "FIRST JUMP: a program leads to a carrier, and the machine's own server is behind it. After -- of add or \
     change, or inside each --fallback, use -J USER@HOP --jump-proxy 'exec:PROGRAM ARGS' --jump-login none \
     --jump-host-key SHA256:HASH -p PORT USER@127.0.0.1. Use any instead of the hash only if the program identifies \
     the carrier. The machine's own pin and key apply to the machine alone. Inside a fallback double quotes group \
     the program and its arguments. The carrier is asked after 15 s with no byte. A line that stands still is a \
     pause while the program lives: a command waits for --silent-limit, also beside another connection that answers. At one \
     carrier 8 logins are under way at most.",
    "ONE CARRIER FOR SEVERAL: with --share-carrier up to 32 matching ways use separate channels on one connection. \
     A fault of one machine is nothing to the others. They lose the carrier together and reconnect by \
     themselves. Their program receives no PODSSH_MUX_MACHINE.",
    "DIAL ENVIRONMENT: --env-keep NAME,NAME on start or add limits a new mux to these inherited names and SystemRoot on Windows. A home keeps names only; stop it before changing them. The program inherits its parent's environment except for PODSSH_MUX_MACHINE. A home saves \
     --dial-env name=value literally. Use it only for public values. For --dial-env NAME set NAME before starting \
     the guard again. For secrets use --dial-env-file FILE with an absolute path. One that others can read is refused. Each dial reads FILE again, \
     one literal name=value per line, UTF-8 up to 64 KiB. The home stores only its path. A file or a required \
     inherited variable suppresses the program's stderr.",
    "A PROGRAM AS THE WAY: with -o ProxyCommand=exec:PROGRAM the program has the name of its mux in \
     PODSSH_MUX_MACHINE. The way is there once the first byte of the SSH server came through it. ConnectTimeout \
     bounds that wait, else 240 s. Unless suppressed its stderr is shown, and its last line is the reason of a failure. Its exit code \
     75 says to try again; 77 (not allowed) and 78 (a wrong setting) say that something must change first. It ends \
     with its connection and with the mux, also with one that is killed (on Linux and Windows; elsewhere it reads \
     the end of its stdin). The program of a mux has no terminal, and on Windows no window: one that \
     needs a person ends with 77 or 78 and says so in its last line.",
    "A LISTENER THAT YOU ASK FOR: start makes the socket or the pipe, and forward add asks the mux for a \
     listener. PODSSH_LISTEN set to no refuses both before anything connects or is asked (78), and the bind is \
     the probe. PODSSH_CACHE_DIR set to none leaves a mux on Unix no place (78). THE RISK: each program that runs \
     as you can run commands through the mux, as it can with your keys. No key, password or token crosses the \
     socket or the pipe.",
];
