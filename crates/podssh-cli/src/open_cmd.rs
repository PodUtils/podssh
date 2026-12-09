//! `podssh open URL|FILE` (T-1169), typed in the shell of a `podssh ssh --allow-open` session, or
//! set as `BROWSER` there: a link or a file of this host that opens on the client. The request is
//! one private OSC on the process's terminal (`podssh_ssh::open_wire`), which the session's near
//! end reads out of the output; nothing connects, listens or starts here. No answer comes back, so
//! the line says that the client was asked, not that it opened.

use std::io::Write;

use clap::ArgMatches;
use podssh_ssh::open_wire::{self, Ask};

use crate::exit_codes::EXIT_USAGE;
use crate::exitmap::sysexits::{EX_DATAERR, EX_NOINPUT, EX_UNAVAILABLE};

/// The arguments of `podssh open`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OpenArgs {
    pub what: Option<String>,
    pub refused: Vec<(String, &'static str, &'static str)>,
}

impl OpenArgs {
    pub fn from_matches(m: &ArgMatches, refused: Vec<(String, &'static str, &'static str)>) -> Self {
        OpenArgs { what: m.get_one::<String>("what").cloned(), refused }
    }
}

/// What the word names, before this host's files are looked at.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Word {
    Url(String),
    Path(String),
}

/// `%XX` of a `file:` URL's path; `None` for a bad escape or bytes that are not UTF-8.
fn unescape(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] == b'%' {
            let hex = std::str::from_utf8(bytes.get(at + 1..at + 3)?).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            at += 3;
        } else {
            out.push(bytes[at]);
            at += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// The word as a URL or a path, or the line of a usage error: http and https URLs that the client
/// would open, `file:` URLs of this host, and plain paths; any other scheme is refused here too.
fn classify(word: &str) -> Result<Word, String> {
    let lower = word.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        open_wire::target(word)?;
        return Ok(Word::Url(word.to_string()));
    }
    if lower.starts_with("file://") {
        let rest = &word[7..];
        let path = rest.strip_prefix("localhost").unwrap_or(rest);
        if !path.starts_with('/') {
            return Err("a file: URL of this host has an empty host, as file:///PATH".into());
        }
        return unescape(path).map(Word::Path).ok_or_else(|| "the file: URL has a bad % escape".to_string());
    }
    if word.contains("://") {
        let scheme = word.split("://").next().unwrap_or("");
        return Err(format!("the scheme {scheme:?} is not opened; give an http or https URL, or a file"));
    }
    if word.is_empty() {
        return Err("give a URL or a file: podssh open URL | FILE".into());
    }
    Ok(Word::Path(word.to_string()))
}

/// The request, or the exit code and the line of why there is none: a path must be a regular file
/// that this user can read, named in full.
fn request(word: &str) -> Result<Ask, (i32, String)> {
    match classify(word).map_err(|line| (EXIT_USAGE, line))? {
        Word::Url(url) => Ok(Ask::Url(url)),
        Word::Path(path) => {
            let full = std::fs::canonicalize(&path)
                .map_err(|e| (EX_NOINPUT, format!("{path}: {}", podssh_ws::text::said(&e))))?;
            if !std::fs::metadata(&full).is_ok_and(|m| m.is_file()) {
                return Err((EX_NOINPUT, format!("{path}: not a regular file")));
            }
            let text = full.to_str().ok_or((EX_DATAERR, format!("{path}: the name is not UTF-8")))?;
            if text.len() > open_wire::MAX_TEXT {
                return Err((EXIT_USAGE, format!("{path}: the name is longer than {} bytes", open_wire::MAX_TEXT)));
            }
            Ok(Ask::File(text.to_string()))
        }
    }
}

/// tmux passes a sequence in `ESC P tmux ; ... ESC \` to the terminal with each `ESC` doubled, where
/// its `allow-passthrough` is on; and drops the bare sequence.
fn tmux_wrap(bytes: &[u8]) -> Vec<u8> {
    let mut out = b"\x1bPtmux;".to_vec();
    for &b in bytes {
        out.push(b);
        if b == 0x1b {
            out.push(0x1b);
        }
    }
    out.extend_from_slice(b"\x1b\\");
    out
}

/// The terminal that the shell is on: the controlling one, whatever stdout is.
fn terminal() -> std::io::Result<Box<dyn Write>> {
    #[cfg(unix)]
    {
        Ok(Box::new(std::fs::OpenOptions::new().write(true).open("/dev/tty")?))
    }
    #[cfg(not(unix))]
    {
        if podssh_ssh::terminal::stdout_is_terminal() {
            Ok(Box::new(std::io::stdout()))
        } else {
            Err(std::io::Error::other("stdout is no terminal"))
        }
    }
}

pub fn run(args: &OpenArgs, err: &mut dyn Write) -> i32 {
    let word = args.what.as_deref().unwrap_or("");
    let ask = match request(word) {
        Ok(ask) => ask,
        Err((code, line)) => {
            let _ = writeln!(err, "podssh open: {line}");
            return code;
        }
    };
    let mut bytes = open_wire::encode(&ask);
    let in_tmux = std::env::var_os("TMUX").is_some_and(|v| !v.is_empty());
    if in_tmux {
        bytes = tmux_wrap(&bytes);
    }
    let sent = terminal().and_then(|mut tty| tty.write_all(&bytes).and_then(|()| tty.flush()));
    if let Err(e) = sent {
        let _ = writeln!(
            err,
            "podssh open: no terminal to ask the client through ({}); run it in the shell of a podssh ssh session",
            podssh_ws::text::said(&e)
        );
        return EX_UNAVAILABLE;
    }
    let what = match &ask {
        Ask::Url(url) => url.clone(),
        Ask::File(path) => path.clone(),
    };
    let tmux = if in_tmux { "; tmux drops it unless allow-passthrough is on" } else { "" };
    let _ =
        writeln!(err, "podssh open: asked the client to open {what}; it acts only in podssh ssh --allow-open{tmux}");
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The words and what they name, one table: a URL that the client can open, a path, or a
    /// usage error before any terminal is touched.
    #[test]
    fn a_word_is_a_url_a_path_or_refused() {
        let url = |u: &str| Ok(Word::Url(u.to_string()));
        let path = |p: &str| Ok(Word::Path(p.to_string()));
        let rows: Vec<(&str, Result<Word, ()>)> = vec![
            ("http://localhost:8080/cb?code=1", url("http://localhost:8080/cb?code=1")),
            ("https://example.org/login", url("https://example.org/login")),
            ("report.pdf", path("report.pdf")),
            ("/tmp/a b.txt", path("/tmp/a b.txt")),
            ("file:///tmp/a%20b.txt", path("/tmp/a b.txt")),
            ("file://localhost/tmp/a.txt", path("/tmp/a.txt")),
            ("file://other/tmp/a.txt", Err(())),
            ("file:///tmp/%zz", Err(())),
            ("http://localhost/", Err(())),
            ("ftp://example.org/", Err(())),
            ("javascript://x", Err(())),
            ("", Err(())),
        ];
        for (word, want) in rows {
            assert_eq!(classify(word).map_err(|_| ()), want, "{word:?}");
        }
    }

    /// The request of a file names it in full; a missing file and a directory are 66.
    #[test]
    fn a_path_is_named_in_full_and_must_be_a_file() {
        let dir = std::env::temp_dir().join(format!("podssh-open-cmd-{:016x}", rand::random::<u64>()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("a.txt");
        std::fs::write(&file, "x").unwrap();
        let want = std::fs::canonicalize(&file).unwrap().to_string_lossy().into_owned();
        assert_eq!(request(file.to_str().unwrap()).ok(), Some(Ask::File(want)));
        assert_eq!(request(dir.join("none").to_str().unwrap()).unwrap_err().0, 66);
        assert_eq!(request(dir.to_str().unwrap()).unwrap_err().0, 66);
        assert_eq!(request("ftp://x/").unwrap_err().0, 64);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn tmux_gets_the_sequence_with_each_escape_doubled() {
        let wrapped = tmux_wrap(b"\x1b]7502;x\x1b\\");
        assert_eq!(wrapped, b"\x1bPtmux;\x1b\x1b]7502;x\x1b\x1b\\\x1b\\");
    }

    /// With no argument, one line and 64, nothing written to a terminal.
    #[test]
    fn no_word_is_a_usage_error() {
        let mut err = Vec::new();
        assert_eq!(run(&OpenArgs::default(), &mut err), 64);
        assert!(String::from_utf8_lossy(&err).contains("podssh open URL | FILE"));
    }
}
