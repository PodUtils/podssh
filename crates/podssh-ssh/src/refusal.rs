//! The server's own text of a channel that it refused (T-1111). RFC 4254,
//! section 5.1, sends a code and a text, and `podssh serve` says why in the
//! text ("podssh serve: ..."). russh gives the opener the code alone;
//! podssh's patch 0019 keeps the text for an open run in its scope. A line
//! says the code's words, then the text, as OpenSSH's client does ("open
//! failed: administratively prohibited: TEXT"). The text is the server's,
//! so it is made one safe line, cut at [`MOST`] characters, first. `-W`,
//! `-L` and `-D` say a channel that did not open in one form, [`unopened`]
//! (T-1115).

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

/// `words: said`. A text that says nothing more than the code is left out:
/// one that repeats its words (russh's server sends "Administratively
/// prohibited" for its code), and [`FILLER`], OpenSSH's text when it has no
/// reason of its own (T-1115).
pub fn join(words: &str, said: Option<&str>) -> String {
    match more(words, said) {
        Some(said) => format!("{words}: {said}"),
        None => words.to_string(),
    }
}

/// The text that sshd sends with a code when it has no words of its own
/// (`serverloop.c`: `errmsg ? errmsg : "open failed"`).
pub const FILLER: &str = "open failed";

/// `said`, where it says more than `words` by [`join`]'s rule; `None` else.
/// The result file's `said` keeps this (T-1115).
pub fn more<'a>(words: &str, said: Option<&'a str>) -> Option<&'a str> {
    said.filter(|said| !said.eq_ignore_ascii_case(words) && !said.eq_ignore_ascii_case(FILLER))
}

/// Whether a channel that did not open says that the server refuses the
/// forward itself (T-840): its policy (`AllowTcpForwarding no`), or a kind
/// of channel that it lacks. A target that is down, or a server short of
/// room, is a fault of one connection, and the forward still serves. One
/// rule for the state of `-L`, `-D` and `-W`, and the lead of their line
/// (T-1115).
pub fn refuses_the_forward(e: &russh::Error) -> bool {
    matches!(
        e,
        russh::Error::ChannelOpenFailure(
            ChannelOpenFailure::AdministrativelyProhibited | ChannelOpenFailure::UnknownChannelType
        )
    )
}

/// The line of a channel to `target` (in words: `db:5432`, `the socket
/// PATH`) that did not open, one form for `-W`, `-L` and `-D` (T-1115): a
/// lead that says what the code means, the code's words, then the server's
/// text. A policy's refusal never reads as a target that is down.
pub fn unopened(target: &str, e: &russh::Error, said: Option<&str>) -> String {
    use ChannelOpenFailure::*;
    let lead = match e {
        russh::Error::ChannelOpenFailure(AdministrativelyProhibited) => "the server's policy refuses a connection to",
        russh::Error::ChannelOpenFailure(UnknownChannelType) => "the server opens no channel of this kind to",
        russh::Error::ChannelOpenFailure(ConnectFailed) => "the server could not connect to",
        _ => "the server could not open a connection to",
    };
    let words = match e {
        russh::Error::ChannelOpenFailure(reason) => reason_words(reason, said),
        other => crate::run::describe(other),
    };
    format!("{lead} {target}: {words}")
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
            // OpenSSH's sshd: its filler says nothing more (T-1115).
            (AdministrativelyProhibited, "open failed", "administratively prohibited"),
            (AdministrativelyProhibited, "Open Failed", "administratively prohibited"),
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

    /// One form of line for each code, for `-W`, `-L` and `-D` (T-1115):
    /// the lead says the server's policy only for a refusal that
    /// [`refuses_the_forward`]; a target that is down reads as one. The
    /// result file's `said` is the text that the line adds, or none.
    #[test]
    fn each_unopened_channel_has_a_true_lead() {
        use ChannelOpenFailure::*;
        let serve = "podssh serve: --no-forwarding: this server opens no forward";
        let policy = "the server's policy refuses a connection to db:5432: administratively prohibited";
        let served = format!("{policy}: {serve}");
        #[rustfmt::skip]
        let rows: Vec<(ChannelOpenFailure, Option<&str>, bool, &str)> = vec![
            (AdministrativelyProhibited, Some("open failed"), true, policy),
            (AdministrativelyProhibited, Some(serve), true, served.as_str()),
            (UnknownChannelType, None, true, "the server opens no channel of this kind to db:5432: unknown channel type"),
            (ConnectFailed, Some("Connection refused"), false,
             "the server could not connect to db:5432: connect failed: Connection refused"),
            (ConnectFailed, Some("Connect failed"), false, "the server could not connect to db:5432: connect failed"),
            (ResourceShortage, None, false, "the server could not open a connection to db:5432: resource shortage"),
        ];
        for (reason, said, policy, want) in rows {
            let e = russh::Error::ChannelOpenFailure(reason.clone());
            let said = said.and_then(clean);
            let line = unopened("db:5432", &e, said.as_deref());
            assert_eq!(line, want, "{reason:?}");
            assert!(!line.contains("open failed"), "no filler and no prefix: {line}");
            assert_eq!(refuses_the_forward(&e), policy, "{reason:?}");
        }
        let lost = russh::Error::Disconnect;
        let line = unopened("the socket /run/x.sock", &lost, None);
        assert!(line.starts_with("the server could not open a connection to the socket /run/x.sock: "), "{line}");
        assert!(!refuses_the_forward(&lost));
        assert_eq!(more("administratively prohibited", Some("open failed")), None);
        assert_eq!(more("connect failed", Some("Connect failed")), None);
        assert_eq!(more("connect failed", Some("Connection refused")), Some("Connection refused"));
        assert_eq!(more("connect failed", None), None);
    }
}
