//! A lease of one use for one relay host (T-1202): `--lease-file FILE` or
//! `PODSSH_LEASE_FILE`. The file is read as each secret file is read
//! ([`crate::secret_file`]), its form is checked, and its text goes to the
//! relay client's settings, which send it in `X-Relay-Lease` in the place of
//! each token, to the lease's own relay host alone. A lease is a credential:
//! no line here holds a byte of it, and it is never in argv.

use std::path::Path;

use crate::relay_settings::Refusal;
use crate::secret_file;

/// The variable of the lease file, as `--lease-file`, which wins.
pub const ENV: &str = "PODSSH_LEASE_FILE";

/// Give the process the lease in `flag`'s file, else in the file that
/// `env` (the value of [`ENV`]) names; none of them leaves what an earlier
/// call gave. A file that podssh cannot use is a configuration error (78),
/// as each secret file is; an empty variable is no value.
pub fn install(flag: Option<&str>, env: Option<String>) -> Result<(), Refusal> {
    let from_flag = flag.is_some();
    let Some(path) = flag.map(String::from).or_else(|| env.filter(|v| !v.trim().is_empty())) else {
        return Ok(());
    };
    let source = secret_file::source("--lease-file", ENV, from_flag);
    let text = text_of(Path::new(&path)).map_err(|why| Refusal::config(secret_file::refused(source, &why)))?;
    podssh_relay::context::give_lease(Some(text));
    Ok(())
}

/// The lease in the file, trimmed, when its form is one; else the one line
/// of why not, which names the file and never a byte of it.
fn text_of(path: &Path) -> Result<String, String> {
    let text = secret_file::read(path)?;
    let text = text.trim().to_string();
    podssh_relay::lease::Lease::read(&text).map_err(|_| format!("{} holds no relay lease", path.display()))?;
    Ok(text)
}

// Its one test sets a file's mode, which Windows has not.
#[cfg(all(test, unix))]
#[path = "lease_file_tests.rs"]
mod tests;
