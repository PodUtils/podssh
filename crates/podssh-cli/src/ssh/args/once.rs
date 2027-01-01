use clap::ArgMatches;

/// The flags that may be given once, and how to give several values instead.
/// OpenSSH refuses a second `-J` ("Only a single -J option is permitted") and
/// a second `-W`. podssh's own relay and trust flags are here too, so that no
/// relay host or trust store is chosen by its place on the command line.
pub const ONCE: &[(&str, &str)] = &[
    ("jump-login", "give one value"),
    ("login-method", "give one value"),
    ("jump-proxy", "give one value"),
    ("jump-host-key", "give one value"),
    ("dial-env-file", "give one value"),
    ("jump-host", "give the hops as one comma list, as in -J a,b"),
    ("stdio-forward", "give one HOST:PORT"),
    ("relay-host", "give the hosts as one comma list"),
    ("relay-failover", "give one mode"),
    ("lease-file", "give one file"),
    ("relay-addr", "give the addresses as one comma list"),
    ("ca-file", "give one file"),
    ("forwarder", "give the forwarders as one comma list"),
    ("shadowsocks", "give one file, with a line for each server"),
    ("via", "give one proxy"),
    ("via-auth-file", "give one file"),
    ("vless", "give one file, with a line for each server"),
    ("trojan", "give one file, with a line for each server"),
    ("tuic", "give one file, with a line for each server"),
    ("hysteria", "give one file, with a line for each server"),
    ("wstunnel", "give one server"),
    ("wstunnel-secret-file", "give one file"),
    ("chisel", "give one server"),
    ("chisel-auth-file", "give one file"),
    ("turn", "give one server"),
    ("turn-auth-file", "give one file"),
    ("exit", "give one exit"),
    ("pair-file", "give one file"),
    ("iroh-key", "give one file"),
    ("client-key", "give one file"),
    ("node-key", "give one key"),
    ("grant", "give one grant: it lets in one session"),
    ("bearer", "give one signer"),
    ("host-key-fingerprint", "give the fingerprints as one comma list"),
    ("policy", "give one file"),
    ("iroh-relay", "give the relays as one comma list"),
    ("iroh-ticket", "give one ticket"),
    ("derp-ticket", "give one ticket"),
    ("derp-server", "give the servers as one comma list"),
    ("opentunnel-name", "give one name"),
    ("pinggy-name", "give one name"),
    ("tunnel-url", "give one URL"),
    ("gsr-secret-file", "give one file"),
    ("carrier", "give one stream"),
    ("persist-name", "give one name"),
    ("attach", "give one name"),
    ("resume-deadline", "give one time"),
    ("record", "give one file"),
    ("idle-warn", "give one lead"),
    ("control-command", "give one command, as OpenSSH asks"),
    ("snippet", "give one snippet"),
    ("expect-timeout", "give one time"),
    ("install", "give one name"),
    ("uninstall", "give one name"),
    ("env-file", "give one file"),
    ("detach-name", "give one name"),
];

/// The refusal for a flag of [`ONCE`] given more than once, if there is one.
pub fn repeated(m: &ArgMatches) -> Option<String> {
    ONCE.iter().find_map(|(id, how)| {
        let n = m.try_get_many::<String>(id).ok().flatten().map_or(0, |v| v.len());
        (n > 1).then(|| {
            let spelling = crate::flags::SSH_FLAGS
                .iter()
                .find(|r| r.long == *id)
                .map_or_else(|| format!("--{id}"), |r| r.spelling());
            format!("podssh ssh: {spelling} was given {n} times; {how}.\n  Nothing has been attempted.")
        })
    })
}
