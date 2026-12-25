//! A file of a test that only its owner may write. Where the umask is 0002,
//! as for each user of Ubuntu, a plain write makes one that the group may
//! change, and podssh refuses such a config or list of keys.

use std::path::Path;

/// Write `text` to `path`, with mode 0600 on Unix.
pub(crate) fn write(path: &Path, text: &str) {
    std::fs::write(path, text).expect("a file of the test");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600)).expect("its mode");
    }
}
