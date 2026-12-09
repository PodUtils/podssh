//! The flag row of `ssh` that turns off the default of `-N` with a forward
//! (T-1167), in a file of its own so that `flags.rs` stays under 500 lines.

use super::{row, FlagKind, FlagRow};

/// `--no-persist`: a run of `-N` with a forward ends with its link, as before T-1167.
#[rustfmt::skip]
pub const NO_PERSIST: FlagRow = row(None, "no-persist", None, FlagKind::Supported,
    "with -N and a forward, end with the link; by default the listeners stay and the forwards come back after a loss", None);

/// `--allow-open`: the session acts on `podssh open` of the host (T-1169). Off by default, as any
/// output of the host, a file that `cat` shows too, could carry the request.
#[rustfmt::skip]
pub const ALLOW_OPEN: FlagRow = row(None, "allow-open", None, FlagKind::Supported,
    "in a session with a pty, open the URLs and files that podssh open asks for at the host; a localhost URL is forwarded first", None);

/// **`open`.** One word, a URL or a file; no flag.
pub const OPEN_FLAGS: &[FlagRow] = &[];
