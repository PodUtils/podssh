//! The lookups over `VERBS`, in a file of their own so that `flags.rs` stays under 500 lines.

use super::{Verb, VERBS};

/// The options read before any verb (`tree::parse`), for `--help` and the
/// manual.
pub const TOP_OPTIONS: &[(&str, &str, &str)] = &[
    ("-h", "--help", "Print help; --help COMMAND or help COMMAND prints the help of one command"),
    ("-V", "--version", "Print the version, and the commit of a release build"),
];

/// Find a verb by any of its spellings. Returns `None` for anything else —
/// and `None` is what makes `podssh example.org` a refusal rather than a
/// connection attempt.
pub fn verb_for(token: &str) -> Option<&'static Verb> {
    VERBS.iter().find(|v| v.aliases.contains(&token))
}

/// The canonical name for a spelling the user typed, if it is one podssh knows.
pub fn canonical_name(token: &str) -> Option<&'static str> {
    verb_for(token).map(|v| v.name)
}
