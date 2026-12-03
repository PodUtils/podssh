//! The notes of `podssh mux` (T-1082), apart from the others so that each
//! file stays short.

pub const MUX: &[&str] = &[
    "podssh mux start [OPTIONS] HOST opens one connection to HOST and holds it in the background, as OpenSSH's \
     ControlMaster does; Win32-OpenSSH has none. It logs in as podssh ssh does, with its connection flags and the \
     Host blocks of ssh_config. It asks a password, a passphrase or a new host key on this terminal. It returns 0 \
     once the connection is up, with the place of the mux on stdout; when a mux of HOST answers already, it says \
     so and returns 0 at once. Its exit code is the connection's when it fails first: 255 for a connection or a \
     login that failed. The mux ends at podssh mux stop HOST, when its connection ends, or after \
     --control-persist TIME with no client; with yes (the default) only the first two end it. -L and -D of start \
     are served by the mux on its connection.",
    "podssh mux exec [OPTIONS] HOST COMMAND runs COMMAND on HOST through its mux: no new connection and no new \
     login. stdin, stdout and stderr are this process's; -n gives no stdin. The exit code is the command's, or 255 \
     when no mux of HOST answers or the mux ended before the command's status. -t asks for a pty, on Unix only.",
    "podssh mux forward add -L SPEC HOST opens a local forward on the mux of HOST. podssh mux forward rm -L \
     SPEC HOST closes it; -D SPEC does the same for a SOCKS proxy. The other forwards and the commands that run \
     stay as they are. A forward that the mux refuses gives 255 and the reason. podssh mux check HOST writes \
     running, the pid of the mux and its place on stdout, with a tab between them; podssh mux list writes a line \
     for each mux of this user: its host, running and the pid or no-answer, and its place. With no mux, stdout \
     stays empty and one line on stderr says so. Each of them exits 255 when no mux of HOST answers.",
    "THE HOST: each subcommand names the host as start named it: the mux of example.org and the mux of \
     user@example.org are two. A host of letters, digits, dots, underscores, hyphens and @ is the name of its place; another gets a \
     part of it and a digest of the whole.",
    "ON UNIX the mux is the control master of podssh ssh: start runs podssh ssh -f -M -N -S SOCKET with \
     ControlPersist=TIME, and the others are its clients, as podssh ssh -S SOCKET and -O are. SOCKET is \
     HOST.sock in the directory mux of the cache (see FILES), made mode 0700, the socket mode 0600; a client of \
     another user is closed. OpenSSH's ssh -S SOCKET works with it too. The background run says its pid and its \
     log as podssh ssh -f says them.",
    "ON WINDOWS a process cannot pass its stdin, stdout and stderr to another, as a control master needs. So \
     podssh ssh refuses -M, -S and -O there. The mux is then start itself, in the background as -f sends a run \
     there, on a named pipe of this user: \\\\.\\pipe\\podssh-mux-USER-HOST. Its access list lets this user \
     alone open it, and no client of another host is taken; the mux closes a client of another user, and a \
     client gives no command to a pipe of another user (77). exec carries the bytes of the command over the pipe, \
     with no pty.",
    "A LISTENER THAT YOU ASK FOR: start alone makes the socket or the pipe. PODSSH_LISTEN set to no refuses it \
     before anything connects (78), and the bind is the probe. PODSSH_CACHE_DIR set to none leaves a mux on Unix \
     no place (78). THE RISK: each program that runs as you can run commands through the mux, as it can with your \
     keys. No key, password or token crosses the socket or the pipe.",
];
