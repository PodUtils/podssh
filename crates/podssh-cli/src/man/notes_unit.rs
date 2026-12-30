//! The notes of a unit of systemd read before it is installed, of a system
//! unit that runs as a named user (T-709), and of the names of each service
//! (T-1175), for `node` and `serve`, apart from the others so that each file
//! stays short. The settings of the
//! unit are named without their values, which the notes' check would read
//! as keywords of ssh.

/// The node's side: `--print-unit`, and `--install --system --run-as`.
pub(super) const NODE: &str = "--print-unit prints the unit that --install would write, on stdout, and writes \
     nothing. It does so on any system, so that the unit is read before it is installed. It checks what \
     --install checks first: a TARGET that the node refuses gives 64. A user unit of a pair not stored gives 78. \
     With --system --run-as USER, it is the system unit. --install --system --run-as USER writes \
     /etc/systemd/system/pod-agent-node-NAME.service, then runs systemctl daemon-reload, enable and restart. It \
     probes first, in this order: root (else 77), then systemd as the service manager (/run/systemd/system, else \
     69). Then USER in /etc/passwd (else 78, a setting that cannot be used), and USER's cache of podssh (else 69). USER is no root (64). The unit runs as \
     USER, with HOME, XDG_CACHE_HOME and XDG_CONFIG_HOME in USER's home. So the node reads the pair and the keys \
     that USER's own runs keep: podssh relay pair NAME, run as USER, makes them. The file of its variables is \
     /var/lib/pod-agent-node-NAME/node-NAME.env, of mode 0600 and USER's, in the unit's state directory. Each user \
     may read a unit, so no token goes in it. The unit is hardened. It sets NoNewPrivileges, an empty \
     CapabilityBoundingSet, ProtectSystem strict, and ProtectHome tmpfs with USER's cache bound in. It sets \
     PrivateTmp, PrivateDevices, ProtectKernel*, and RestrictAddressFamilies to inet, inet6 and unix sockets. It \
     sets SystemCallFilter to the set of a system service, LockPersonality and MemoryDenyWriteExecute. --exit, \
     --routes and --iroh add netlink sockets, by which the kernel gives this host's own addresses. A comment of \
     the unit names that line. A roost (--sshd) relaxes nothing. --uninstall --system, as root, removes the unit, \
     stopped first, and the file of the variables with its lock. The directory of each file that a flag or a \
     variable names is let through to the unit. A variable that names a file in root's home is refused (78). The \
     unit reads the settings of USER, never root's: a line says so, and root's NetUrl with no --net-url is \
     refused (78). --install, with --system or without, checks who may come in, and a line says it. A road that \
     needs --allow or a net, with neither, is refused (64). Settings that cannot be read, or a file of PODSSH_NET \
     that is not there, are refused (78). A service that ends with 64 or 78 stays down. When a file that it names is not there, as \
     on a disk not mounted yet, it ends with 69 instead. It is then started again. A file of \
     PODSSH_NET is replaced by a newer document only where USER owns its directory. A service that an older podssh installed says so at each start, as it \
     could leave out flags: run --install again with all of its flags.";

/// serve's side: `--print-unit`, `--install` and `--uninstall` (T-1076).
pub(super) const SERVE: &str = "serve NAME --install makes serve NAME, with these flags, a service of this user, \
     through the installer of podssh node --install: a user unit of systemd, else a LaunchAgent, else two lines of \
     the crontab. Each file of a flag goes in by its absolute path. The variables that serve reads (the proxy, the \
     relay, the places of podssh's files) go into serve-NAME.env, a private file in the cache. The unit names it \
     by --env-file; no token goes in the unit. A pair that is not stored, where no other road serves NAME, gives 78. \
     Another road (--derp, --quick-tunnel) with neither --allow nor a net gives 64. \
     With --system --run-as USER, as root, it writes /etc/systemd/system/pod-agent-serve-NAME.service, with the probes \
     and the codes of podssh node --install --system. The file of the variables is then \
     /var/lib/pod-agent-serve-NAME/serve-NAME.env, of mode 0600 and USER's. The unit runs as USER, with HOME and the \
     login shell of USER's passwd entry. Its XDG_RUNTIME_DIR is /run/user/ and USER's number, written out. It is \
     never a specifier of systemd, which names root in a system unit. That directory is there while logind keeps it: \
     for a login of USER, or with lingering on. --uninstall, with --system as root, removes what --install wrote, \
     and nothing else. --print-unit prints the unit that --install would write, on stdout, and writes nothing, on \
     any system. Its sessions run the user's programs, as sshd's do. So the unit leaves out each line of the \
     node's hardening that would change what a session may do. A comment names each, with why. The system unit \
     keeps ProtectKernel*, ProtectClock, ProtectHostname, ProtectControlGroups and RestrictRealtime. A user unit \
     keeps RestrictRealtime alone. A user manager of systemd sets the others only in a user namespace, which some \
     hosts refuse. PrivateUsers, which would make one, would hide the other accounts from each session. \
     An init that is not systemd (OpenRC, runit) gets no unit yet: run serve NAME there under --detach --restart, or under the \
     init's own supervision.";

/// The names of a service in its manager (T-1175), for `node` and `serve`.
pub(super) const NAMES: &str = "The names of each service of --install are neutral by default. The unit is \
     pod-agent-VERB-NAME, the label of launchd dev.pod-agent.VERB.NAME, and the description pod-agent VERB NAME. \
     The state directory of a system unit is /var/lib/pod-agent-VERB-NAME. --unit-name UNIT gives node and serve a \
     name of one's own, for the unit, the label, the task of Windows and the description. The state directory keeps \
     its neutral name, as root makes it USER's. A name that another unit of systemd or launchd has, where this one \
     would hide it, is refused (78). --uninstall takes the --unit-name that --install had. --install first removes \
     the service of the name that podssh gave before, podssh-VERB-NAME or dev.podssh.VERB.NAME. --uninstall removes \
     both. The unit's first comment and its command still name podssh: a neutral name hides nothing from one who \
     reads the file.";
