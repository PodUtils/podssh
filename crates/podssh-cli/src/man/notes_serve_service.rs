//! The notes of serve NAME in the background, as PID 1 and at a reload
//! (T-1076), apart from `notes_serve` so that each file stays short; and
//! the variable that its reaper sets.

/// `--detach`, `--restart` and `--detach-name`.
pub(super) const DETACH: &str = "serve NAME --detach goes to the background once the node is online, as podssh \
     node --detach does: this binary starts again, the caller gets its prompt back, and podssh detached lists, \
     shows and stops the run. With --restart, a small process in the background starts serve NAME again whenever \
     it ends. The wait before each start grows from about 1 s to about 30 s, with one line in the log at each start. It \
     never gives up, but after 64, 77 or 78, which a new start would repeat. podssh detached stop NAME ends the \
     loop: that process stops serve (SIGTERM, then SIGKILL after 10 s) and exits 0. --detach is for NAME alone; \
     with --stdio or --listen it is a usage error (64), and as PID 1 it is refused (69). For a serve that must \
     outlive a logout or a reboot, --install.";

/// The reaper of `--reap` and of PID 1.
pub(super) const REAP: &str = "As PID 1 of a container, or with --reap, serve runs as the child of a reaper: \
     this binary again, with the same words. The reaper reaps each process that the kernel gives it: as PID 1 \
     each orphan of the namespace, and with --reap on Linux each orphan below it, as a subreaper. Where it can be \
     no subreaper, one line says so, and the orphans go to the host's init. An orphan is a process whose parent \
     ended, such as a daemon that a session started. serve's own children stay serve's, and serve reads each \
     session's code itself. The reaper passes SIGTERM, SIGINT, SIGHUP, SIGQUIT, SIGUSR1 and SIGUSR2 on to serve \
     alone; serve ends its sessions itself. serve runs in a process group of its own, which takes the terminal \
     where the reaper had it. When serve ends, the reaper exits with serve's code, or 128 and the signal that \
     ended it; 70 when serve cannot start. --reap goes with --stdio, NAME and --listen, and not with --detach \
     (64).";

/// `podssh serve reload NAME`.
pub(super) const RELOAD: &str = "podssh serve reload NAME sends SIGHUP to the serve NAME that runs as this user \
     here. That serve then reads its keys, its CAs, its revoked keys and its gateway's routes again, and keeps each \
     session. It finds that serve by the lock that serve holds in the cache, serve/NAME.lock with its pid, never \
     by a pid alone. serve NAME takes the lock once it catches SIGHUP, on each of its roads. A reload also reads \
     the pair again, from --pair-file or stored under NAME, and the file of --tunnel-token-file. A road whose \
     pair or tunnel changed cycles: it drops its link and connects again with the new one. A new secret of the \
     same tunnel is a change too. A new pair or tunnel refused within a minute of its cycle gives way to the one \
     before, with one line. A road that ended stays ended: the reload says so, and a new start brings it back. \
     The roads whose settings did not change keep their links and their sessions. The sessions of the resumable \
     layer outlive a cycle, for their clients to resume; a session with --plain ends with its link. The --allow \
     file and the net's document are read at each login, so no road cycles for them; the reload says who may \
     come in. One line on stderr names each road cycled, or says that none was. Exit 0 once the signal is sent: \
     serve's own lines say what it read. 69 when no serve NAME runs here as this user, 77 when the system refuses \
     the signal, 64 with no NAME. The other flags and settings of a serve that runs stay as they started: a change \
     of them needs a new start.";

/// The variable of the reaper.
pub(super) const VARIABLES: &[(&[&str], &str)] = &[(
    &["PODSSH_SERVE_REAPER"],
    "podssh's own, for the run of serve that its reaper starts (--reap, or PID 1): the reaper's pid, so that \
      the run does not reap again. A run whose parent has another pid takes no notice of it. Set by podssh; a \
      user has no need to set it.",
)];
