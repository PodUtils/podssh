//! The notes of `podssh up` (T-1162), apart from the others so that each
//! file stays short. Each sentence is 25 words or fewer.

pub const UP: &[&str] = &[
    "podssh up NAME makes this host a node of your net, in one command: no sshd and no tailscaled. It is podssh serve \
     NAME with the defaults of a net, and nothing else runs. NAME is the node's name in the net's document, as \
     podssh net add NAME KEY wrote it. A client reaches it with podssh ssh NAME.",
    "With no NAME, up reads the net's document held here and takes the member whose key this host keeps as \
     node-NAME.key. None, or two: one line says so, and the exit is 64. That run makes no key; give NAME to make one.",
    "The net comes from --net-url and --net-owner, or from NetUrl and NetOwner of the settings file. Else it is the \
     document that this host holds (podssh net join). With none of them, one line says what is missing, and \
     the exit is 64. The owner's signature is the trust: a document of another owner is never taken.",
    "The node serves the DERP road, which needs no pair, and a pair kept under NAME beside it. The net's policy is \
     its door. A missing node key is made at the first run. A node that the net does not name is refused (64), \
     with its key and the podssh net add line. With --allow FILE, the podssh keys of FILE pass that door too. A tag is the owner's to give in the \
     policy, so up has no flag for one. A flag that podssh serve has and up has not stays on podssh serve.",
    "The door checks a client's podssh key, never its SSH key. On the client it is client.key in the cache, or the \
     file of --client-key. podssh status --keys shows it, in the row client. The owner adds it with podssh net add \
     NAME KEY. A login then takes the client's SSH key, as podssh serve takes it: a line of this user's \
     ~/.ssh/authorized_keys. Or a rule ssh of the net's policy lets the member in with no SSH key (see podssh net). \
     Membership alone never logs a key in. Each refusal names the key that it saw, and the command or the rule \
     that adds it. With a net held, the node starts with no authorized key, and the rules ssh are its only way in.",
    "With --service, the run becomes a service of this user that starts again whenever it ends. It is a user unit \
     of systemd, else a LaunchAgent, else a line of the crontab. The service holds no token. --system with --run-as \
     USER makes a system unit, and needs root. --print-unit prints the unit and writes nothing.",
    "For a user unit of systemd with lingering off, up runs loginctl enable-linger USER, so that the node runs at \
     boot and after logout. A refusal or no loginctl is one line, and the install still succeeds with exit 0.",
    "Each run says on stderr its name, its roads and which key of a client the net names, one line each. With \
     --service, the lines of the installer follow: where the unit is, and the command that removes it.",
];
