//! `--derp-keys-url URL` of `podssh relay serve` (T-1133): the node keys
//! that DERP admits, from a deployment's allowlist (the ts Worker's
//! `/v1/middleware/derp-keys`), in place of a file that its owner edits.
//! The answer is the `--derp-keys` format, one `nodekey:HEX` a line; each
//! one that parses is written whole to the file of `--derp-keys` (a new file
//! renamed over it), which DERP reads at each login and a restart reads
//! first. The URL is asked each [`EVERY`] through the host's proxy, with the
//! bearer token of `--derp-keys-token FILE`, else of the file that
//! `PODSSH_DERP_KEYS_TOKEN` names (read again for each ask, never said), 1 MiB at most, no redirect. Until the first answer is written DERP
//! admits nobody; a fetch that fails keeps the copy, which DERP takes for
//! [`STALE`] after its last write and then no more (the Worker's own grace).

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use podssh_ws::{ProxyChoice, Trust};
use zeroize::Zeroizing;

use super::keys_url::Url;
use super::ServeArgs;
use crate::relay_settings::Refusal;

/// How often the list is asked for.
pub const EVERY: Duration = Duration::from_secs(60);
/// How long DERP takes the copy after its last write.
pub const STALE: Duration = Duration::from_secs(30 * 86_400);
/// The largest list read: 64 KiB is about 900 keys.
const MOST: usize = 1 << 20;
/// Bound on one ask, its TLS and its answer.
const ASK_WAIT: Duration = Duration::from_secs(20);

/// Where the list comes from, and where it is kept.
pub(super) struct Fetch {
    url: Url,
    /// The URL as the lines name it: its host alone.
    shown: String,
    token: PathBuf,
    file: PathBuf,
    trust: Trust,
}

/// The fetch of `s`: none with no `--derp-keys-url`; a URL with no token
/// file or no `--derp-keys` file to keep its copy in is a usage error (64),
/// and a token file that cannot be read now stops the start (78).
pub(super) fn of(s: &ServeArgs, ca_file: Option<&str>) -> Result<Option<Fetch>, Refusal> {
    of_env(s, ca_file, |key| std::env::var(key).ok())
}

/// [`of`], with the variables of `env`.
fn of_env(
    s: &ServeArgs,
    ca_file: Option<&str>,
    env: impl Fn(&str) -> Option<String>,
) -> Result<Option<Fetch>, Refusal> {
    let by_env = env(super::secrets::DERP_TOKEN_VAR)
        .filter(|file| !file.is_empty())
        .or_else(|| super::secrets::credential(super::secrets::DERP_TOKEN_CREDENTIAL, &env))
        .filter(|_| s.derp_keys_url.is_some());
    let token = s.derp_keys_token.clone().or(by_env);
    let (url, token, file) = match (s.derp_keys_url.as_deref(), token.as_deref(), s.derp_keys.as_deref()) {
        (None, None, _) => return Ok(None),
        (Some(url), Some(token), Some(file)) => (url, token, file),
        (None, Some(_), _) => return Err(Refusal::usage("--derp-keys-token goes with --derp-keys-url URL")),
        (Some(_), None, _) => {
            return Err(Refusal::usage(
                "--derp-keys-url needs --derp-keys-token FILE (or PODSSH_DERP_KEYS_TOKEN), the bearer token of the URL",
            ))
        }
        (Some(_), Some(_), None) => {
            return Err(Refusal::usage(
                "--derp-keys-url keeps its list in --derp-keys FILE, which DERP reads at each login and a restart reads first",
            ))
        }
    };
    if !url.get(..8).is_some_and(|s| s.eq_ignore_ascii_case("https://")) {
        return Err(Refusal::usage(
            "--derp-keys-url: the list of node keys is fetched over TLS alone: give its https:// URL",
        ));
    }
    let url = Url::parse(url).map_err(|why| Refusal::usage(format!("--derp-keys-url: {why}")))?;
    let token = PathBuf::from(token);
    bearer(&token).map_err(Refusal::config)?;
    super::files::writable("--derp-keys", file)?;
    let shown = url.shown();
    Ok(Some(Fetch { url, shown, token, file: file.into(), trust: crate::pairs::trust(ca_file) }))
}

/// The bearer token in `path`: its first line, trimmed; never said.
fn bearer(path: &std::path::Path) -> Result<Zeroizing<String>, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("--derp-keys-token: {}", podssh_ws::text::file_said(path, &e)))?;
    let token = Zeroizing::new(text.lines().next().unwrap_or_default().trim().to_string());
    if token.is_empty() || token.bytes().any(|b| b <= b' ' || b >= 0x7f) {
        return Err(format!(
            "--derp-keys-token {}: no token, or a token with a space or a byte past ASCII",
            path.display()
        ));
    }
    Ok(token)
}

impl Fetch {
    /// DERP turned on for the copy of the list: the words of the start's line.
    pub(super) fn enable(&self) -> Result<String, Refusal> {
        let listed = podssh_relay::serve::derp::enable_fetched(&self.file, STALE)
            .map_err(|why| Refusal::config(format!("--derp-keys {why}")))?;
        let copy = match listed {
            Some(n) => format!("the copy of {n} keys in {} until the first answer", self.file.display()),
            None => format!("nobody until the first answer is written to {}", self.file.display()),
        };
        Ok(format!(
            ", DERP at /derp for the node keys of {}, asked each {} s ({copy}; a copy older than {} days admits nobody)",
            self.shown,
            EVERY.as_secs(),
            STALE.as_secs() / 86_400
        ))
    }

    /// Ask for the list now, and each [`EVERY`] after, in the runtime that
    /// runs the role; a line to `say` at the first answer, at each change of
    /// the count, and at the first failure of a run of them.
    pub(super) fn start(self, say: Arc<dyn Fn(&str) + Send + Sync>) {
        tokio::spawn(async move {
            let (mut held, mut failing) = (None, false);
            loop {
                match self.once().await {
                    Ok(n) => {
                        if held != Some(n) || failing {
                            say(&format!("DERP: {} node keys from {}, kept in {}", n, self.shown, self.file.display()));
                        }
                        (held, failing) = (Some(n), false);
                    }
                    Err(why) => {
                        if !failing {
                            say(&format!("DERP: the list of {}: {why}; {}", self.shown, self.kept()));
                        }
                        failing = true;
                    }
                }
                tokio::time::sleep(EVERY).await;
            }
        });
    }

    /// What DERP reads while the URL fails: the age of its copy, or nobody.
    fn kept(&self) -> String {
        let written = std::fs::metadata(&self.file).and_then(|m| m.modified());
        match written.ok().and_then(|at| SystemTime::now().duration_since(at).ok()) {
            Some(age) if age <= STALE => format!("the copy of {} min ago stays", age.as_secs() / 60),
            Some(_) => "the copy is past its grace, and DERP admits nobody".into(),
            None => "no copy yet, and DERP admits nobody".into(),
        }
    }

    /// One ask: the number of keys written, or why none were.
    async fn once(&self) -> Result<usize, String> {
        let token = bearer(&self.token)?;
        let client = podssh_ws::client::getter(&ProxyChoice::FromEnvironment);
        let request = pod_proxy::client::Request::new("GET", self.url.full())
            .header("Authorization", format!("Bearer {}", token.as_str()))
            .header("Accept", "text/plain")
            .trust(self.trust.clone())
            .max_body(MOST)
            .timeout(ASK_WAIT)
            .redirects(0);
        let answer = client.send(request).await.map_err(|failure| {
            // The failure names the host and the step, never the path.
            podssh_ws::text::one_line(&failure.chain()).replace(self.url.target(), "/...")
        })?;
        if answer.status != 200 {
            return Err(format!("HTTP {} {}", answer.status, answer.reason));
        }
        let text = String::from_utf8(answer.body).map_err(|_| "the answer is not UTF-8".to_string())?;
        let keys = podssh_relay::serve::derp::parse_keys(&text).map_err(|why| format!("the answer: {why}"))?;
        write_whole(&self.file, text.as_bytes())?;
        Ok(keys.len())
    }
}

/// Write `bytes` to `file` whole: a new file of this process beside it,
/// renamed over it, so that a login never reads half a list.
fn write_whole(file: &std::path::Path, bytes: &[u8]) -> Result<(), String> {
    let name = file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let new = file.with_file_name(format!(".{name}.{}-{:08x}.new", std::process::id(), rand::random::<u32>()));
    let said = |e: std::io::Error| format!("{}: {}", file.display(), podssh_ws::text::said(&e));
    std::fs::write(&new, bytes).map_err(said)?;
    if let Err(e) = std::fs::rename(&new, file) {
        let _ = std::fs::remove_file(&new);
        return Err(said(e));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The flags go together, or not at all; one table of the refusals.
    #[test]
    fn the_url_needs_its_token_and_its_copy_and_tls() {
        let base = |url: Option<&str>, token: Option<&str>, keys: Option<&str>| ServeArgs {
            derp_keys_url: url.map(String::from),
            derp_keys_token: token.map(String::from),
            derp_keys: keys.map(String::from),
            ..ServeArgs::default()
        };
        let none = |_: &str| None;
        assert!(of_env(&base(None, None, Some("k")), None, none).unwrap().is_none(), "a file alone, as before");
        let url = Some("https://ts.example/v1/middleware/derp-keys");
        let table = [
            (base(url, None, Some("k")), "needs --derp-keys-token"),
            (base(None, Some("t"), Some("k")), "goes with --derp-keys-url"),
            (base(url, Some("t"), None), "keeps its list in --derp-keys"),
            (base(Some("http://ts.example/x"), Some("t"), Some("k")), "https:// URL"),
        ];
        for (s, words) in table {
            let refused = of_env(&s, None, none).err().expect(words);
            assert_eq!(refused.code, crate::exit_codes::EXIT_USAGE, "{words}");
            assert!(refused.message.contains(words), "{}", refused.message);
        }
    }

    /// The copy is written whole, over the one before.
    #[test]
    fn a_list_is_written_whole_over_the_copy() {
        let dir =
            std::env::temp_dir().join(format!("podssh-derp-keys-{}-{:08x}", std::process::id(), rand::random::<u32>()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("derp-keys");
        write_whole(&file, b"old\n").unwrap();
        write_whole(&file, b"new\n").unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), b"new\n");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "no new file is left");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
