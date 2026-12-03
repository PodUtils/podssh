//! The notes of `podssh verify-access` (T-1077), apart from the others so
//! that each file stays short.

pub const VERIFY: &[&str] = &[
    "podssh verify-access checks each road of TARGET from end to end, one road after the other, as podssh ssh would \
     take it alone. The steps: the road; the end-to-end channel where the road runs it; the SSH login; and true run \
     there, whose exit status must be 0. The channel checks the node's key as podssh ssh does, against --node-key, \
     its ticket, the net or the pins. Each road gives one row: its word, the step that it reached, and the time of \
     each step. The row also gives the node's key where a channel ran, and one line of why it failed. TARGET is \
     resolved as podssh ssh resolves it (ssh_config, -J, -i, -o).",
    "The roads of a node are those that podssh ssh races to it, in the order of the race. TARGET is node://NAME, or \
     the name alone of a member of the net. A name alone that is no member of the net held here is a host, as \
     podssh ssh reads it. A host's roads are below (the relay first). podssh ping node://NAME lists the same roads; that list is read first, \
     so each road that starts opens its one connection once more before its check. The road's word is its row's: \
     pair, iroh, derp, opentunnel, transit, piping, member, frp, record-iroh, and the others of the race. A host has \
     the road relay, then direct where the relay is not named, as podssh ssh falls back. With --direct, a host has \
     direct alone. A road of a server of the user's (--via, --vless, ...) and a node over a carrier have one road \
     each.",
    "A road that starts with the race is required. A fallback starts only when each road before it failed: a DERP \
     ticket kept, the transit relay, the Piping Server road nobody asked for, or the direct road after the relay. A \
     fallback is listed and not checked, so that a check costs its third party nothing. --road names it, and a \
     road that --road names is checked and required. A word of --road that names no road is refused before \
     anything connects (64); one that names no road of TARGET, after its list is read (64).",
    "Each road has the bound of --timeout, else PODSSH_TIMEOUT, else 60 s, 10 min at most; past it the row says \
     which step waited (75). Lines on stdout: one for each road, then whether each required road passed. With \
     --json, one JSON object, also after a failure: schema (1), podssh, target, roads and exit. Each road has road, \
     name, required, checked, ok, step, ms, peer, method, error and code. step is reach, channel, login or exec, or \
     null when not checked. ms holds reach, channel, login and exec in milliseconds, each null when not reached. \
     peer is the node's key as SHA256:..., or null; method is the way that SSH let the user in.",
    "The exit is 0 when each required road passed; else the code of the first required road that failed: 69 a road \
     not reached, or true refused or not 0 (also with PODSSH_OFFLINE); 70 an end-to-end channel that failed; 75 \
     the bound of a road passed; 77 the node's key refused, the node refused this client's key, or SSH refused \
     the host key or the login; 78 a setting or a pair that cannot be used, as for the roads of podssh ssh.",
];
