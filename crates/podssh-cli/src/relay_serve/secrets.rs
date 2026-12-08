//! `--token-secret SCOPE=FILE` of `podssh relay serve` (T-1133): the owner's
//! secret of each scope of tokens, the `MINT_SECRET` of a deployment, so that
//! this role makes and takes the tokens of that deployment's Worker
//! (`podssh_relay::serve::tokens`). FILE holds the secret's bytes, one line
//! end after them at most; it is read once, at the start, and its bytes go
//! nowhere but into the MAC: no line names them. A scope that no flag names
//! takes the file that its variable names (`PODSSH_TOKEN_SECRET_FORWARD`,
//! `PODSSH_TOKEN_SECRET_IROH`), as the unit of `--print-unit` gives a
//! credential of systemd: a unit names no secret in its command line.

use std::path::PathBuf;

use podssh_relay::serve::tokens::{Scope, Tokens};

use crate::relay_settings::Refusal;

/// The longest secret read: a Worker's secret is a few dozen bytes.
const SECRET_MOST: u64 = 4096;

/// The variable of the file of DERP's bearer token (T-1133).
pub(super) const DERP_TOKEN_VAR: &str = "PODSSH_DERP_KEYS_TOKEN";

/// The name of the credential of systemd of DERP's bearer token.
pub(super) const DERP_TOKEN_CREDENTIAL: &str = "derp-keys-token";

/// The variable of the file of `scope`'s secret, where no flag names it.
pub(super) fn variable(scope: Scope) -> &'static str {
    match scope {
        Scope::Forward => "PODSSH_TOKEN_SECRET_FORWARD",
        Scope::Iroh => "PODSSH_TOKEN_SECRET_IROH",
    }
}

/// The name of the credential of systemd of `scope`'s secret, as the unit
/// of `--print-unit` loads it.
pub(super) fn credential_name(scope: Scope) -> String {
    format!("token-{}", scope.word())
}

/// The file `name` of the unit's credentials (`$CREDENTIALS_DIRECTORY`),
/// where it is one: the second path, where systemd set no variable (one
/// older than 250 drops `Environment=` with `%d`).
pub(super) fn credential(name: &str, env: &impl Fn(&str) -> Option<String>) -> Option<String> {
    let dir = env("CREDENTIALS_DIRECTORY").filter(|dir| !dir.is_empty())?;
    let path = std::path::Path::new(&dir).join(name);
    path.is_file().then(|| path.display().to_string())
}

/// The tokens of the role: this run's secret, and the owner's of each scope
/// that `rows` names, or that its variable of `env` names; the words of the
/// first line, empty with none.
pub(super) fn tokens(rows: &[String], env: impl Fn(&str) -> Option<String>) -> Result<(Tokens, String), Refusal> {
    let mut tokens = Tokens::random().map_err(Refusal::config)?;
    let mut named: Vec<Scope> = Vec::new();
    for row in rows {
        let words = Scope::ALL.map(Scope::word).join(" or ");
        let bad = || Refusal::usage(format!("--token-secret {row:?}: SCOPE=FILE, where SCOPE is {words}"));
        let (scope, file) = row.split_once('=').ok_or_else(bad)?;
        let scope = Scope::of(scope).ok_or_else(bad)?;
        if file.is_empty() {
            return Err(bad());
        }
        if named.contains(&scope) {
            return Err(Refusal::usage(format!("--token-secret: the scope {} is named twice", scope.word())));
        }
        tokens = tokens.with_secret(scope, read(&format!("--token-secret {}={file}", scope.word()), file)?);
        named.push(scope);
    }
    let unnamed: Vec<Scope> = Scope::ALL.into_iter().filter(|scope| !named.contains(scope)).collect();
    for scope in unnamed {
        let by_variable = env(variable(scope)).filter(|file| !file.is_empty());
        if let Some(file) = by_variable.or_else(|| credential(&credential_name(scope), &env)) {
            tokens = tokens.with_secret(scope, read(variable(scope), &file)?);
            named.push(scope);
        }
    }
    let shown = match named.as_slice() {
        [] => String::new(),
        scopes => {
            let words: Vec<&str> = scopes.iter().map(|s| s.word()).collect();
            format!(
                ", the tokens of {} under the owner's secret, as the deployment's Worker makes them",
                words.join(" and ")
            )
        }
    };
    Ok((tokens, shown))
}

/// The secret in `file`, which `flag` (a flag, or a variable) named: its
/// bytes, with one line end after them cut, as `echo` and an editor add
/// one. A file that cannot be read, an empty one and one past
/// [`SECRET_MOST`] stop the start (78).
fn read(flag: &str, file: &str) -> Result<Vec<u8>, Refusal> {
    let path = PathBuf::from(file);
    let size = std::fs::metadata(&path)
        .map_err(|e| Refusal::config(format!("{flag}: {}", podssh_ws::text::file_said(&path, &e))))?
        .len();
    if size > SECRET_MOST {
        return Err(Refusal::config(format!("{flag}: {size} bytes, more than a secret's {SECRET_MOST}")));
    }
    let mut secret = std::fs::read(&path)
        .map_err(|e| Refusal::config(format!("{flag}: {}", podssh_ws::text::file_said(&path, &e))))?;
    if secret.ends_with(b"\n") {
        secret.pop();
        if secret.ends_with(b"\r") {
            secret.pop();
        }
    }
    if secret.is_empty() {
        return Err(Refusal::config(format!("{flag}: the file holds no secret")));
    }
    Ok(secret)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file of `bytes` in a directory of its own, which goes with the value.
    struct Scratch(std::path::PathBuf, String);

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    impl std::fmt::Display for Scratch {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str(&self.1)
        }
    }

    fn scratch(name: &str, bytes: &[u8]) -> Scratch {
        let dir =
            std::env::temp_dir().join(format!("podssh-secret-{}-{:08x}", std::process::id(), rand::random::<u32>()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(name);
        std::fs::write(&path, bytes).unwrap();
        Scratch(dir, path.display().to_string())
    }

    /// A file's secret keys the scope's MAC, with its line end cut: a token
    /// made under the bytes alone is taken. One table of the refusals.
    #[test]
    fn a_secret_of_a_file_keys_its_scope_and_each_wrong_row_is_refused() {
        let file = scratch("forward", b"test-mint-secret-0123456789abcdef\r\n");
        let none = |_: &str| None;
        let (made, shown) = tokens(&[format!("forward={file}")], none).unwrap();
        assert!(shown.contains("the tokens of forward under the owner's secret"), "{shown}");
        assert!(!shown.contains("test-mint-secret"), "no secret in a line");
        // The first shared vector, of the test secret above: made of its parts,
        // as no token of the form stands whole in a tracked file.
        let mac = "1975cc64d7ab91d4190b25869c0b8b8ffe59e737f1303b24803a427635fcdad5";
        let vector = format!("ephm1.{}.forward.{mac}", 1_767_225_600_000u64);
        assert!(made.check(&vector, 1_767_225_599_999), "the shared vector");
        assert!(made.owns(Scope::Forward) && !made.owns(Scope::Iroh));
        let empty = scratch("empty", b"\n");
        let usage = crate::exit_codes::EXIT_USAGE;
        let config = crate::exitmap::sysexits::EX_CONFIG;
        let table = [
            (format!("ssh={file}"), usage, "SCOPE is forward or iroh"),
            ("forward".to_string(), usage, "SCOPE=FILE"),
            ("forward=".to_string(), usage, "SCOPE=FILE"),
            (format!("forward={empty}"), config, "holds no secret"),
            ("iroh=/nonexistent/podssh-secret".to_string(), config, "--token-secret iroh="),
        ];
        for (row, code, words) in table {
            let refused = tokens(std::slice::from_ref(&row), none).expect_err(&row);
            assert_eq!(refused.code, code, "{row}: {}", refused.message);
            assert!(refused.message.contains(words), "{row}: {}", refused.message);
        }
        let twice = tokens(&[format!("forward={file}"), format!("forward={file}")], none).err().unwrap();
        assert!(twice.message.contains("named twice"), "{}", twice.message);
        // A scope that no flag names takes its variable's file; a flag wins.
        let iroh = scratch("iroh", b"iroh-secret");
        let env = |key: &str| match key {
            "PODSSH_TOKEN_SECRET_IROH" => Some(iroh.to_string()),
            "PODSSH_TOKEN_SECRET_FORWARD" => Some("/nonexistent/flag-wins".to_string()),
            _ => None,
        };
        let (made, shown) = tokens(&[format!("forward={file}")], env).unwrap();
        assert!(made.owns(Scope::Iroh) && shown.contains("forward and iroh"), "{shown}");
        let missing =
            tokens(&[], |key: &str| (key == "PODSSH_TOKEN_SECRET_FORWARD").then(|| "/nonexistent/x".to_string()));
        assert!(missing.err().unwrap().message.starts_with("PODSSH_TOKEN_SECRET_FORWARD: "));
        // A unit's credential where systemd set no variable.
        let dir = iroh.0.display().to_string();
        std::fs::write(std::path::Path::new(&dir).join("token-forward"), b"from-a-credential\n").unwrap();
        let credentials = |key: &str| (key == "CREDENTIALS_DIRECTORY").then(|| dir.clone());
        let (made, shown) = tokens(&[], credentials).unwrap();
        assert!(made.owns(Scope::Forward) && !made.owns(Scope::Iroh), "{shown}");
    }
}
