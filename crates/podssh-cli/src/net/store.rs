//! Where this host keeps the net's document (T-429), and the one rule by
//! which it takes a new one: the owner's signature, a serial higher than the
//! one held, and an end still to come. The file `net.doc` of the cache, or
//! the file of `PODSSH_NET`; `PODSSH_NET=no` turns the net off, so that no
//! name, admission or document of the channel comes from it. The file is
//! replaced whole, so that a node that reads it for each session never sees
//! half of one.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use podssh_relay::cache::{self, Others};
use podssh_relay::identity::PublicKey;

use super::latch::{self, Known};
use super::sign::{self, Signed};

/// The variable that names the file, or turns the net off.
pub const ENV: &str = "PODSSH_NET";
/// The file's name in the cache's directories.
pub const FILE: &str = "net.doc";

/// Where the document is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Place {
    /// `PODSSH_NET=no`.
    Off,
    /// `net.doc` in the first of the cache's directories that has it.
    Cache,
    /// The file that `PODSSH_NET` names.
    File(PathBuf),
}

/// `PODSSH_NET`, read: unset, empty or `yes` is the cache; `no` is off; an
/// absolute path is that file; anything else is a fault of the setting.
pub fn place() -> Result<Place, String> {
    #[cfg(test)]
    if let Some(place) = TEST_PLACE.with(|place| place.borrow().clone()) {
        return Ok(place);
    }
    place_of(std::env::var_os(ENV).as_deref().map(|v| v.to_string_lossy().into_owned()).as_deref())
}

#[cfg(test)]
thread_local! {
    /// The place that a test gives to its own thread.
    pub(crate) static TEST_PLACE: std::cell::RefCell<Option<Place>> = const { std::cell::RefCell::new(None) };
}

fn place_of(value: Option<&str>) -> Result<Place, String> {
    match value.map(str::trim) {
        None | Some("") => Ok(Place::Cache),
        Some(word) if word.eq_ignore_ascii_case("yes") => Ok(Place::Cache),
        Some(word) if word.eq_ignore_ascii_case("no") => Ok(Place::Off),
        Some(path) if Path::new(path).is_absolute() => Ok(Place::File(PathBuf::from(path))),
        Some(_) => Err(format!("{ENV}: no, yes, or the absolute path of the net's document")),
    }
}

/// Whether the net is on: off with `PODSSH_NET=no`, or a setting that is
/// wrong, which the commands of the net say.
pub fn on() -> bool {
    !matches!(place(), Ok(Place::Off) | Err(_))
}

/// The document held, and its file; checked as each member checks one.
#[derive(Debug, Clone)]
pub struct Held {
    pub signed: Signed,
    pub path: PathBuf,
}

/// The document held: `Ok(None)` when there is none, or the net is off.
pub fn held() -> Result<Option<Held>, String> {
    held_at(&place()?)
}

/// The document that is the door of this host's node: as [`held`], but a
/// file that `PODSSH_NET` names and that is not there is a fault: a user who
/// names a file means its net (T-1412).
pub fn door() -> Result<Option<Held>, String> {
    door_at(&place()?)
}

/// [`door`] of the node `me`, which reads the last document that the node saw
/// of its net, or a later one.
pub fn door_of(me: &PublicKey) -> Result<Option<Held>, String> {
    let read = || latest(door()?, |signed| latch::newer(me, signed));
    // A newer one that came between the two reads.
    read().or_else(|_| read())
}

/// The document at `place`, for the open sessions of each node here.
pub(crate) fn latest_at(place: &Place) -> Result<Option<Held>, String> {
    latest(held_at(place)?, latch::newer_here)
}

fn latest(held: Option<Held>, newer: impl Fn(&Signed) -> Option<Known>) -> Result<Option<Held>, String> {
    match held.as_ref().and_then(|held| Some((held, newer(&held.signed)?))) {
        Some((held, known)) => Err(format!(
            "{}: {}",
            held.path.display(),
            NotTaken::Before { offered: held.signed.doc.serial, last: known.serial, file: known.file }
        )),
        None => Ok(held),
    }
}

fn door_at(place: &Place) -> Result<Option<Held>, String> {
    match (held_at(place)?, place) {
        (None, Place::File(path)) => Err(format!("{ENV} names {}, and no such file is here", path.display())),
        (held, _) => Ok(held),
    }
}

/// The document held at `place`: a node that reads its net from a URL
/// (`super::remote`) names its place once, and a test names its own.
pub fn held_at(place: &Place) -> Result<Option<Held>, String> {
    match look(place)? {
        Look::None => Ok(None),
        Look::Held(held) => Ok(Some(*held)),
        Look::Spoilt(why) => Err(why),
    }
}

/// What is at a place.
enum Look {
    None,
    Held(Box<Held>),
    /// The file reads and is no whole document of its owner: why.
    Spoilt(String),
}

/// `Err` when the file cannot be read now, which says nothing of the document.
fn look(place: &Place) -> Result<Look, String> {
    let Some((path, bytes)) = read(place)? else { return Ok(Look::None) };
    Ok(match sign::verify_signed(&bytes) {
        Ok(signed) => Look::Held(Box::new(Held { signed, path })),
        Err(why) => Look::Spoilt(format!("{}: {why}", path.display())),
    })
}

/// Whether the file at `place` is there and is no whole document.
pub(crate) fn spoilt(place: &Place) -> bool {
    matches!(look(place), Ok(Look::Spoilt(_)))
}

/// The document held, or none: for an end that reads the net beside its
/// own work, where a fault of the net's file must not stop that work. The
/// fault is the caller's to say, when it says anything.
pub fn held_or_none() -> Option<Held> {
    held().ok().flatten()
}

/// Whether the net is on and no whole document is there: it went, it is
/// damaged, or none came.
pub(crate) fn lacks() -> bool {
    lacks_or(|_| false)
}

/// [`lacks`], or the last one that a node here saw is not there.
pub(crate) fn lacks_latest() -> bool {
    lacks_or(|held| latch::newer_here(&held.signed).is_some())
}

fn lacks_or(old: impl Fn(&Held) -> bool) -> bool {
    let Some(place) = place().ok().filter(|place| *place != Place::Off) else { return false };
    match look(&place) {
        Ok(Look::None | Look::Spoilt(_)) => true,
        Ok(Look::Held(held)) => old(&held),
        Err(_) => false,
    }
}

/// Why the document's file could not be read now, apart from what it holds.
pub(crate) fn unread() -> Option<String> {
    read(&place().ok()?).err()
}

/// The bytes of the document's file, which a damaged one has too, and its path.
fn read(place: &Place) -> Result<Option<(PathBuf, Vec<u8>)>, String> {
    match place {
        Place::Off => Ok(None),
        // Others may read a named file, which holds public keys only; nobody
        // else may change it, as an allowlist is read.
        Place::File(path) => Ok(own(path)?.map(|bytes| (path.clone(), bytes))),
        Place::Cache => {
            for dir in cache::candidate_dirs() {
                let path = dir.join(FILE);
                if let Some(bytes) = own(&path)? {
                    return Ok(Some((path, bytes)));
                }
            }
            Ok(None)
        }
    }
}

fn own(path: &Path) -> Result<Option<Vec<u8>>, String> {
    cache::read_own_bytes(path, Others::Read, cache::MAX_FILE)
}

/// One writer at a time in this process: the sessions of a node may each
/// bring a document.
static WRITING: Mutex<()> = Mutex::new(());

/// Keep `signed` in place of the document held: where, and the warning of a
/// replace that is not proved on disk, for the caller to say. It is read back:
/// a directory of the cache that takes no new file can still hold the document
/// before, which every reader finds first, and a member that the new one
/// removed would stay in.
fn write(place: &Place, signed: &Signed) -> Result<(PathBuf, Option<String>), String> {
    let body = signed.to_bytes();
    let (path, note) = match place {
        Place::Off => return Err(format!("{ENV}=no: the net is off, and its document is kept nowhere")),
        // A file of the cache: a sync of its directory that failed is no
        // failure, as for each file of the cache.
        Place::Cache => (cache::store_file(FILE, &body)?, None),
        Place::File(path) => replace(path, &body)?,
    };
    match held_at(place) {
        Ok(Some(held)) if held.signed.bytes == signed.bytes => Ok((path, note)),
        Ok(Some(held)) => Err(format!(
            "the new document (serial {}) went to {}, and {} with serial {} is read before it: make room there or \
             remove that file, and take the new one again",
            signed.doc.serial,
            path.display(),
            held.path.display(),
            held.signed.doc.serial
        )),
        Ok(None) => Err(format!("{}: the new document is not there after its write", path.display())),
        Err(why) => Err(format!("the new document went to {}, and does not read back: {why}", path.display())),
    }
}

/// `path` replaced whole by `body`: a private file beside it, then a rename,
/// then its directory synced (pod-core's replace, T-805).
pub(super) fn replace(path: &Path, body: &[u8]) -> Result<(PathBuf, Option<String>), String> {
    // No write in place: a node reads the file for each session, and half
    // a document is no document; a bind-mounted one is replaced from its host.
    let commit = cache::replace_private(path, body, 0o600, false)
        .map_err(|e| format!("{}: {}", path.display(), podssh_ws::text::said(&e)))?;
    Ok((path.to_path_buf(), cache::commit_note(path, &commit)))
}

/// What a document offered to this host came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Taken {
    /// Kept, in this file, in place of the serial before (none: the first);
    /// the warning of a replace that is not proved on disk.
    Kept { path: PathBuf, before: Option<u64>, note: Option<String> },
    /// This host holds it already.
    Same,
}

/// Why a document is not taken.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotTaken {
    /// A document of another owner than the one held: never taken.
    OtherOwner(String),
    /// A serial that is not higher than the one held.
    Older { offered: u64, held: u64 },
    /// This host saw a newer one, or another of this serial, as `file` says.
    Before { offered: u64, last: u64, file: PathBuf },
    /// It ended at this time.
    Expired(i64),
    /// The first document, of an owner that `--owner` does not name: its
    /// owner, and the key of `--owner`.
    NotNamed { owner: String, named: String },
    /// The signature, the form, or the place: why.
    Bad(String),
}

impl std::fmt::Display for NotTaken {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            NotTaken::OtherOwner(owner) => {
                write!(f, "it is the net of the owner {owner}, not of the owner of the net held here")
            }
            NotTaken::Older { offered, held } => {
                write!(f, "its serial {offered} is not higher than {held}, the serial held here")
            }
            NotTaken::Before { offered, last, file } if offered == last => write!(
                f,
                "its serial {offered} is the last one seen here, as {} says, and this is another document of that serial; \
                 its owner signs the next one with podssh net renew",
                file.display()
            ),
            NotTaken::Before { offered, last, file } => write!(
                f,
                "its serial {offered} is older than {last}, the last one seen here, as {} says; where the net's owner \
                 began the net again, stop the node, remove that file and start the node",
                file.display()
            ),
            NotTaken::Expired(at) => write!(f, "it ended at {}", crate::pairs::utc(at * 1000)),
            NotTaken::NotNamed { owner, named } => write!(f, "its owner is {owner}, and --owner names {named}"),
            NotTaken::Bad(why) => f.write_str(why),
        }
    }
}

/// Take `signed` in place of the document held, by the rule: the owner of
/// the one held (or, for the first, of `--owner` when named), a higher
/// serial, an end still to come. `now` is in seconds since 1970.
pub fn take(signed: &Signed, owner: Option<&podssh_relay::identity::KeyName>, now: i64) -> Result<Taken, NotTaken> {
    take_at(&place().map_err(NotTaken::Bad)?, signed, owner, now)
}

/// [`take`] at `place`.
pub fn take_at(
    place: &Place,
    signed: &Signed,
    owner: Option<&podssh_relay::identity::KeyName>,
    now: i64,
) -> Result<Taken, NotTaken> {
    let first = |shown: &str| match owner.filter(|named| named.fingerprint() != shown) {
        Some(named) => Err(NotTaken::NotNamed { owner: shown.to_string(), named: named.fingerprint() }),
        None => Ok(()),
    };
    taken(place, signed, now, &first, None)
}

/// [`take_at`] of a document that no user of this host gave: where none is
/// held, it must be of the owner `owner`, a fingerprint, and lack nothing that
/// the `last` one known had. So it also takes the place of a damaged one.
pub(crate) fn take_known(
    place: &Place,
    signed: &Signed,
    owner: &str,
    last: Option<Known>,
    now: i64,
) -> Result<Taken, NotTaken> {
    let first = |shown: &str| match shown != owner {
        true => Err(NotTaken::OtherOwner(shown.to_string())),
        false => Ok(()),
    };
    taken(place, signed, now, &first, Some(last))
}

/// The rule of [`take`]; `first` says whether a document of this owner may be
/// the first one here. With `known`, the last one known or none, it may be so
/// over a damaged one too.
fn taken(
    place: &Place,
    signed: &Signed,
    now: i64,
    first: &dyn Fn(&str) -> Result<(), NotTaken>,
    known: Option<Option<Known>>,
) -> Result<Taken, NotTaken> {
    let _one = WRITING.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let offered = &signed.doc;
    if offered.expires <= now {
        return Err(NotTaken::Expired(offered.expires));
    }
    let shown = sign::owner_fingerprint(&offered.owner);
    let held = match look(place).map_err(NotTaken::Bad)? {
        Look::Held(held) => Some(*held),
        Look::Spoilt(why) if known.is_none() => {
            return Err(NotTaken::Bad(format!("{why}: move that file away, then take the new document again")));
        }
        Look::None | Look::Spoilt(_) => None,
    };
    let known = known.flatten();
    let beaten = |known: &Known| match known.beats(signed) {
        true => Err(NotTaken::Before { offered: offered.serial, last: known.serial, file: known.file.clone() }),
        false => Ok(()),
    };
    let before = match &held {
        Some(held) => {
            let mine = &held.signed;
            if mine.owner_id() != signed.owner_id() {
                return Err(NotTaken::OtherOwner(shown));
            }
            // The one held need not be the last one.
            known.iter().filter(|known| known.beats(mine)).try_for_each(beaten)?;
            if mine.bytes == signed.bytes {
                return Ok(Taken::Same);
            }
            if offered.serial <= mine.doc.serial {
                return Err(NotTaken::Older { offered: offered.serial, held: mine.doc.serial });
            }
            Some(mine.doc.serial)
        }
        None => {
            first(&shown)?;
            known.iter().try_for_each(beaten)?;
            None
        }
    };
    let (path, note) = write(place, signed).map_err(NotTaken::Bad)?;
    crate::net::door::look_now();
    latch::note_each(signed);
    // The names that this document took out (T-1163), after it is kept.
    if let Some(old) = &held {
        super::gone::note(place, &old.signed.doc, offered);
    }
    Ok(Taken::Kept { path, before, note })
}

/// Keep a document that the owner signed here, in place of the one held:
/// its serial follows the held one's, as [`super::doc::Doc::next`] made it.
/// Its path, and the warning of a replace that is not proved on disk.
pub fn keep_own(signed: &Signed) -> Result<(PathBuf, Option<String>), String> {
    let place = place()?;
    let _one = WRITING.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let before = held()?;
    if let Some(held) = &before {
        if held.signed.owner_id() != signed.owner_id() {
            return Err(format!("{} holds the net of another owner", held.path.display()));
        }
        if held.signed.doc.serial >= signed.doc.serial {
            return Err(format!(
                "{} holds the serial {} already: another change came first; run the command again",
                held.path.display(),
                held.signed.doc.serial
            ));
        }
    }
    let kept = write(&place, signed)?;
    // The names that this document took out (T-1163).
    if let Some(old) = &before {
        super::gone::note(&place, &old.signed.doc, &signed.doc);
    }
    Ok(kept)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_variable_names_the_place_or_turns_the_net_off() {
        assert_eq!(place_of(None), Ok(Place::Cache));
        assert_eq!(place_of(Some("")), Ok(Place::Cache));
        assert_eq!(place_of(Some("YES")), Ok(Place::Cache));
        assert_eq!(place_of(Some("no")), Ok(Place::Off));
        let absolute = if cfg!(windows) { "C:\\net\\doc" } else { "/net/doc" };
        assert_eq!(place_of(Some(absolute)), Ok(Place::File(PathBuf::from(absolute))));
        assert!(place_of(Some("relative/doc")).is_err(), "a relative path follows each run's directory");
    }

    /// The door reads a named file that is not there as a fault, never as no
    /// net; `held`, which a first document comes through, reads none (T-1412).
    #[test]
    fn a_named_file_that_is_missing_is_a_fault_of_the_door() {
        let path = std::env::temp_dir().join(format!("podssh-no-net-{}", std::process::id())).join("net.doc");
        let place = Place::File(path.clone());
        assert!(matches!(held_at(&place), Ok(None)));
        let why = door_at(&place).expect_err("a fault");
        assert!(why.contains(ENV) && why.contains(&path.display().to_string()), "{why}");
        assert!(matches!(door_at(&Place::Off), Ok(None)), "the net turned off is no fault");
    }

    /// The file of `PODSSH_NET` is replaced whole and private, with no
    /// temporary file left beside it (T-805).
    #[test]
    fn a_named_file_is_replaced_whole_and_no_temporary_file_stays() {
        let dir = std::env::temp_dir().join(format!("podssh-net-store-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        cache::private_dir(&dir).unwrap();
        let path = dir.join("net.doc");
        std::fs::write(&path, b"old").unwrap();
        let (kept, note) = replace(&path, b"new").unwrap();
        assert_eq!((kept.as_path(), note), (path.as_path(), None), "a durable commit has no warning");
        assert_eq!(std::fs::read(&path).unwrap(), b"new");
        let names: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(names, [std::ffi::OsString::from("net.doc")]);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        }
        let failed = replace(&dir.join("gone").join("net.doc"), b"x").expect_err("no directory");
        assert!(failed.contains("gone"), "{failed}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
