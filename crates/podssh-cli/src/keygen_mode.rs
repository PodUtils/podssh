//! The mode of a private key file that `podssh keygen` reads (`-y`, `-s`,
//! `-Y sign`, `-p`, `-c`). OpenSSH refuses a key that others can read;
//! podssh says so and goes on, as `podssh ssh -i` does, because on its
//! hosts `chmod` may do nothing (T-1199, T-1211). The line is the one of
//! `podssh_ssh::key_text::readable_by_others`, which each reader shares.

use std::io::Write;
use std::path::Path;

/// The warning of a key file that others can read, on `err`; nothing else.
pub(crate) fn warn(path: &Path, err: &mut dyn Write) {
    if let Some(line) = podssh_ssh::key_text::readable_by_others(path) {
        let _ = writeln!(err, "podssh keygen: {line}");
    }
}
