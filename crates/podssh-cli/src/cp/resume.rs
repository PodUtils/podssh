//! A copy that continues after a broken connection (T-136).
//!
//! **What a copy has done is kept**: its temporary file stays, with the
//! offset below which each byte is in it, in memory for the run and in a side
//! file of the cache directories across runs (`podssh-cp-*.resume`, private;
//! never a byte of the file). A new connection, or the same command run
//! again, continues at that offset while the source is still what it was;
//! else the copy starts over, and says so.
//!
//! **The attempts are bounded**: [`TRIES`] in a row with no new byte, with
//! the relay opener's backoff between them. A refused login, a host key that
//! changed (pinned for the run) or a refusal of the relay's policy ends the
//! copy at once, and `--timeout` bounds it all. The digest still covers the
//! whole file: a continued copy whose digests differ starts once more from
//! the first byte, then fails.

use std::collections::BTreeSet;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

#[cfg(test)]
use pod_core::lock::{FileLock, Mode};
use podssh_ssh::sftp::Sftp;
use sha2::{Digest, Sha256};

use super::delta::Full;
use super::link::{Link, Road};
use super::operand::Operand;
use super::transfer::{self, Failed, Side};
use crate::exitmap::Fault;

/// Attempts in a row with no new byte, after a break, before the copy stops.
pub const TRIES: u32 = 5;

/// The side file is written again after each this many bytes.
const SAVE_EVERY: u64 = 4 << 20;

/// A source as it was before its copy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Before {
    /// A local file: its size, its time of change, and which file it is
    /// (the device and inode; on Windows, when it was made).
    Local { len: u64, modified: Option<SystemTime>, id: Option<(u64, u64)> },
    /// A far file over SFTP: its size and time of change, in seconds;
    /// version 3 names no inode.
    Sftp { size: Option<u64>, mtime: Option<u32> },
    /// A far file by exec: what `ls -lnid` says of it, its inode first.
    Exec(String),
}

impl Before {
    /// The state on one line, for the side file, in a form of its own that
    /// no change of Rust's `Debug` moves (T-929): `local LEN NANOS DEV:INO`,
    /// `sftp SIZE MTIME`, `exec LINE`, `-` for what is not known.
    pub fn key(&self) -> String {
        let or = |v: Option<String>| v.unwrap_or_else(|| "-".into());
        match self {
            Before::Local { len, modified, id } => {
                let nanos = modified.and_then(|m| m.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_nanos().to_string());
                format!("local {len} {} {}", or(nanos), or(id.map(|(a, b)| format!("{a}:{b}"))))
            }
            Before::Sftp { size, mtime } => {
                format!("sftp {} {}", or(size.map(|n| n.to_string())), or(mtime.map(|n| n.to_string())))
            }
            Before::Exec(line) => format!("exec {line}"),
        }
    }
}

/// A state that an earlier podssh wrote in Rust's `Debug` form
/// (`local 3 Some(5) Some((1, 2))`, `sftp Some(3) None`), in the form of
/// [`Before::key`], so that its side file is still read; any other state as
/// it is.
pub(crate) fn upgraded(state: &str) -> String {
    let Some((kind, rest)) = state.split_once(' ') else { return state.to_string() };
    if !matches!(kind, "local" | "sftp") || (!rest.contains("Some(") && !rest.contains("None")) {
        return state.to_string();
    }
    let rest = rest.replace("Some((", "").replace("))", "").replace(", ", ":").replace("Some(", "").replace(')', "");
    format!("{kind} {}", rest.replace("None", "-"))
}

/// What a local source is now.
pub fn local(path: &str) -> Result<Before, Failed> {
    let said = |e: std::io::Error| Failed::new(Fault::NoInput, format!("{path}: {}", super::words::source_said(&e)));
    let meta = std::fs::metadata(path).map_err(said)?;
    Ok(Before::Local { len: meta.len(), modified: meta.modified().ok(), id: file_id(&meta) })
}

/// Which file a local path names: the device and inode, or on Windows the
/// time the file was made, which a file renamed into its place does not
/// share.
fn file_id(meta: &std::fs::Metadata) -> Option<(u64, u64)> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        Some((meta.dev(), meta.ino()))
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        Some((meta.creation_time(), 0))
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = meta;
        None
    }
}

/// What a far source is now, by the link's road.
pub async fn far(link: &Link, path: &str) -> Result<Before, Failed> {
    match &link.road {
        Road::Sftp(sftp) => far_over(sftp, path).await,
        Road::Exec(far) => far.listing(link.handle(), path).await.map(Before::Exec),
    }
}

/// What a far source is now, over `sftp`: the link's own session, or one
/// of the sessions of several files at once (T-297).
pub async fn far_over(sftp: &Sftp, path: &str) -> Result<Before, Failed> {
    let attrs = sftp.stat(path).await.map_err(|e| transfer::from_sftp(e, Side::Source))?;
    Ok(Before::Sftp { size: attrs.size, mtime: attrs.mtime })
}

/// What `source` is now, on its side.
pub async fn before(link: &Link, source: &Operand) -> Result<Before, Failed> {
    match source {
        Operand::Local(path) => local(path),
        Operand::Remote(r) => far(link, &r.path).await,
    }
}

/// The side file of a copy: a digest of the server, the current directory
/// and both paths, so that its name says nothing of them.
pub fn side_name(server: &str, port: u16, source: &str, dest: &str) -> String {
    let here = std::env::current_dir().map(|d| d.display().to_string()).unwrap_or_default();
    let mut hasher = Sha256::new();
    for part in [server, &port.to_string(), &here, source, dest] {
        hasher.update(part.as_bytes());
        hasher.update([0]);
    }
    let sum: [u8; 32] = hasher.finalize().into();
    let hex: String = sum[..8].iter().map(|b| format!("{b:02x}")).collect();
    format!("podssh-cp-{hex}.resume")
}

/// Whether `path` names one of podssh's temporary files, as
/// [`transfer::temp_name`] makes them: the only kind that a side file may
/// have removed.
pub fn is_temp(path: &str) -> bool {
    let leaf = path.rsplit(['/', '\\']).next().unwrap_or(path);
    let Some(rest) = leaf.strip_prefix('.').and_then(|l| l.strip_suffix(".part")) else { return false };
    rest.rsplit_once(".podssh-").is_some_and(|(_, tag)| tag.len() == 16 && tag.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// What the copy of one file has done, so that a new connection, or the
/// same command run again, can continue it.
#[derive(Debug, Clone, Default)]
pub struct Progress {
    /// The cache directories, in order.
    dirs: Vec<PathBuf>,
    /// The side file's name in them.
    side: String,
    /// The source's state when the copy began ([`Before::key`]).
    pub state: String,
    /// The destination's name, once known.
    pub target: Option<String>,
    /// The temporary file, once made: on the server for a copy up, here for
    /// a copy down.
    pub temp: Option<String>,
    /// Each byte below this offset is in the temporary file.
    pub offset: u64,
    /// The offset when the side file was last written.
    saved: u64,
    /// A copy in chunks (T-141): the bytes of each; 0 for one stream.
    pub chunk: u64,
    /// The start of each chunk past `offset` that is in the temporary file.
    pub chunks: BTreeSet<u64>,
    /// The bits that the server gives a new file, read when the temporary file
    /// was made (T-1387): a later connection cannot read them from it.
    pub new_mode: Option<u32>,
    /// `--inplace` by exec made its destination: the far shell gives it the
    /// bits of a new file at the end. Not in the side file, as no later run
    /// goes on in such a copy.
    pub made: bool,
    /// Why `--delta` sent the whole file, once said in this run (T-470): an
    /// attempt after a broken connection says it no more, and its result
    /// keeps the first reason. Not in the side file.
    pub delta_why: Option<Full>,
    /// The bytes that an earlier run left in the temporary file and this run
    /// kept: they did not go through this host now (T-823). Not in the side
    /// file.
    pub earlier: u64,
    /// The lock of the side file, held while the copy runs: a second copy to
    /// the same destination keeps a file of its own (T-828).
    lock: Option<Arc<SideLock>>,
}

impl Progress {
    /// The copy whose side file is `side`, for a source now in the state
    /// `state`: where an earlier run left it when that run saw the same
    /// state, else a copy from the start. A side file that is stale goes,
    /// and its temporary file is given back, to be removed.
    pub fn load(side: String, state: String) -> (Progress, Option<String>) {
        Progress::load_in(podssh_relay::cache::candidate_dirs(), side, state)
    }

    /// [`Progress::load`] in the cache directories `dirs`.
    pub fn load_in(dirs: Vec<PathBuf>, side: String, state: String) -> (Progress, Option<String>) {
        // Another run copies to the destination now: no side file for this one.
        let Some(lock) = held(&dirs, &side) else { return (Progress { side, state, ..Progress::default() }, None) };
        let fresh = Progress {
            dirs: dirs.clone(),
            side: side.clone(),
            state: state.clone(),
            lock: lock.clone(),
            ..Progress::default()
        };
        let Some(text) = podssh_relay::cache::load_file_from(&dirs, &side) else { return (fresh, None) };
        let kept: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();
        let field = |name: &str| kept.get(name).and_then(|v| v.as_str()).map(str::to_string);
        let temp = field("temp").filter(|t| is_temp(t));
        let offset = kept.get("offset").and_then(|v| v.as_u64());
        let chunk = kept.get("chunk").and_then(|v| v.as_u64()).unwrap_or(0);
        let chunks: BTreeSet<u64> = kept
            .get("chunks")
            .and_then(|v| v.as_array())
            .map(|a| a.iter().filter_map(|v| v.as_u64()).collect())
            .unwrap_or_default();
        match (field("state").map(|was| upgraded(&was)), temp, field("target"), offset) {
            (Some(was), Some(temp), Some(target), Some(offset)) if was == state => {
                let target = Some(target);
                let (temp, saved) = (Some(temp), offset);
                // The last chunk can finish first and be shorter than the others.
                let size = state.split_whitespace().nth(1).and_then(|s| s.parse().ok()).unwrap_or(u64::MAX);
                let earlier = chunks.iter().fold(offset, |n, at| n.saturating_add(chunk.min(size.saturating_sub(*at))));
                let progress = Progress {
                    dirs,
                    side,
                    state,
                    target,
                    temp,
                    offset,
                    saved,
                    chunk,
                    chunks,
                    new_mode: kept.get("mode").and_then(|v| v.as_u64()).map(|bits| bits as u32 & 0o777),
                    made: false,
                    delta_why: None,
                    earlier,
                    lock,
                };
                // Written again at once, so that an interruption before the
                // next step of 4 MiB names its part, as a new copy's does.
                let mut progress = progress;
                progress.save();
                (progress, None)
            }
            (_, stale, _, _) => {
                podssh_relay::cache::remove_named_from(&dirs, &side);
                (fresh, stale)
            }
        }
    }

    /// A copy that starts: the temporary file `temp` for `target`.
    pub fn begin(&mut self, target: &str, temp: &str) {
        self.target = Some(target.to_string());
        self.temp = Some(temp.to_string());
        self.offset = 0;
        self.chunks.clear();
        self.new_mode = None;
        self.made = false;
        self.earlier = 0;
        self.save();
    }

    /// A copy in one stream: the chunks of an earlier run in chunks go, as
    /// the stream writes on from the offset.
    pub fn begin_sequential(&mut self) {
        self.earlier = self.earlier.min(self.offset);
        self.chunk = 0;
        self.chunks.clear();
    }

    /// A copy in chunks of `chunk` bytes (T-141). The chunks of an earlier
    /// run of the same size stay; after a run in one stream, or with another
    /// size, the chunks below the offset count.
    pub fn begin_chunks(&mut self, chunk: u64) {
        if self.chunk != chunk {
            self.offset -= self.offset % chunk;
            self.chunks.clear();
            self.chunk = chunk;
            self.earlier = self.earlier.min(self.offset);
        }
    }

    /// Whether the chunk that starts at `at` is in the temporary file.
    pub fn has_chunk(&self, at: u64) -> bool {
        at < self.offset || self.chunks.contains(&at)
    }

    /// The chunk that starts at `at` is in the temporary file; the offset
    /// moves over each chunk done next to it. The side file follows.
    pub fn finish_chunk(&mut self, at: u64, chunk: u64, size: u64) {
        self.chunks.insert(at);
        while self.chunks.remove(&self.offset) {
            self.offset = (self.offset + chunk).min(size);
        }
        self.save();
    }

    /// Each byte below `offset` is in the temporary file; the side file
    /// follows each [`SAVE_EVERY`] bytes.
    pub fn advance(&mut self, offset: u64) {
        self.offset = offset;
        if offset >= self.saved.saturating_add(SAVE_EVERY) {
            self.save();
        }
    }

    /// The copy is done, or cannot continue: the side file goes.
    pub fn clear(&mut self) {
        podssh_relay::cache::remove_named_from(&self.dirs, &self.side);
        if let Some(lock) = &self.lock {
            lock.unlink();
        }
        // This copy's own: other files may still be in flight (T-297).
        CURRENT.lock().unwrap().retain(|(side, ..)| side != &self.side);
        self.target = None;
        self.temp = None;
        self.offset = 0;
        self.saved = 0;
        self.chunk = 0;
        self.chunks.clear();
        self.new_mode = None;
        self.made = false;
    }

    /// Whether the temporary file holds no byte that a record names.
    pub fn is_empty(&self) -> bool {
        self.offset == 0 && self.chunks.is_empty()
    }

    /// A copy that failed for good with no byte in its temporary file
    /// (T-930): its record and its lock go, as nothing can go on from it,
    /// and an interruption names no partial copy for it. Gives its temporary
    /// file, when one is named, for the caller to remove; `None` when bytes
    /// are kept, and the record stays.
    pub fn drop_unstarted(&mut self) -> Option<String> {
        if !self.is_empty() {
            return None;
        }
        let temp = self.temp.clone();
        self.clear();
        temp
    }

    /// The part and its side file while the part holds bytes that the same
    /// command goes on from: for the line of a copy that failed (T-1223,
    /// T-1224). `None` with no byte, or no side file written.
    pub fn part(&self) -> Option<(String, String)> {
        if self.is_empty() {
            return None;
        }
        let current = CURRENT.lock().unwrap();
        current.iter().find(|(side, ..)| side == &self.side).map(|(_, temp, path)| (temp.clone(), path.clone()))
    }

    /// Write the side file. Without a cache directory the copy continues
    /// within this run only.
    pub fn save(&mut self) {
        let mut body = serde_json::json!({
            "state": self.state,
            "target": self.target,
            "temp": self.temp,
            "offset": self.offset,
        });
        if self.chunk > 0 {
            body["chunk"] = self.chunk.into();
            body["chunks"] = self.chunks.iter().copied().collect::<Vec<u64>>().into();
        }
        if let Some(bits) = self.new_mode {
            body["mode"] = bits.into();
        }
        if let Ok(path) = podssh_relay::cache::store_file_in_first(&self.dirs, &self.side, body.to_string().as_bytes())
        {
            self.saved = self.offset;
            if let Some(temp) = &self.temp {
                let mut current = CURRENT.lock().unwrap();
                current.retain(|(side, ..)| side != &self.side);
                current.push((self.side.clone(), temp.clone(), path.display().to_string()));
            }
        }
    }
}

/// The copies in progress of the run, by the name of each side file: its
/// temporary file and its side file, for the words of an interruption
/// (T-145); several while files go at once (T-297).
static CURRENT: std::sync::Mutex<Vec<(String, String, String)>> = std::sync::Mutex::new(Vec::new());

/// The temporary file and the side file of the copy in progress that wrote
/// its side file last, if one did.
pub fn current() -> Option<(String, String)> {
    CURRENT.lock().unwrap().last().map(|(_, temp, side)| (temp.clone(), side.clone()))
}

/// The part of the copy whose side file is `side`, when it holds bytes.
pub(super) fn part_of(side: &str) -> Option<(String, String)> {
    let current = CURRENT.lock().unwrap();
    current.iter().find(|(name, ..)| name == side).map(|(_, temp, path)| (temp.clone(), path.clone()))
}

/// The bytes that the side files of the copies in progress name: more of them
/// than before shows that the way carried some.
pub(super) fn bytes_in_parts() -> u64 {
    let paths: Vec<String> = CURRENT.lock().unwrap().iter().map(|(.., path)| path.clone()).collect();
    let kept = paths.iter().filter_map(|path| std::fs::read_to_string(path).ok());
    let kept = kept.filter_map(|text| serde_json::from_str::<serde_json::Value>(&text).ok());
    kept.map(|v| {
        let chunks = v["chunks"].as_array().map_or(0, Vec::len) as u64;
        v["offset"].as_u64().unwrap_or(0) + chunks * v["chunk"].as_u64().unwrap_or(0)
    })
    .sum()
}

/// The temporary file and the side file of each copy in progress.
pub fn each_current() -> Vec<(String, String)> {
    CURRENT.lock().unwrap().iter().map(|(_, temp, side)| (temp.clone(), side.clone())).collect()
}

/// The local temporary file of a copy down, open, and the bytes in it: the
/// one that `progress` names, cut at its offset, when it holds that many and
/// the source has as many (`size`); else a new one beside `target`, private.
/// A copy in `chunks` keeps the bytes past the offset: its chunks.
pub fn local_temp(
    target: &Path,
    size: u64,
    progress: &mut Progress,
    chunks: bool,
) -> Result<(PathBuf, File, u64), Failed> {
    if let Some(temp) = progress.temp.clone() {
        let path = PathBuf::from(&temp);
        let fits = progress.offset <= size
            && std::fs::metadata(&path).is_ok_and(|m| m.is_file() && m.len() >= progress.offset);
        let opened = fits.then(|| std::fs::OpenOptions::new().read(true).write(true).open(&path).ok()).flatten();
        if let Some(mut file) = opened {
            let cut = if chunks && progress.chunk > 0 { Ok(()) } else { file.set_len(progress.offset) };
            if cut.and_then(|()| file.seek(SeekFrom::Start(0))).is_ok() {
                return Ok((path, file, progress.offset));
            }
        }
        let _ = std::fs::remove_file(&path);
    }
    let leaf = target.file_name().and_then(|n| n.to_str()).unwrap_or("file");
    let temp = target.with_file_name(transfer::temp_name(leaf));
    let file = transfer::create_private(&temp).map_err(|e| {
        let dir = target.parent().map(|d| d.display().to_string()).unwrap_or_default();
        // NotFound in a directory that is there: the name was refused (T-1039).
        let missing = e.kind() == std::io::ErrorKind::NotFound && !transfer::is_local_dir(&dir);
        let said = podssh_ws::text::said(&e);
        Failed::new(Fault::CantCreate, transfer::not_made(&target.display().to_string(), &dir, missing, &said))
    })?;
    progress.begin(&target.display().to_string(), &temp.display().to_string());
    Ok((temp, file, 0))
}

/// Read the first `n` bytes of `reader` into `hasher`: the part of a file
/// that an earlier attempt sent, which the digest covers too.
pub fn hash_prefix(reader: &mut impl Read, hasher: &mut Sha256, n: u64) -> std::io::Result<()> {
    let mut left = n;
    let mut buf = vec![0u8; 1 << 20];
    while left > 0 {
        let want = buf.len().min(usize::try_from(left).unwrap_or(usize::MAX));
        let got = reader.read(&mut buf[..want])?;
        if got == 0 {
            return Err(std::io::Error::new(std::io::ErrorKind::UnexpectedEof, "the file is shorter than its offset"));
        }
        hasher.update(&buf[..got]);
        left -= got as u64;
    }
    Ok(())
}

#[path = "resume_lock.rs"]
mod side_lock;
#[cfg(all(test, unix))]
use side_lock::still_named;
pub(super) use side_lock::{held, SideLock};

#[cfg(test)]
#[path = "resume_tests.rs"]
mod tests;
