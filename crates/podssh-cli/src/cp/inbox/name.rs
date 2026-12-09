//! The names of the inbox (T-1172): the session's directory and each file in
//! it. Pure, so one table pins what may reach the far host: nothing from a
//! name is ever a path.

/// The inbox under the login directory: one directory for each session.
pub const ROOT: &str = ".podssh/inbox";

/// The session of a `cp --inbox` with no `--session`.
pub const DEFAULT_SESSION: &str = "default";

/// The longest base name kept, in bytes: file systems stop at 255, and the
/// stamp and the nonce go before it.
const BASE_MAX: usize = 120;

/// The most that a session's name holds.
const SESSION_MAX: usize = 64;

/// A session's name as one path component: letters, digits and `-_.`, no
/// leading dot (no `.` or `..`, no hidden name).
pub fn session(name: &str) -> Result<&str, String> {
    let ok = !name.is_empty()
        && name.len() <= SESSION_MAX
        && !name.starts_with('.')
        && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
    if ok {
        Ok(name)
    } else {
        Err(format!("--session {name}: give 1 to {SESSION_MAX} letters, digits, - _ and ., not starting with a dot"))
    }
}

/// A file's own name as the tail of a stored name: a `/`, a `\` and each
/// control character become `_`, and a leading dot too, so that `../x`
/// stays a name and hides nothing. Never empty, at most [`BASE_MAX`] bytes.
pub fn clean(base: &str) -> String {
    let mut out: String =
        base.chars().map(|c| if c == '/' || c == '\\' || c.is_control() { '_' } else { c }).collect();
    if out.starts_with('.') {
        out.replace_range(..1, "_");
    }
    while out.len() > BASE_MAX {
        out.pop();
    }
    if out.trim().is_empty() {
        return "file".into();
    }
    out
}

/// The name of a stored file: the time in milliseconds, a random nonce (a
/// pid is not unique across PID namespaces) and the cleaned base name.
pub fn stored(stamp_ms: u64, nonce: u32, base: &str) -> String {
    format!("{stamp_ms:013}-{nonce:08x}-{}", clean(base))
}

/// The side file of an upload that is not done: it never has a stored name.
pub fn partial(stamp_ms: u64, nonce: u32) -> String {
    format!(".partial-{stamp_ms:013}-{nonce:08x}")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One table: what each hostile or odd base name becomes.
    #[test]
    fn a_base_name_is_one_safe_component() {
        for (given, want) in [
            ("shot.png", "shot.png"),
            ("../../etc/passwd", "_._.._etc_passwd"),
            ("..", "_."),
            (".", "_"),
            (".ssh", "_ssh"),
            ("a/b\\c", "a_b_c"),
            ("tab\there\nnl\u{1b}[2J", "tab_here_nl_[2J"),
            ("", "file"),
            ("   ", "file"),
            ("nul\0byte", "nul_byte"),
            ("ü ß.txt", "ü ß.txt"),
        ] {
            assert_eq!(clean(given), want, "{given:?}");
            assert!(!clean(given).contains('/') && clean(given) != ".." && clean(given) != ".");
        }
        let long = "é".repeat(200);
        let cut = clean(&long);
        assert!(cut.len() <= BASE_MAX && cut.chars().all(|c| c == 'é'), "{}", cut.len());
    }

    #[test]
    fn a_stored_name_is_unique_and_sorts_by_time() {
        assert_eq!(stored(1_700_000_000_123, 0xab, "x.png"), "1700000000123-000000ab-x.png");
        assert_ne!(stored(1, 1, "x"), stored(1, 2, "x"));
        assert!(stored(9, 0, "z") < stored(10, 0, "a"));
        assert!(partial(1, 2).starts_with(".partial-"));
    }

    #[test]
    fn a_session_name_is_one_component() {
        for (given, ok) in [
            ("main", true),
            ("a-b_c.1", true),
            ("", false),
            (".", false),
            ("..", false),
            (".hidden", false),
            ("a/b", false),
            ("a b", false),
            ("é", false),
            (&"x".repeat(65), false),
            (&"x".repeat(64), true),
        ] {
            assert_eq!(session(given).is_ok(), ok, "{given:?}");
        }
    }
}
