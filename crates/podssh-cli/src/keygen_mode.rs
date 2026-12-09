//! The mode of the private key that `keygen -y` reads. OpenSSH refuses a key
//! that others can read; podssh says so and goes on, as `podssh ssh -i` does,
//! because on its hosts `chmod` may do nothing (T-1199).

use std::path::Path;

/// The one warning line for a key file that others can read, or none.
pub(crate) fn warning(path: &Path) -> Option<String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(path).ok()?.permissions().mode() & 0o777;
        (mode & 0o077 != 0)
            .then(|| format!("warning: the key file {} can be read by others (mode {mode:04o})", path.display()))
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        None
    }
}

#[cfg(all(test, unix))]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn a_mode_that_others_can_read_is_said_and_a_private_one_is_not() {
        let path = std::env::temp_dir().join(format!("podssh-mode-{}", std::process::id()));
        std::fs::write(&path, b"k").unwrap();
        for (mode, said) in [(0o600, false), (0o640, true), (0o604, true), (0o644, true), (0o400, false)] {
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode)).unwrap();
            assert_eq!(super::warning(&path).is_some(), said, "{mode:o}");
        }
        let _ = std::fs::remove_file(&path);
        assert!(super::warning(&path).is_none());
    }
}
