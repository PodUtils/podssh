//! The permission bits that a copy gives a directory or a replaced file,
//! beside the source's own (T-1373): what was there keeps its bits, as with
//! `cp` and `scp`, and a host with no such bits makes up none for it.

use podssh_ssh::sftp::{FileAttributes, Sftp};

use super::meta::{Keep, Stamp};

impl Stamp {
    /// What a copy gives a directory that was there before it: its times and
    /// its owner as asked, and its permission bits with `-p` alone, as `cp` and
    /// `scp` do. The target can be a home directory, whose bits sshd judges.
    pub fn for_present(self, keep: Keep) -> Stamp {
        Stamp { mode: self.mode.filter(|_| keep.times), ..self }
    }

    /// The bits that a new directory is made with: the source's, and its
    /// owner's right to fill it.
    pub fn while_filled(&self) -> Option<u32> {
        self.mode.map(|mode| mode & 0o777 | 0o700)
    }
}

/// Whether a file of this host has permission bits of its own. Windows' are
/// made up, so a copy from there over a file leaves that file its own: a key
/// of 0600 stays private.
pub const OWN_BITS: bool = cfg!(unix);

/// The bits of the far file that a copy takes the place of, where the copy has
/// none of its own; `asked` before all.
pub async fn of_target(sftp: &Sftp, target: &str, stamp: &mut Stamp, asked: Option<u32>) {
    let there = match OWN_BITS || asked.is_some() {
        true => None,
        false => sftp.stat(target).await.ok().filter(FileAttributes::is_regular).and_then(|far| far.permissions),
    };
    stamp.mode = asked.or(there.map(|bits| bits & 0o7777)).or(stamp.mode);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A directory of this host gets no made-up bits: from Windows it was
    /// 0644 at the far side, which nobody can enter.
    #[test]
    fn a_directory_s_bits_are_its_own_or_none() {
        let dir = std::fs::metadata(std::env::temp_dir()).unwrap();
        let stamp = Stamp::of_local(&dir);
        assert_eq!(stamp.mode.is_some(), cfg!(unix));
        assert!(stamp.mode.is_none_or(|mode| mode & 0o100 != 0), "{stamp:?}");
        let keep = |times| Keep { times, owner: false, sparse: false };
        let odd = Stamp { mode: Some(0o2550), mtime: Some(1), ..Stamp::default() };
        assert_eq!((odd.while_filled(), Stamp::default().while_filled()), (Some(0o750), None));
        assert_eq!((odd.for_present(keep(false)).mode, odd.for_present(keep(true)).mode), (None, Some(0o2550)));
        assert_eq!(odd.for_present(keep(false)).mtime, Some(1));
    }
}
