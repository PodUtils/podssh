//! One large file in chunks (T-141), with what its copy needs beside them: the
//! digest of the side that is whole already is taken while the chunks go, so
//! that a fast way does not wait for it at the end (T-1309).

use std::path::Path;

use podssh_ssh::sftp::{FileAttributes, Sftp};
use podssh_ssh::{Connection, Log};

use super::chunks;
use super::digest::{self, Sum};
use super::link::Meter;
use super::pipe::Shape;
use super::resume::Progress;
use super::transfer::{self, Failed, Side};
use crate::exitmap::Fault;

/// What both ways need of the connection and the run.
pub(super) struct Way<'a> {
    pub sftp: &'a Sftp,
    pub handle: &'a Connection,
    pub meter: &'a Meter,
    pub shape: Shape,
    pub log: &'a Log,
}

impl Way<'_> {
    fn tasks(&self, source: &str) -> (usize, podssh_ssh::sftp::Pipeline) {
        let tasks = self.shape.tasks;
        let room = self.shape.pipe.within(self.sftp.limits().in_flight);
        self.log.verbose(&format!("{source}: chunks of {} bytes, {tasks} at once", chunks::CHUNK));
        (tasks, chunks::share(room, tasks, self.meter.through_relay()))
    }
}

/// The digest of the local `path`, on a thread of its own.
async fn local_sum(path: &Path) -> std::io::Result<Sum> {
    let path = path.to_path_buf();
    tokio::task::spawn_blocking(move || digest::of_file(&path)).await.map_err(std::io::Error::other)?
}

/// The local `source` of `size` bytes into the far `temp` of `target`; its
/// digest.
pub(super) async fn up(
    way: &Way<'_>,
    source: &str,
    target: &str,
    temp: &str,
    size: u64,
    progress: &mut Progress,
) -> Result<Sum, Failed> {
    let local = Path::new(source);
    let (tasks, each) = way.tasks(source);
    let (went, sum) = tokio::join!(
        chunks::up(way.handle, local, target, temp, size, tasks, each, progress, way.meter),
        local_sum(local)
    );
    went?;
    sum.map_err(|e| Failed::new(Fault::NoInput, format!("{source}: {e}")))
}

/// The far `source` into the local `temp`; the digest of both, and how the far
/// one was taken. A file that grew or shrank since the start fails, as it does
/// in one stream.
pub(super) async fn down(
    way: &Way<'_>,
    source: &str,
    temp: &Path,
    before: &FileAttributes,
    progress: &mut Progress,
) -> Result<(Sum, String), Failed> {
    let (size, shown) = (before.size.unwrap_or(0), temp.display());
    let here = |e: std::io::Error| Failed::new(Fault::CantCreate, format!("{shown}: {e}"));
    let (tasks, each) = way.tasks(source);
    let (went, far) = tokio::join!(
        chunks::down(way.handle, source, temp, size, tasks, each, progress, way.meter),
        transfer::far_digest(way.handle, way.sftp, source, size, Side::Source)
    );
    went?;
    if way.shape.inplace {
        let cut = std::fs::OpenOptions::new().write(true).open(temp).and_then(|f| f.set_len(size));
        cut.map_err(here)?;
    }
    match way.sftp.stat(source).await {
        Ok(now) if (now.size, now.mtime) == (before.size, before.mtime) => {}
        Ok(_) => return Err(transfer::changed(source)),
        Err(e) => return Err(transfer::from_sftp(e, Side::Source)),
    }
    let sum = local_sum(temp).await.map_err(here)?;
    let (far, how) = far?;
    transfer::compare(&sum, &far, &how, source)?;
    Ok((sum, how))
}
