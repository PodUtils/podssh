//! `--derp-keys-url URL` of `podssh relay serve` (T-1133): the node keys
//! that DERP admits, from a deployment's allowlist (the ts Worker's
//! `/v1/middleware/derp-keys`), in place of a file that its owner edits.
//! The answer is the `--derp-keys` format, one `nodekey:HEX` a line; each
//! one that parses is written whole to the file of `--derp-keys` (a new file
//! renamed over it), which DERP reads at each login and a restart reads
//! first. The URL is asked each [`EVERY`] through the host's proxy, with the
//! bearer token of `--derp-keys-token FILE`, else of the file that
//! `PODSSH_DERP_KEYS_TOKEN` names (read again for each ask, never said),
//! 1 MiB at most, no redirect, with the ETag of the last answer: a
//! 304 keeps the copy fresh. A 200 is the list, also with no key (the
//! Worker's allowlist missing or malformed: DERP refuses every node, as the
//! Worker does), said loudly with its `X-Allowlist-State`, which `/health`
//! shows. Until the first answer is written DERP admits nobody; any other
//! answer (503 when the Worker cannot read its list, 401, 403, 429) or a
//! failed fetch keeps the copy, which DERP takes for [`STALE`] after its
//! last good answer and then no more (the Worker's own grace); a
//! `Retry-After` delays the next ask.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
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
/// The longest wait that a `Retry-After` asks for which is taken.
const RETRY_MOST: Duration = Duration::from_secs(600);

/// What one ask gave: a new list, or the same as the copy's (304).
#[derive(Debug, PartialEq, Eq)]
enum Asked {
    /// A 200, written: its keys and its state (`ok`, `missing`, ...).
    Listed(usize, String),
    /// A 304: the copy holds, and is fresh again.
    Same,
}

/// A failed ask, and how long its server asked to wait.
struct Failed {
    why: String,
    retry: Option<Duration>,
}

impl From<String> for Failed {
    fn from(why: String) -> Failed {
        Failed { why, retry: None }
    }
}

/// Where the list comes from, and where it is kept.
pub(super) struct Fetch {
    url: Url,
    /// The URL as the lines name it: its host alone.
    shown: String,
    token: PathBuf,
    file: PathBuf,
    trust: Trust,
    /// The ETag of the last 200, for `If-None-Match`.
    etag: Mutex<Option<String>>,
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
    let trust = crate::pairs::trust(ca_file);
    Ok(Some(Fetch { url, shown, token, file: file.into(), trust, etag: Mutex::new(None) }))
}

/// The bearer token in `path`: its first line, trimmed; never said. Read at
/// the start and at each ask, with no wait at the open and a secret file's
/// bound (T-1239).
pub(super) fn bearer(path: &std::path::Path) -> Result<Zeroizing<String>, String> {
    let bytes = super::files::secret_bytes(path, crate::secret_file::MOST)
        .map_err(|why| format!("--derp-keys-token: {why}"))?;
    // Bytes that are no text hold no token: the check below says so.
    let text = std::str::from_utf8(&bytes).unwrap_or_default();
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
                let mut wait = EVERY;
                match self.once().await {
                    Ok(Asked::Listed(n, state)) => {
                        let now = Some((n, state.clone()));
                        if held != now || failing {
                            say(&listed_line(n, &state, &self.shown, &self.file));
                        }
                        (held, failing) = (now, false);
                    }
                    Ok(Asked::Same) => {
                        if failing {
                            say(&format!("DERP: the list of {} is the copy's again, kept fresh", self.shown));
                        }
                        failing = false;
                    }
                    Err(failed) => {
                        if !failing {
                            say(&format!("DERP: the list of {}: {}; {}", self.shown, failed.why, self.kept()));
                        }
                        failing = true;
                        wait = failed.retry.map_or(EVERY, |asked| asked.clamp(EVERY, RETRY_MOST));
                    }
                }
                tokio::time::sleep(wait).await;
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

    /// One ask: the list written, or the copy kept fresh, or why neither.
    async fn once(&self) -> Result<Asked, Failed> {
        let token = bearer(&self.token)?;
        let client = podssh_ws::client::getter(&ProxyChoice::FromEnvironment);
        let mut request = pod_proxy::client::Request::new("GET", self.url.full())
            .header("Authorization", format!("Bearer {}", token.as_str()))
            .header("Accept", "text/plain")
            .trust(self.trust.clone())
            .max_body(MOST)
            .timeout(ASK_WAIT)
            .redirects(0);
        let held = self.etag.lock().unwrap_or_else(|e| e.into_inner()).clone();
        // The tag of the copy on disk only: a copy that went has no tag.
        if let Some(tag) = held.filter(|_| self.file.is_file()) {
            request = request.header("If-None-Match", tag);
        }
        let answer = client.send(request).await.map_err(|failure| {
            // The failure names the host and the step, never the path.
            podssh_ws::text::one_line(&failure.chain()).replace(self.url.target(), "/...")
        })?;
        match answer.status {
            200 => {}
            304 => {
                touch(&self.file)?;
                return Ok(Asked::Same);
            }
            status => {
                let retry = answer.header("retry-after").and_then(|s| s.trim().parse().ok()).map(Duration::from_secs);
                let why = format!("HTTP {status} {}", answer.reason);
                return Err(Failed { why, retry });
            }
        }
        let state = state_of(answer.header("x-allowlist-state"));
        let etag = answer.header("etag").map(str::to_string);
        let text = String::from_utf8(answer.body).map_err(|_| "the answer is not UTF-8".to_string())?;
        let keys = podssh_relay::serve::derp::parse_keys(&text).map_err(|why| format!("the answer: {why}"))?;
        write_whole(&self.file, text.as_bytes())?;
        *self.etag.lock().unwrap_or_else(|e| e.into_inner()) = etag.filter(|tag| tag.len() <= 256);
        podssh_relay::serve::derp::set_list_state(&state, keys.len());
        Ok(Asked::Listed(keys.len(), state))
    }
}

/// The state of a list as the Worker names it (`ok`, `missing`,
/// `malformed`): a short word of letters, else `unknown`; `ok` where the
/// answer names none.
fn state_of(header: Option<&str>) -> String {
    match header.map(str::trim) {
        None => "ok".into(),
        Some(word) if (1..=32).contains(&word.len()) && word.bytes().all(|b| b.is_ascii_alphabetic()) => {
            word.to_ascii_lowercase()
        }
        Some(_) => "unknown".into(),
    }
}

/// The line of a list written: loud where it holds no key, as DERP then
/// refuses every node.
fn listed_line(n: usize, state: &str, shown: &str, file: &std::path::Path) -> String {
    match n {
        0 => format!(
            "DERP: warning: the list of {shown} holds no key (allowlist {state}): DERP refuses every node, as the \
             deployment does; kept in {}",
            file.display()
        ),
        n => format!("DERP: {n} node keys from {shown} (allowlist {state}), kept in {}", file.display()),
    }
}

/// The copy's time of the last good answer, now: a 304 says it holds.
fn touch(file: &std::path::Path) -> Result<(), String> {
    let said = |e: std::io::Error| format!("{}: {}", file.display(), podssh_ws::text::said(&e));
    let opened = std::fs::OpenOptions::new().write(true).open(file).map_err(said)?;
    opened.set_modified(SystemTime::now()).map_err(said)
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

    /// The state of an answer is a short word, `ok` with none; the line of
    /// a list of no key says that DERP refuses every node.
    #[test]
    fn the_state_and_the_line_of_a_list() {
        assert_eq!(state_of(None), "ok");
        assert_eq!(state_of(Some(" Missing ")), "missing");
        for odd in ["", "ok\r\nX: y", "a-b", &"x".repeat(33)] {
            assert_eq!(state_of(Some(odd)), "unknown", "{odd:?}");
        }
        let file = std::path::Path::new("/var/lib/k");
        let empty = listed_line(0, "missing", "https://ts.example/...", file);
        assert!(
            empty.contains("warning") && empty.contains("allowlist missing") && empty.contains("refuses every node")
        );
        assert!(listed_line(2, "ok", "h", file).starts_with("DERP: 2 node keys from h (allowlist ok)"));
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
