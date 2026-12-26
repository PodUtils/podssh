//! Whether a file of Windows is closed to the other users of the host
//! (T-274): its owner, and whom its access list lets in. The rules are
//! those of OpenSSH for Windows (`check_secure_file_permission` in
//! `contrib/win32/win32compat/w32-sshfileperm.c`): the owner is the user,
//! SYSTEM, the Administrators or TrustedInstaller; an entry that lets
//! another principal change the file refuses it; and for a file that holds
//! a secret, so does an entry that lets another principal read it. A deny
//! entry only takes away, and an entry for the children alone
//! (inherit-only) does not apply to the file, so neither counts. Unlike
//! OpenSSH, the generic rights count too, and no account name is looked up,
//! which can wait on a domain controller: a principal is named by its SID,
//! with the well-known name of a few.

use super::{Others, Whose};

/// SYSTEM, the Administrators and TrustedInstaller, which own the host.
const HOST: [&str; 3] = ["S-1-5-18", "S-1-5-32-544", "S-1-5-80-956008885-3418522649-1831038044-1853292631-2271478464"];

/// The rights that change a file: write, append, its extended attributes
/// and attributes, delete, its access list and its owner, and the generic
/// write and all.
pub(crate) const WRITE: u32 = 0x2 | 0x4 | 0x10 | 0x100 | 0x1_0000 | 0x4_0000 | 0x8_0000 | 0x4000_0000 | 0x1000_0000;
/// The rights that read a file's data: read, its extended attributes, and
/// the generic read and all.
pub(crate) const READ: u32 = 0x1 | 0x8 | 0x8000_0000 | 0x1000_0000;

/// An entry of an access list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Entry {
    pub allow: bool,
    pub inherit_only: bool,
    pub sid: String,
    pub mask: u32,
}

/// The owner and the access list of a file, as SIDs; `entries` is `None`
/// for no list at all, which lets everyone in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Acl {
    pub owner: String,
    pub entries: Option<Vec<Entry>>,
}

/// Why `acl` lets in another principal than `user` beyond `others`.
pub(crate) fn judge(acl: &Acl, user: &str, others: Others) -> Result<(), String> {
    let trusted = |sid: &str| sid == user || HOST.contains(&sid);
    if !trusted(&acl.owner) {
        return Err(format!(
            "it is another user's: its owner is {}, not you, SYSTEM or the Administrators",
            name(&acl.owner)
        ));
    }
    let Some(entries) = &acl.entries else {
        return Err("others can change it: it has no access list, which lets everyone in".into());
    };
    for entry in entries.iter().filter(|e| e.allow && !e.inherit_only && !trusted(&e.sid)) {
        if entry.mask & WRITE != 0 {
            return Err(format!("others can change it: {} may write it", name(&entry.sid)));
        }
        if others == Others::NoAccess && entry.mask & READ != 0 {
            return Err(format!("others can read it: {} may read it", name(&entry.sid)));
        }
    }
    Ok(())
}

/// Full control of a file, as `FA` of a list says it, and as the generic one.
const FULL: u32 = 0x1F_01FF;
const GENERIC_ALL: u32 = 0x1000_0000;

/// Whose `acl` is, more strictly than [`judge`]: what an administrator makes
/// is owned by the group Administrators, so that owner says nothing of the
/// user. There the one account that the list lets write does; two of them, or
/// an account that may be a group, are no sign of this user.
pub(crate) fn whose(acl: &Acl, user: &str) -> Whose {
    if acl.owner == user {
        return Whose::Ours;
    }
    if !HOST.contains(&&*acl.owner) {
        return Whose::Theirs(acl.owner.clone());
    }
    let writes = |e: &&Entry| e.allow && !e.inherit_only && e.mask & WRITE != 0;
    let writers: Vec<&str> = acl.entries.iter().flatten().filter(writes).map(|e| &*e.sid).collect();
    match writers.iter().find(|sid| **sid != user && account(sid)) {
        Some(other) => Whose::Unclear(other.to_string()),
        None if writers.contains(&user) => Whose::Ours,
        None => Whose::Nobody,
    }
}

/// Whether the owner is `user`, and the list gives it all, and nothing to
/// anybody else but SYSTEM.
pub(crate) fn alone(acl: &Acl, user: &str) -> bool {
    let known = |e: &Entry| !e.allow || e.sid == user || e.sid == HOST[0];
    let all =
        |e: &Entry| e.allow && !e.inherit_only && e.sid == user && (e.mask & FULL == FULL || e.mask & GENERIC_ALL != 0);
    let entries = acl.entries.as_deref().unwrap_or_default();
    acl.owner == user && entries.iter().any(all) && entries.iter().all(known)
}

/// Whether a SID can be a user's: one of this host or a domain, or of Entra.
/// Below 1000 are the groups that each of them has, and a few users that
/// nobody logs in as; 500 is the Administrator.
fn account(sid: &str) -> bool {
    let number = || sid.rsplit('-').next().and_then(|n| n.parse::<u32>().ok());
    sid.starts_with("S-1-12-1-")
        || sid.starts_with("S-1-5-21-") && number().is_some_and(|number| number == 500 || number >= 1000)
}

/// A SID, with its well-known name when it has one.
fn name(sid: &str) -> String {
    let known = match sid {
        "S-1-1-0" => "Everyone",
        "S-1-5-11" => "Authenticated Users",
        "S-1-5-32-545" => "the group Users",
        "S-1-5-32-546" => "the group Guests",
        "S-1-5-4" => "Interactive",
        "S-1-5-7" => "Anonymous",
        _ => return sid.to_string(),
    };
    format!("{known} ({sid})")
}

#[cfg(test)]
mod tests {
    use super::*;

    const USER: &str = "S-1-5-21-1-2-3-1001";

    fn entry(sid: &str, mask: u32) -> Entry {
        Entry { allow: true, inherit_only: false, sid: sid.into(), mask }
    }

    /// The list of a file of the user's profile: the user, SYSTEM and the
    /// Administrators, each with full control.
    fn profile() -> Vec<Entry> {
        vec![entry(USER, 0x1F_01FF), entry("S-1-5-18", 0x1F_01FF), entry("S-1-5-32-544", 0x1F_01FF)]
    }

    #[test]
    fn closed_accepts_a_file_of_the_profile_owned_by_the_user_or_the_host() {
        for owner in [USER, "S-1-5-18", "S-1-5-32-544"] {
            let acl = Acl { owner: owner.into(), entries: Some(profile()) };
            assert_eq!(judge(&acl, USER, Others::NoAccess), Ok(()), "{owner}");
        }
    }

    #[test]
    fn closed_refuses_another_owner_and_no_list() {
        let theirs = Acl { owner: "S-1-5-21-1-2-3-1002".into(), entries: Some(profile()) };
        assert!(judge(&theirs, USER, Others::Read).unwrap_err().contains("another user's"));
        let open = Acl { owner: USER.into(), entries: None };
        assert!(judge(&open, USER, Others::Read).unwrap_err().contains("no access list"));
    }

    #[test]
    fn closed_refuses_a_writer_and_for_a_secret_a_reader() {
        // Write, append, the access list, the generic write, full control.
        for mask in [0x2, 0x4, 0x4_0000, 0x4000_0000, 0x1F_01FF] {
            let mut list = profile();
            list.push(entry("S-1-5-32-545", mask));
            let acl = Acl { owner: USER.into(), entries: Some(list) };
            let why = judge(&acl, USER, Others::Read).unwrap_err();
            assert!(why.contains("others can change it") && why.contains("the group Users"), "{mask:#x}: {why}");
        }
        let mut list = profile();
        list.push(entry("S-1-1-0", 0x12_0089));
        let acl = Acl { owner: USER.into(), entries: Some(list) };
        assert_eq!(judge(&acl, USER, Others::Read), Ok(()), "a reader of a file that holds no secret");
        assert!(judge(&acl, USER, Others::NoAccess).unwrap_err().contains("others can read it: Everyone"));
    }

    /// Two administrators of one host: what each makes is owned by their
    /// group, and still it is the one's or the other's.
    #[test]
    fn a_directory_of_the_administrators_is_the_users_that_its_list_names() {
        const OTHER: &str = "S-1-5-21-1-2-3-500";
        const GROUP: &str = "S-1-5-32-544";
        let unclear = || Whose::Unclear(OTHER.into());
        for (owner, writers, want) in [
            (USER, &[OTHER][..], Whose::Ours),
            (OTHER, &[USER], Whose::Theirs(OTHER.into())),
            (GROUP, &["S-1-5-18", GROUP, USER], Whose::Ours),
            (GROUP, &["S-1-5-18", GROUP, OTHER], unclear()),
            // Named beside this user: neither is the one.
            (GROUP, &[USER, OTHER], unclear()),
            ("S-1-5-18", &[OTHER], unclear()),
            // Domain Users, Users and Everyone are nobody.
            (GROUP, &["S-1-5-21-1-2-3-513", "S-1-5-32-545", "S-1-1-0"], Whose::Nobody),
            (GROUP, &["S-1-12-1-7-8-9-10"], Whose::Unclear("S-1-12-1-7-8-9-10".into())),
        ] {
            let entries = writers.iter().map(|sid| entry(sid, 0x1F_01FF)).collect();
            assert_eq!(whose(&Acl { owner: owner.into(), entries: Some(entries) }, USER), want, "{owner} {writers:?}");
        }
        let of = |entry: Entry| whose(&Acl { owner: GROUP.into(), entries: Some(vec![entry]) }, USER);
        assert_eq!(of(entry(USER, 0x12_0089)), Whose::Nobody, "who may only read is not its user");
        let children = Entry { inherit_only: true, ..entry(USER, 0x1F_01FF) };
        assert_eq!(of(children), Whose::Nobody, "what is for the children alone is not for the directory");
    }

    #[test]
    fn alone_lets_in_the_user_and_the_system() {
        let is = |owner: &str, sids: &[&str]| {
            let entries = Some(sids.iter().map(|sid| entry(sid, 0x1F_01FF)).collect());
            alone(&Acl { owner: owner.into(), entries }, USER)
        };
        assert!(is(USER, &["S-1-5-18", USER]));
        assert!(!is("S-1-5-32-544", &["S-1-5-18", USER]), "the owner may change the list");
        assert!(!is(USER, &["S-1-5-18", USER, "S-1-5-32-544"]));
        assert!(!is(USER, &["S-1-5-18"]) && !alone(&Acl { owner: USER.into(), entries: None }, USER));
        for less in [entry(USER, 0x12_0089), Entry { inherit_only: true, ..entry(USER, 0x1F_01FF) }] {
            assert!(!alone(&Acl { owner: USER.into(), entries: Some(vec![less]) }, USER), "it cannot use it");
        }
    }

    /// A deny entry, an entry for the children alone, and an entry that
    /// reads only attributes let nobody change or read the file.
    #[test]
    fn closed_ignores_what_does_not_open_the_file() {
        let mut list = profile();
        list.push(Entry { allow: false, inherit_only: false, sid: "S-1-1-0".into(), mask: 0x1F_01FF });
        list.push(Entry { allow: true, inherit_only: true, sid: "S-1-5-32-545".into(), mask: 0x1F_01FF });
        list.push(entry("S-1-5-11", 0x80));
        let acl = Acl { owner: USER.into(), entries: Some(list) };
        assert_eq!(judge(&acl, USER, Others::NoAccess), Ok(()));
    }
}
