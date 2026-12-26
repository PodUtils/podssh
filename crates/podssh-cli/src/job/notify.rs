//! The hook of `podssh job events --notify-url URL` (T-1171): one POST to
//! the URL each time the job's state becomes `blocked`. A webhook gets the
//! `status` event as JSON; an ntfy server (a host whose first label is
//! `ntfy`) gets ntfy's text form, a title and a line. The POST goes through
//! `HTTPS_PROXY` as the run's other requests do, with a limit of
//! [`WAIT`], and once more when it failed. The URL may hold a secret (a
//! token, a topic): no line of podssh shows more than its scheme and host.

use std::time::Duration;

use podssh_ws::ProxyChoice;
use serde_json::Value;

/// The limit of one POST.
pub const WAIT: Duration = Duration::from_secs(5);
/// The most of an answer that is read: only its status matters.
const MOST: usize = 4096;
/// The longest URL taken.
const URL_MOST: usize = 2048;

/// A URL that `--notify-url` takes: `http` or `https`, a host, no control
/// character or space, [`URL_MOST`] bytes at most.
pub fn check(url: &str) -> Result<(), String> {
    check_as("--notify-url", url)
}

/// [`check`] with the name of where the URL came from, which a refusal says
/// in the place of the URL.
fn check_as(source: &str, url: &str) -> Result<(), String> {
    let bad = |why: &str| Err(format!("{source}: {why}"));
    if url.len() > URL_MOST || url.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return bad(&format!("give one URL of {URL_MOST} bytes at most, with no space or control character"));
    }
    match host_of(url) {
        Some(_) => Ok(()),
        None => bad("give an http:// or https:// URL with a host"),
    }
}

/// The variable that holds the hook's URL (T-1186): argv shows a flag's
/// value to every user of the host, a variable's value to the user alone.
pub const URL_ENV: &str = "PODSSH_NOTIFY_URL";

/// The hook's URL from its three sources (T-1186), in this order: the flag
/// `--notify-url` (`flag`, already checked), the first line of the secret
/// file of `--notify-url-file` (`file`), the variable (`var`, unset when
/// blank). The refusal is a line and an exit code (78: a file or a variable
/// is a setting); it names the file or the variable, never the URL.
pub fn resolve(flag: Option<&str>, file: Option<&str>, var: Option<String>) -> Result<Option<String>, (String, i32)> {
    if let Some(url) = flag {
        return Ok(Some(url.to_string()));
    }
    let config = crate::secret_file::EXIT;
    if let Some(path) = file {
        let source = "--notify-url-file";
        let text = crate::secret_file::read(std::path::Path::new(path))
            .map_err(|why| (crate::secret_file::refused(source, &why), config))?;
        let url = text.lines().next().unwrap_or_default().trim();
        if url.is_empty() {
            return Err((format!("{source}: {path} holds no URL on its first line"), config));
        }
        check_as(source, url).map_err(|why| (format!("{why} (in {path})"), config))?;
        return Ok(Some(url.to_string()));
    }
    let Some(url) = var.map(|v| v.trim().to_string()).filter(|v| !v.is_empty()) else { return Ok(None) };
    check_as(URL_ENV, &url).map_err(|why| (why, config))?;
    Ok(Some(url))
}

/// The scheme and the host (with its port) of `url`: what a line may show.
pub fn shown(url: &str) -> String {
    let scheme = if url.starts_with("http://") { "http" } else { "https" };
    host_of(url).map_or_else(|| "the notification URL".to_string(), |host| format!("{scheme}://{host}"))
}

/// The authority of `url` without any userinfo; `None` for a URL that is
/// not `http(s)://` with a host.
fn host_of(url: &str) -> Option<&str> {
    let rest = url.strip_prefix("https://").or_else(|| url.strip_prefix("http://"))?;
    let authority = rest.split(['/', '?', '#']).next()?;
    let host = authority.rsplit_once('@').map_or(authority, |(_, host)| host);
    (!host.is_empty() && !host.starts_with(':')).then_some(host)
}

/// Whether `url` names an ntfy server: its host's first label is `ntfy`.
pub fn is_ntfy(url: &str) -> bool {
    let host = host_of(url).unwrap_or_default();
    let name = host.rsplit_once(':').filter(|(_, port)| port.bytes().all(|b| b.is_ascii_digit())).map_or(host, |h| h.0);
    name.split('.').next().is_some_and(|label| label.eq_ignore_ascii_case("ntfy"))
}

/// What is posted for `event` (a `status` event of the stream): the body and
/// its content type.
pub fn body(event: &Value, ntfy: bool) -> (String, &'static str) {
    if ntfy {
        let (job, host) = (event["job"].as_str().unwrap_or("?"), event["host"].as_str().unwrap_or("?"));
        return (format!("job {job} on {host} is blocked and waits for you"), "text/plain");
    }
    (event.to_string(), "application/json")
}

/// A failure's words with the URL taken out: pod-proxy's failure names the
/// URL without its query, and its path may be the secret.
pub fn scrub(text: &str, url: &str) -> String {
    let mut text = podssh_ws::text::one_line(text);
    let bare = url.split(['?', '#']).next().unwrap_or(url);
    let path = host_of(url).and_then(|host| bare.split_once(host)).map(|(_, path)| path).unwrap_or_default();
    for secret in [url, bare] {
        text = text.replace(secret, &shown(url));
    }
    if path.len() > 1 {
        text = text.replace(path, "/...");
    }
    text
}

/// One POST of `event` to `url`, within [`WAIT`]: `Ok` for a 2xx answer.
async fn post(url: &str, event: &Value, proxy: &ProxyChoice) -> Result<(), String> {
    let (body, kind) = body(event, is_ntfy(url));
    let mut request = pod_proxy::client::Request::new("POST", url)
        .body(body.into_bytes())
        .header("Content-Type", kind)
        .max_body(MOST)
        .timeout(WAIT)
        .redirects(0);
    if is_ntfy(url) {
        request = request.header("Title", "podssh job").header("Priority", "high");
    }
    match podssh_ws::client::getter(proxy).send(request).await {
        Ok(answer) if (200..300).contains(&answer.status) => Ok(()),
        Ok(answer) => Err(format!("HTTP {}", answer.status)),
        Err(failure) => Err(scrub(&failure.chain(), url)),
    }
}

/// The hook for `event`: a POST, and once more when it failed; the line that
/// says why when both failed. Never more than 2 x [`WAIT`].
pub async fn fire(url: &str, event: &Value, proxy: &ProxyChoice) -> Result<(), String> {
    match post(url, event, proxy).await {
        Ok(()) => Ok(()),
        Err(_) => post(url, event, proxy).await,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// One table: which URLs are taken, what a line may show of each, and
    /// which are ntfy's.
    #[test]
    fn a_url_is_checked_shown_with_its_host_alone_and_told_ntfy_by_its_host() {
        #[rustfmt::skip]
        let rows: &[(&str, bool, &str, bool)] = &[
            ("https://hooks.example.org/T0/B1/secret", true, "https://hooks.example.org", false),
            ("http://u:pw@127.0.0.1:8080/x?token=1", true, "http://127.0.0.1:8080", false),
            ("https://ntfy.sh/my-topic", true, "https://ntfy.sh", true),
            ("https://ntfy.example.org:8443/t", true, "https://ntfy.example.org:8443", true),
            ("https://notntfy.sh/t", true, "https://notntfy.sh", false),
            ("ftp://example.org/x", false, "the notification URL", false),
            ("https:///x", false, "the notification URL", false),
            ("https://", false, "the notification URL", false),
            ("https://a b/x", false, "https://a", false),
            ("example.org", false, "the notification URL", false),
        ];
        for (url, taken, line, ntfy) in rows {
            assert_eq!(check(url).is_ok(), *taken, "{url}");
            if *taken {
                assert_eq!(shown(url), *line, "{url}");
                assert_eq!(is_ntfy(url), *ntfy, "{url}");
            }
        }
        assert!(check(&format!("https://e.org/{}", "a".repeat(URL_MOST))).is_err(), "too long");
        assert!(check("https://e.org/\u{1b}[31m").is_err(), "a control character");
    }

    /// T-1186: the URL from the flag, the file, then the variable; each
    /// refusal is 78, names the file or the variable, and never the URL.
    #[test]
    fn the_url_comes_from_the_flag_the_file_or_the_variable() {
        use std::io::Write;
        let dir = std::env::temp_dir().join(format!("podssh-notify-{}-{}", std::process::id(), line!()));
        std::fs::create_dir_all(&dir).unwrap();
        let make = |name: &str, text: &str, mode: u32| {
            let path = dir.join(name);
            std::fs::File::create(&path).unwrap().write_all(text.as_bytes()).unwrap();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode)).unwrap();
            }
            let _ = mode;
            path.display().to_string()
        };
        let secret = "https://hooks.example.org/T0/secret";
        let good = make("good", &format!("{secret}\nsecond line\n"), 0o600);
        let empty = make("empty", "\n", 0o600);
        let bad = make("bad", "ftp://hooks.example.org/T0/secret\n", 0o600);
        #[cfg(unix)]
        let open = make("open", &format!("{secret}\n"), 0o644);
        let missing = dir.join("missing").display().to_string();
        let env = |v: &str| Some(v.to_string());
        let (flag, other) = ("https://e.org/flag", "https://e.org/var");
        // (flag, file, variable, the URL taken or the words of the refusal)
        type Case<'a> = (Option<&'a str>, Option<&'a str>, Option<String>, Option<&'a str>);
        let ok: &[Case] = &[
            (Some(flag), Some(&good), env(other), Some(flag)),
            (None, Some(&good), env(other), Some(secret)),
            (None, None, env(other), Some(other)),
            (None, None, env("  "), None),
            (None, None, None, None),
        ];
        for (f, file, var, want) in ok {
            assert_eq!(resolve(*f, *file, var.clone()), Ok(want.map(str::to_string)), "{f:?} {file:?} {var:?}");
        }
        let refused: &[(Option<&str>, Option<String>, &str)] = &[
            (Some(&missing), None, "--notify-url-file"),
            (Some(&empty), None, "no URL on its first line"),
            (Some(&bad), None, "http:// or https://"),
            (None, env("ftp://e.org/x"), "PODSSH_NOTIFY_URL: give an http"),
            (None, env("https://e.org/a b"), "PODSSH_NOTIFY_URL: give one URL"),
            #[cfg(unix)]
            (Some(&open), None, "--notify-url-file"),
        ];
        for (file, var, says) in refused {
            let (why, code) = resolve(None, *file, var.clone()).expect_err("a refusal");
            assert_eq!(code, 78, "{why}");
            assert!(why.contains(says), "{says}: {why}");
            for hidden in ["secret", "T0", "e.org/a b"] {
                assert!(!why.contains(hidden), "{hidden}: {why}");
            }
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A webhook gets the event; ntfy gets a line of text with the job and
    /// the host and nothing of the URL.
    #[test]
    fn the_body_is_the_event_or_ntfys_text() {
        let event = json!({ "schema": 1, "event": "status", "job": "abcd1234", "host": "web1", "state": "blocked" });
        let (text, kind) = body(&event, false);
        assert_eq!((kind, serde_json::from_str::<Value>(&text).unwrap()), ("application/json", event.clone()));
        let (text, kind) = body(&event, true);
        assert_eq!(kind, "text/plain");
        assert_eq!(text, "job abcd1234 on web1 is blocked and waits for you");
    }

    /// A failure's line never holds the URL's path, query or credentials.
    #[test]
    fn a_failure_line_holds_no_part_of_the_url_but_its_host() {
        let url = "https://u:pw@hooks.example.org/T0/B1/secret?token=abc";
        let text = format!("POST {} failed: connection reset; /T0/B1/secret again", url.split('?').next().unwrap());
        let said = scrub(&text, url);
        for secret in ["secret", "T0/B1", "token", "pw", "abc"] {
            assert!(!said.contains(secret), "{secret}: {said}");
        }
        assert!(said.contains("connection reset"), "{said}");
    }
}
