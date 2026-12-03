//! The server's own text of a channel that it refused (T-1111). RFC 4254,
//! section 5.1, sends a code and a text, and `podssh serve` says why in the
//! text ("podssh serve: ..."). russh gives the opener the code alone;
//! podssh's patch 0019 keeps the text for an open run in its scope. A line
//! says the code's words, then the text, as OpenSSH's client does ("open
//! failed: administratively prohibited: TEXT"). The text is the server's,
//! so it is made one safe line, cut at [`MOST`] characters, first.

use std::future::Future;

use russh::ChannelOpenFailure;

/// The most characters of the server's text that a line carries.
pub const MOST: usize = 200;

/// `opening`'s result, with the server's text where it refused the channel,
/// made safe; `None` for any other end, and for a refusal with no text.
pub async fn open<T>(
    opening: impl Future<Output = Result<T, russh::Error>>,
) -> (Result<T, russh::Error>, Option<String>) {
    let (opened, text) = russh::client::with_open_failure_text(opening).await;
    let said = match &opened {
        Err(russh::Error::ChannelOpenFailure(_)) => text.as_deref().and_then(clean),
        _ => None,
    };
    (opened, said)
}

/// `text` as one line: control and bidirectional characters out, each run
/// of whitespace one space, at most [`MOST`] characters with "..." after a
/// cut. `None` where nothing is left.
pub fn clean(text: &str) -> Option<String> {
    let line = podssh_ws::text::one_line(text);
    if line.is_empty() {
        return None;
    }
    Some(match line.char_indices().nth(MOST) {
        Some((end, _)) => format!("{}...", &line[..end]),
        None => line,
    })
}

/// The words of `reason`'s code, as OpenSSH says them, then the server's
/// text where it says more than the code.
pub fn reason_words(reason: &ChannelOpenFailure, said: Option<&str>) -> String {
    join(&crate::unopened::reason_text(reason), said)
}

/// `words: said`. A text that only repeats the words is left out: russh's
/// server sends "Administratively prohibited" for its code.
pub fn join(words: &str, said: Option<&str>) -> String {
    match said {
        Some(said) if !said.eq_ignore_ascii_case(words) => format!("{words}: {said}"),
        _ => words.to_string(),
    }
}

/// [`crate::run::describe`] of an open's error, with the server's text of
/// a refusal after its code's words.
pub fn describe(e: &russh::Error, said: Option<&str>) -> String {
    match e {
        russh::Error::ChannelOpenFailure(reason) => format!("open failed: {}", reason_words(reason, said)),
        other => crate::run::describe(other),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One rule for each text a server sends: the code's words, then the
    /// text made one safe line, cut at MOST, left out where it says nothing
    /// more. The texts are serve's, russh's server's and OpenSSH's sshd's.
    #[test]
    fn each_open_failure_says_its_code_and_the_server_s_text() {
        use ChannelOpenFailure::*;
        let serve = "podssh serve: vsock/3: this server opens no guest's vsock; its user allows it with --allow-vsock";
        let long = "x".repeat(MOST + 50);
        let cut = format!("connect failed: {}...", "x".repeat(MOST));
        let wide = "\u{e9}".repeat(MOST + 1);
        let wide_cut = format!("connect failed: {}...", "\u{e9}".repeat(MOST));
        let plain = format!("administratively prohibited: {serve}");
        #[rustfmt::skip]
        let rows: Vec<(ChannelOpenFailure, &str, &str)> = vec![
            (AdministrativelyProhibited, serve, plain.as_str()),
            // russh's server: its code's own words, said once.
            (AdministrativelyProhibited, "Administratively prohibited", "administratively prohibited"),
            (ConnectFailed, "Connect failed", "connect failed"),
            // OpenSSH's sshd.
            (AdministrativelyProhibited, "open failed", "administratively prohibited: open failed"),
            (ConnectFailed, "Connection refused", "connect failed: Connection refused"),
            // No text, or none left once made safe.
            (ResourceShortage, "", "resource shortage"),
            (ConnectFailed, "\x07\x00\r\n", "connect failed"),
            // Never raw: one line, no escape, no bidirectional override.
            (ConnectFailed, "two\r\nlines\x1b[31m", "connect failed: two lines[31m"),
            (ConnectFailed, "\u{202e}gnissim", "connect failed: gnissim"),
            // Cut at MOST characters, on a character's edge.
            (ConnectFailed, long.as_str(), cut.as_str()),
            (ConnectFailed, wide.as_str(), wide_cut.as_str()),
        ];
        for (reason, text, want) in rows {
            let said = clean(text);
            assert_eq!(reason_words(&reason, said.as_deref()), want, "{text:?}");
        }
        let e = russh::Error::ChannelOpenFailure(AdministrativelyProhibited);
        assert_eq!(describe(&e, clean(serve).as_deref()), format!("open failed: {plain}"));
        assert_eq!(describe(&e, None), crate::run::describe(&e));
    }
}
