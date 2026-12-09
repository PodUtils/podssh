//! `podssh relay serve --print-unit` (T-1133): the system unit of systemd
//! that runs this command line as a service, on stdout, rendered by
//! `pod-unit` with its hardening, and nothing served. It runs as an account
//! of the service alone (`DynamicUser=yes`), with the state directory
//! `/var/lib/podssh-relay` as podssh's cache (ACME's account and
//! certificates, a fetched list of node keys); its only capability is the
//! bind of a port under 1024, which the role gives up once it is bound
//! (T-629). Each secret file of the command line (`--token-secret`,
//! `--derp-keys-token`) becomes a credential of systemd (`LoadCredential=`)
//! whose path the role reads in a variable (`pod_unit::Unit::secret_file`),
//! so that a file of root's mode 0600 reaches the role and the unit names no
//! secret. Its memory is bounded for a host of 1 GB.

use std::path::{Path, PathBuf};

use crate::relay_settings::Refusal;

/// The name of the unit, and of its state directory.
pub const NAME: &str = "podssh-relay";
/// The cache of podssh in the unit: its state directory.
const STATE: &str = "/var/lib/podssh-relay";
/// The flags whose file is a secret: a credential of systemd in the unit.
const SECRET_FLAGS: [&str; 2] = ["--token-secret", "--derp-keys-token"];
/// The flags whose file the role writes: their directory must be writable.
const WRITTEN: [&str; 4] = ["--derp-keys", "--pairs", "--usage", "--port-file"];
/// The memory of the role, for a host of 1 GB: the kernel reclaims past
/// `MemoryHigh`, and ends the role past `MemoryMax`, which systemd restarts.
const MEMORY: [(&str, &str); 2] = [("MemoryHigh", "384M"), ("MemoryMax", "640M")];

/// The unit of the command line `words` (each word after the binary's,
/// `--print-unit` among them), for the binary at `exe`.
pub(super) fn unit(words: &[String], exe: &Path) -> Result<String, Refusal> {
    let (args, credentials) = rewritten(words)?;
    if !args.iter().any(|w| w == "--listen" || w.starts_with("--listen=")) {
        return Err(Refusal::usage("serve --print-unit needs the command line of the role, with --listen ADDR:PORT"));
    }
    // No two hyphens: a mark goes into comments of XML too.
    let mark = format!("podssh {} relay serve", env!("CARGO_PKG_VERSION"));
    let mut unit = pod_unit::Unit::new(NAME, exe, &mark).system(None).args(&args);
    for (name, path, variable) in &credentials {
        unit = unit.secret_file(name, path, variable);
    }
    unit.description = "podssh relay serve: the relay role".into();
    unit.state_dir = Some(NAME.into());
    unit = unit.env(podssh_relay::cache::DIR_ENV, STATE);
    unit.restart.always = true;
    unit.restart.delay_s = 5;
    unit.stop.timeout_s = Some(10);
    let refused = crate::node_install::refusal_of;
    let low = binds_low(&args);
    if low {
        let why = "the role binds a port under 1024 at its start, then gives up each capability";
        unit.hardening.relax("CapabilityBoundingSet", why).map_err(refused)?;
        unit.hardening.relax("AmbientCapabilities", why).map_err(refused)?;
    }
    for (key, value) in MEMORY.into_iter().chain([("LimitNOFILE", "65536"), ("TasksMax", "256")]) {
        unit.hardening.add(key, value).map_err(refused)?;
    }
    for dir in written_dirs(&args) {
        unit.hardening.write.push(dir);
    }
    let mut text = pod_unit::systemd::render(&unit).map_err(refused)?;
    if low {
        // The table of pod-unit has the two lines empty: their values here.
        let lines = "# The bind of a port under 1024, given up once the role is bound.\n\
                     CapabilityBoundingSet=CAP_NET_BIND_SERVICE\nAmbientCapabilities=CAP_NET_BIND_SERVICE\n";
        let at = text.find("\n[Install]").map_or(text.len(), |at| at + 1);
        text.insert_str(at, lines);
    }
    Ok(text)
}

/// A credential of the unit: its name, its file and the variable of its path.
type Credential = (String, PathBuf, &'static str);

/// `words` without `--print-unit` and without each secret flag; and each
/// secret file as a credential.
fn rewritten(words: &[String]) -> Result<(Vec<String>, Vec<Credential>), Refusal> {
    let mut args = Vec::new();
    let mut credentials: Vec<Credential> = Vec::new();
    let mut words = words.iter().filter(|w| *w != "--print-unit").peekable();
    while let Some(word) = words.next() {
        let (flag, inline) = match word.split_once('=') {
            Some((flag, value)) if SECRET_FLAGS.contains(&flag) => (flag, Some(value.to_string())),
            _ => (word.as_str(), None),
        };
        if !SECRET_FLAGS.contains(&flag) {
            args.push(word.clone());
            continue;
        }
        let value = match inline {
            Some(value) => value,
            None => words.next().cloned().ok_or_else(|| Refusal::usage(format!("{flag} needs a value")))?,
        };
        // `SCOPE=FILE` of --token-secret, FILE of --derp-keys-token.
        let (file, name, variable) = match value.split_once('=') {
            _ if flag == "--derp-keys-token" => {
                (value.clone(), super::secrets::DERP_TOKEN_CREDENTIAL.to_string(), super::secrets::DERP_TOKEN_VAR)
            }
            Some((word, file)) => {
                let scope = podssh_relay::serve::tokens::Scope::of(word).ok_or_else(|| {
                    Refusal::usage(format!("{flag} {value:?}: SCOPE=FILE, where SCOPE is forward or iroh"))
                })?;
                (file.to_string(), super::secrets::credential_name(scope), super::secrets::variable(scope))
            }
            None => return Err(Refusal::usage(format!("{flag} {value:?}: SCOPE=FILE"))),
        };
        let path = PathBuf::from(&file);
        if !rooted(&path) {
            return Err(Refusal::usage(format!(
                "{flag} {value}: the unit needs the absolute path of the secret's file"
            )));
        }
        credentials.push((name, path, variable));
    }
    Ok((args, credentials))
}

/// Whether `path` is absolute on the unit's host: a unit is systemd's, whose
/// paths start at `/`, also where `--print-unit` runs on another system.
fn rooted(path: &Path) -> bool {
    path.to_str().is_some_and(|text| text.starts_with('/'))
}

/// Whether a listener of `args` takes a port under 1024.
fn binds_low(args: &[String]) -> bool {
    values(args, &["--listen", "--http-listen"]).any(|value| {
        value.rsplit_once(':').and_then(|(_, port)| port.parse::<u16>().ok()).is_some_and(|port| port < 1024)
    })
}

/// The directories of the files that the role writes, outside its state.
fn written_dirs(args: &[String]) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    for value in values(args, &WRITTEN) {
        let dir = Path::new(value).parent().filter(|d| rooted(d) && !d.starts_with(STATE));
        if let Some(dir) = dir.filter(|d| !dirs.iter().any(|held| held == d)) {
            dirs.push(dir.to_path_buf());
        }
    }
    dirs
}

/// The value of each of `flags` in `args`, `--flag VALUE` or `--flag=VALUE`.
fn values<'a>(args: &'a [String], flags: &'a [&str]) -> impl Iterator<Item = &'a str> + 'a {
    args.iter().enumerate().filter_map(move |(i, word)| {
        flags.iter().find_map(|flag| match word.strip_prefix(flag) {
            Some("") => args.get(i + 1).map(String::as_str),
            Some(rest) => rest.strip_prefix('='),
            None => None,
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(line: &str) -> Vec<String> {
        line.split_whitespace().map(String::from).collect()
    }

    /// The unit runs the command line with its secrets as credentials, the
    /// bind of a low port alone, and its memory bounded; no secret path is
    /// a word of ExecStart.
    #[test]
    fn the_unit_runs_the_command_line_with_its_secrets_as_credentials() {
        let line = "relay serve --print-unit --listen 0.0.0.0:443 --acme a.example --mint anyone \
                    --token-secret forward=/etc/relay/mint-forward --token-secret=iroh=/etc/relay/mint-iroh \
                    --derp-keys /var/lib/podssh-relay/derp-keys --derp-keys-token /etc/relay/derp-keys-token \
                    --usage /srv/relay/usage.json";
        let text = unit(&words(line), Path::new("/usr/local/bin/podssh")).unwrap();
        let exec = text.lines().find(|l| l.starts_with("ExecStart=")).unwrap();
        assert!(exec.starts_with("ExecStart=/usr/local/bin/podssh relay serve --listen 0.0.0.0:443"), "{exec}");
        assert!(!exec.contains("--print-unit") && !exec.contains("/etc/relay") && !exec.contains("-secret"), "{exec}");
        assert!(
            exec.contains("--derp-keys /var/lib/podssh-relay/derp-keys") && !exec.contains("--derp-keys-token"),
            "{exec}"
        );
        for want in [
            "\"PODSSH_TOKEN_SECRET_FORWARD=/run/credentials/podssh-relay.service/token-forward\"",
            "\"PODSSH_TOKEN_SECRET_IROH=/run/credentials/podssh-relay.service/token-iroh\"",
            "\"PODSSH_DERP_KEYS_TOKEN=/run/credentials/podssh-relay.service/derp-keys-token\"",
        ] {
            assert!(text.lines().any(|l| l == format!("Environment={want}")), "{want}:\n{text}");
        }
        for want in [
            "LoadCredential=token-forward:/etc/relay/mint-forward",
            "LoadCredential=token-iroh:/etc/relay/mint-iroh",
            "LoadCredential=derp-keys-token:/etc/relay/derp-keys-token",
            "DynamicUser=yes",
            "StateDirectory=podssh-relay",
            "CapabilityBoundingSet=CAP_NET_BIND_SERVICE",
            "AmbientCapabilities=CAP_NET_BIND_SERVICE",
            "MemoryMax=640M",
            "NoNewPrivileges=yes",
            "ReadWritePaths=-/srv/relay",
            "Restart=always",
        ] {
            assert!(text.lines().any(|l| l == want), "{want}:\n{text}");
        }
        assert!(text.contains("PODSSH_CACHE_DIR=/var/lib/podssh-relay"), "{text}");
    }

    /// A port of 1024 and above keeps no capability; a secret by a relative
    /// path, and a command line with no listener, are refused.
    #[test]
    fn a_high_port_keeps_no_capability_and_a_wrong_line_is_refused() {
        let text =
            unit(&words("relay serve --listen 127.0.0.1:8443 --cert c --key k"), Path::new("/bin/podssh")).unwrap();
        assert!(text.lines().any(|l| l == "CapabilityBoundingSet="), "{text}");
        for bad in ["relay serve --listen 0.0.0.0:443 --token-secret forward=rel/x", "relay serve --cert c"] {
            let refused = unit(&words(bad), Path::new("/bin/podssh")).unwrap_err();
            assert_eq!(refused.code, crate::exit_codes::EXIT_USAGE, "{bad}");
        }
    }
}
