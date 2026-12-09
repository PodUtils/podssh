//! `--policy FILE` (T-838): the algorithm policy read before anything
//! connects. A file that cannot be read, or that does not parse, is a fault
//! of the setup (78), with its line named; a field that podssh does not
//! know is refused there, never ignored.

use std::path::Path;

use podssh_ssh::policy::{parse, Policy, MAX_BYTES};

use crate::relay_settings::Refusal;

/// The policy in the file `path`.
pub fn load(path: &str) -> Result<Policy, Refusal> {
    let refused = |why: String| Refusal::config(format!("--policy {path}: {why}"));
    // No wait at the open: a FIFO with no writer, a device or a directory
    // is refused at once, in the words of each other file flag (T-1239).
    let bytes = crate::secret_file::read_public(Path::new(path), MAX_BYTES as u64).map_err(|e| {
        if crate::secret_file::too_large(&e) {
            refused(format!("more than the {MAX_BYTES} bytes that a policy file may have"))
        } else {
            refused(crate::secret_file::public_said(Path::new(path), &e))
        }
    })?;
    parse(&bytes).map_err(|e| refused(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_that_does_not_load_is_a_fault_of_the_setup_with_its_line() {
        let dir = std::env::temp_dir().join(format!("podssh-policy-load-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("p.txt");
        std::fs::write(&file, "name = \"x\"\nversion = 1\nfrobnicate = yes\n").unwrap();
        let path = file.display().to_string();
        let refusal = load(&path).unwrap_err();
        assert_eq!(refusal.code, crate::exitmap::sysexits::EX_CONFIG);
        assert!(refusal.message.contains("line 3") && refusal.message.contains("frobnicate"), "{refusal}");
        let missing = load(&dir.join("none").display().to_string()).unwrap_err();
        assert_eq!(missing.code, crate::exitmap::sysexits::EX_CONFIG);
        assert!(missing.message.ends_with("none: no such file"), "{missing}");
        std::fs::write(&file, "name = \"x\"\nversion = 1\nciphers = aes128-ctr\n").unwrap();
        assert_eq!(load(&path).unwrap().ciphers, Some(vec!["aes128-ctr".to_string()]));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
