//! Text that came from a peer, made safe to print on a terminal.
//!
//! A relay's error body, a WebSocket close reason, a proxy's status line or an
//! SSH banner can carry ESC, BEL or a bare CR, which repaint the line, ring the
//! bell or overwrite what the user is reading. Everything podssh prints from a
//! peer goes through one of these two functions, so there is one definition of
//! "safe" (a sibling project ended up with two that disagreed).

/// For a one-line message: control characters (C0, DEL, C1) and bidirectional
/// formatting characters are dropped, and every run of whitespace, line breaks
/// included, becomes one space. Leading and trailing whitespace is removed.
pub fn one_line(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut space = false;
    for c in text.chars() {
        if c.is_whitespace() {
            space = true;
        } else if c.is_control() || is_bidi_control(c) {
            continue;
        } else {
            if space && !out.is_empty() {
                out.push(' ');
            }
            space = false;
            out.push(c);
        }
    }
    out
}

/// For text that is meant to span lines (an SSH banner, a keyboard-interactive
/// instruction): CR LF and a lone CR become LF, tabs stay, and every other
/// control or bidirectional formatting character is dropped.
pub fn multi_line(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                out.push('\n');
            }
            '\n' | '\t' => out.push(c),
            c if c.is_control() || is_bidi_control(c) => {}
            c => out.push(c),
        }
    }
    out
}

/// A file's name, or text that holds one, for a line of podssh's own: each
/// control character and each direction override is written as an escape,
/// `\033` for an ASCII one (octal, as OpenSSH's sftp writes a name) and
/// `\u{9b}` for the rest, so that the name stays readable and no terminal
/// acts on it (T-1291). Whitespace that is no control character stays.
pub fn escaped(text: &str) -> String {
    escape(text, false)
}

/// [`escaped`] for a message that may span lines: a line feed, a tab, and a
/// carriage return that ends a line (CR LF) stay as they are.
pub fn escaped_lines(text: &str) -> String {
    escape(text, true)
}

fn escape(text: &str, lines: bool) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        let kept = lines && (matches!(c, '\n' | '\t') || (c == '\r' && chars.peek() == Some(&'\n')));
        match c {
            _ if kept || !(c.is_control() || is_bidi_control(c)) => out.push(c),
            _ if (c as u32) < 0x80 => out.push_str(&format!("\\{:03o}", c as u32)),
            _ => out.push_str(&format!("\\u{{{:x}}}", c as u32)),
        }
    }
    out
}

/// Characters that reorder how a terminal displays the text around them
/// (the "Trojan Source" set), plus the Arabic letter mark.
fn is_bidi_control(c: char) -> bool {
    matches!(c, '\u{061C}' | '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
}

/// `text` without each ` (os error N)` that Rust's `io::Error` adds to the
/// system's words (`pod_core::text::plain`), and [`io_words`] for an
/// `io::Error` directly.
pub use pod_core::text::{io_words, plain};

/// [`plain`] of an error: what a user line shows of any `Display` error,
/// with no page of markup that a proxy answered ([`pages_said`]).
pub fn said(e: &dyn std::fmt::Display) -> String {
    pages_said(&plain(&e.to_string()))
}

/// What podssh says of a page of markup that a proxy answered (T-1258,
/// T-1274): no word of it, as the manual says.
pub const PROXY_PAGE: &str = "a page of the proxy's";
/// The same of a page whose source a line cannot tell: a mint's answer, or
/// an upgrade's whose status marks no proxy.
pub const SOME_PAGE: &str = "a page of markup, not shown";

/// The leads after which a line carries the words of a peer's answer as
/// the last thing of its error: `pod-proxy`'s refusal of CONNECT (`... refused
/// CONNECT T: 403 Forbidden: BODY`), `pod-relay`'s failed mint and `pod-ws`'s
/// refused upgrade (`HTTP 403: BODY`), and `pod-relay`'s line of a 502 (`the
/// relay could not reach T: BODY`). The first names the proxy; the others
/// cannot tell a proxy's page from another server's.
const LEADS: [(&str, &str); 4] = [
    (" refused CONNECT ", PROXY_PAGE),
    ("minting a relay token failed: HTTP ", SOME_PAGE),
    ("the relay refused the session: HTTP ", SOME_PAGE),
    ("the relay could not reach ", SOME_PAGE),
];

/// Whether `text` holds a tag of markup: no word of a relay or of podssh's
/// does.
pub fn markup(text: &str) -> bool {
    text.find('<').is_some_and(|open| text[open..].contains('>'))
}

/// `line` with a page of markup after one of `LEADS` said as a page, with
/// no word of it (T-1274): a proxy's 403 or 405 to CONNECT with its HTML
/// page gave `<!DOCTYPE html>...<script>` in each line. What comes before
/// the page stays (the status, its reason, a proxy's own words in plain
/// text); what follows the page's last `>` stays from its first `; `, a
/// caller's clause, and the rest of the page goes. Plain text stays as it
/// came: [`one_line`] already made it one line.
pub fn pages_said(line: &str) -> String {
    for (lead, page) in LEADS {
        let Some(at) = line.find(lead) else { continue };
        let from = at + lead.len();
        let Some(open) = line[from..].find('<').map(|n| from + n) else { continue };
        let Some(close) = line.rfind('>').filter(|close| *close > open) else { continue };
        let kept = line[..open].trim_end().trim_end_matches(':').trim_end();
        let rest = &line[close + 1..];
        let tail = rest.find("; ").map_or("", |n| &rest[n..]);
        return format!("{kept} ({page}){tail}");
    }
    line.to_string()
}

/// `line` with pod-ws's two generic openings of a failed connection, which say
/// "the relay", naming `what` the host is instead (T-1287): a list of
/// proxy nodes, OpenTunnel's API or a DERP server is no relay of the user's.
pub fn host_named(line: &str, what: &str) -> String {
    line.replace("TLS with the relay failed", &format!("TLS with {what} failed"))
        .replace("the relay refused the session: HTTP", &format!("{what} answered HTTP"))
}

/// What a user line shows of an error on a file that a flag names: "no such
/// file", or the directory that is missing where the file's own is, or
/// [`said`] of the rest. One set of words for each file flag.
pub fn file_said(path: &std::path::Path, e: &std::io::Error) -> String {
    if e.kind() != std::io::ErrorKind::NotFound {
        return said(e);
    }
    match path.parent().filter(|dir| !dir.as_os_str().is_empty()) {
        // A file under a directory that is not there: the directory is what
        // the user must make.
        Some(dir) if !dir.exists() => format!("the directory {} does not exist", dir.display()),
        _ => "no such file".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_host_that_is_no_relay_is_named_by_what_it_is() {
        let said = host_named("a.test: TLS with the relay failed: reset", "the list's host");
        assert_eq!(said, "a.test: TLS with the list's host failed: reset");
        assert_eq!(host_named("the relay refused the session: HTTP 403", "the API"), "the API answered HTTP 403");
        assert_eq!(host_named("no word of it", "x"), "no word of it");
    }

    #[test]
    fn plain_text_is_unchanged() {
        assert_eq!(one_line("403 missing or wrong token"), "403 missing or wrong token");
        assert_eq!(multi_line("Welcome.\nNo shell here.\n"), "Welcome.\nNo shell here.\n");
        assert_eq!(one_line("naïve — ok"), "naïve — ok");
    }

    #[test]
    fn terminal_controls_are_removed() {
        // ESC sequences, BEL, a bare CR that would overwrite the line, and the
        // 8-bit CSI (U+009B). The CR is whitespace, so one line shows a space.
        let hostile = "ok\x1b[2J\x1b]0;title\x07\rFAKE\u{9b}31m";
        assert_eq!(one_line(hostile), "ok[2J]0;title FAKE31m");
        assert!(!multi_line(hostile).contains('\x1b'));
        assert!(!multi_line(hostile).contains('\x07'));
        assert!(!multi_line(hostile).contains('\u{9b}'));
    }

    /// A name keeps its letters and its spaces; each control character is
    /// an escape that no terminal acts on, and `escaped_lines` spares the
    /// breaks of a message.
    #[test]
    fn a_name_with_control_bytes_is_escaped() {
        for (given, want) in [
            ("plain name.txt", "plain name.txt"),
            ("a\x1b[2Jb", "a\\033[2Jb"),
            ("a\rb\nc\td\x7f", "a\\015b\\012c\\011d\\177"),
            ("c1\u{9b}x", "c1\\u{9b}x"),
            ("abc\u{202E}fed", "abc\\u{202e}fed"),
            ("\\ stays", "\\ stays"),
        ] {
            assert_eq!(escaped(given), want, "{given:?}");
        }
        assert_eq!(escaped_lines("one\r\ntwo\tthree\nfour"), "one\r\ntwo\tthree\nfour");
        assert_eq!(escaped_lines("a\rb\x1b"), "a\\015b\\033", "a lone CR repaints the line");
        for text in [escaped("\x1b]0;x\x07\r\n"), escaped_lines("\x1b]0;x\x07\rz")] {
            assert!(!text.chars().any(char::is_control), "{text:?}");
        }
    }

    #[test]
    fn bidirectional_overrides_are_removed() {
        assert_eq!(one_line("abc\u{202E}fed\u{202C}"), "abcfed");
        assert_eq!(multi_line("a\u{2066}b\u{2069}c"), "abc");
    }

    #[test]
    fn one_line_folds_whitespace_and_line_breaks() {
        assert_eq!(one_line("  a \r\n\t b\n\nc  "), "a b c");
        assert_eq!(one_line("\n\n"), "");
    }

    #[test]
    fn multi_line_normalises_line_breaks() {
        assert_eq!(multi_line("a\r\nb\rc\nd\te"), "a\nb\nc\nd\te");
    }

    /// Rust's suffix goes, and only it: the system's words stay.
    #[test]
    fn the_os_error_suffix_leaves_and_the_words_stay() {
        for (given, want) in [
            ("Connection refused (os error 111)", "Connection refused"),
            (
                "a: No such file or directory (os error 2); b: Is a directory (os error 21)",
                "a: No such file or directory; b: Is a directory",
            ),
            ("words (os error x) stay", "words (os error x) stay"),
            ("no suffix", "no suffix"),
            ("(os error 5)", "(os error 5)"),
        ] {
            assert_eq!(plain(given), want, "{given}");
        }
    }

    /// T-1274: one rule for a peer's answer in a line: a page of markup
    /// after a lead is said as a page, with no word of it, and the clauses
    /// of the caller after it stay; plain text stays; a tag with no lead
    /// before it, and a `<` with no `>`, stay.
    #[test]
    fn a_page_of_markup_is_said_as_a_page_and_plain_text_stays() {
        let connect = "the proxy 127.0.0.1:3128 refused CONNECT relay.test:443";
        let page = "<!DOCTYPE html><html><head><script>x()</script></head><body>Blocked</body></html>";
        for (given, want) in [
            (format!("{connect}: 403 Forbidden: {page}"), format!("{connect}: 403 Forbidden ({PROXY_PAGE})")),
            (
                format!("{connect}: 405 Method Not Allowed: {page}"),
                format!("{connect}: 405 Method Not Allowed ({PROXY_PAGE})"),
            ),
            (format!("{connect}: 403 {page}"), format!("{connect}: 403 ({PROXY_PAGE})")),
            (
                format!("{connect}: 403 Forbidden: denied <b>here</b> now"),
                format!("{connect}: 403 Forbidden: denied ({PROXY_PAGE})"),
            ),
            (
                format!("relay.test:443: {connect}: 403 Forbidden: {page}; another relay host may be allowed"),
                format!("relay.test:443: {connect}: 403 Forbidden ({PROXY_PAGE}); another relay host may be allowed"),
            ),
            (
                format!("{connect}: 403 Forbidden: not on the egress allowlist"),
                format!("{connect}: 403 Forbidden: not on the egress allowlist"),
            ),
            (format!("{connect}: 403 Forbidden: <!DOCTYPE htm"), format!("{connect}: 403 Forbidden: <!DOCTYPE htm")),
            (
                format!("the relay token: minting a relay token failed: HTTP 403: {page}"),
                format!("the relay token: minting a relay token failed: HTTP 403 ({SOME_PAGE})"),
            ),
            (
                format!("the relay refused the session: HTTP 502: {page}"),
                format!("the relay refused the session: HTTP 502 ({SOME_PAGE})"),
            ),
            (
                format!("the relay could not reach 127.0.0.1:22: {page}"),
                format!("the relay could not reach 127.0.0.1:22 ({SOME_PAGE})"),
            ),
            ("give <HOST> as --relay-host".to_string(), "give <HOST> as --relay-host".to_string()),
        ] {
            let said = pages_said(&given);
            assert_eq!(said, want, "{given}");
            assert_eq!(pages_said(&said), said, "once is enough: {given}");
        }
    }

    /// A missing file, a missing directory, and another error, each in one
    /// set of words.
    #[test]
    fn a_file_flag_says_what_is_missing() {
        use std::io::{Error, ErrorKind};
        let missing = Error::from(ErrorKind::NotFound);
        let denied = Error::from_raw_os_error(13);
        let here = std::env::temp_dir();
        let gone = here.join(format!("podssh-file-said-{}-none", std::process::id()));
        for (path, e, want) in [
            (here.join("none-such-file"), &missing, "no such file".to_string()),
            (std::path::PathBuf::from("bare"), &missing, "no such file".to_string()),
            (gone.join("a.log"), &missing, format!("the directory {} does not exist", gone.display())),
            (here.join("x"), &denied, said(&denied)),
        ] {
            assert_eq!(file_said(&path, e), want, "{}", path.display());
        }
        assert!(!file_said(&here, &denied).contains("os error"));
    }
}
