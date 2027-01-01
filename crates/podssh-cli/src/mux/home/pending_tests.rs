//! The record of the commands that are out, over the death of its process:
//! here a process dies by letting its file go with nothing said.

use super::*;
use crate::mux::home::tests::scratch;

/// Each command of `ids` goes out.
async fn out(records: &Arc<Records>, ids: &[&str]) -> Vec<Pending> {
    let mut all = Vec::new();
    for id in ids {
        let mut pending = records.put(id).done().await.unwrap();
        pending.admitted = true;
        all.push(pending);
    }
    all
}

/// The process of `records` is gone, and with it the lock of its file.
fn dies(records: &Arc<Records>) {
    records.disk.lock().unwrap().file = None;
}

fn told(dir: &Path) -> (Vec<String>, u64, usize) {
    let mut left = Left::default();
    let files = collect(dir, &mut left).unwrap();
    let mut ids: Vec<String> = left.rows.into_iter().map(|row| row.id).collect();
    ids.sort();
    (ids, left.unnamed, files.len())
}

fn names(ids: &[&str]) -> Vec<String> {
    ids.iter().map(|id| id.to_string()).collect()
}

#[tokio::test]
async fn what_was_out_is_named_after_the_death_and_nothing_else() {
    let dir = scratch("ids");
    let at = dir.join("m.pending");
    assert_eq!(told(&at), (vec![], 0, 0), "a machine that never ran");
    let records = Records::of(at.clone());
    let mut all = out(&records, &["runs", "over", "lost"]).await;
    drop(all.pop());
    all.pop().unwrap().over();
    // It was refused at the last look: it never went.
    drop(records.put("refused").done().await.unwrap());
    records.settle().await;
    assert_eq!(told(&at), (vec![], 0, 0), "a process that lives answers itself");
    dies(&records);
    assert_eq!(told(&at), (names(&["lost", "runs"]), 0, 1));

    // The next process goes on in the same file, and knows them.
    let next = Records::of(at.clone());
    let new = out(&next, &["new"]).await;
    let found = next.found();
    assert_eq!((found.rows.len(), found.files.len(), std::fs::read_dir(&at).unwrap().count()), (2, 1, 1));
    // What its report holds is not said again, and its file goes with that.
    let mut left = Left { files: found.files, ..Left::default() };
    assert_eq!((collect(&at, &mut left).unwrap().len(), left.rows.len()), (1, 0));
    drop(new);
    std::fs::remove_dir_all(dir).unwrap();
}

/// The file has one length for ever, however many commands are lost: of the
/// oldest only the number is left.
#[tokio::test]
async fn the_file_never_grows() {
    let dir = scratch("ids-many");
    let at = dir.join("m.pending");
    let records = Records::of(at.clone());
    records.settle().await;
    // By its path: a directory of Windows has the size of an open file late.
    let len = |e: std::io::Result<std::fs::DirEntry>| std::fs::metadata(e.unwrap().path()).unwrap().len();
    let size = || std::fs::read_dir(&at).unwrap().map(len).collect::<Vec<_>>();
    let want = [(ROW * (ROWS + 1)) as u64];
    assert_eq!(size(), want);
    for n in 0..ROWS + 40 {
        drop(out(&records, &[&format!("lost-{n}")]).await);
        records.settle().await;
    }
    let held: Vec<String> = (0..ROWS + 7).map(|n| format!("held-{n}")).collect();
    let held = out(&records, &held.iter().map(String::as_str).collect::<Vec<_>>()).await;
    assert_eq!(size(), want);
    held.iter().for_each(Pending::over);
    records.settle().await;
    dies(&records);
    let (ids, unnamed, _) = told(&at);
    assert_eq!((ids, unnamed), (vec![], (ROWS + 40) as u64), "all lost ones are counted, and no other");
    std::fs::remove_dir_all(dir).unwrap();
}

/// A file whose bytes cannot be written any more, and that can be made empty:
/// so a full disk answers that has to put each change in a new place.
#[cfg(target_os = "linux")]
fn full() -> File {
    use std::os::fd::{AsRawFd, FromRawFd};
    // SAFETY: a new descriptor of this test's own, which `File` owns.
    let file = unsafe { File::from_raw_fd(libc::memfd_create(c"rows".as_ptr(), libc::MFD_ALLOW_SEALING)) };
    file.set_len((ROW * (ROWS + 1)) as u64).unwrap();
    // SAFETY: the descriptor above.
    assert_eq!(unsafe { libc::fcntl(file.as_raw_fd(), libc::F_ADD_SEALS, libc::F_SEAL_WRITE) }, 0);
    file
}

/// A disk that takes no row stops no command; only the names are gone. One
/// that takes nothing at all refuses it, as nobody would know of it later.
#[cfg(target_os = "linux")]
#[tokio::test]
async fn a_full_disk_stops_no_command() {
    let dir = scratch("ids-full");
    let at = dir.join("m.pending");
    let records = Records::of(at.clone());
    records.settle().await;
    let before = out(&records, &["before"]).await;
    let change = |file: File| {
        let mut disk = records.disk.lock().unwrap();
        let (old, name) = disk.file.take().unwrap();
        disk.file = Some((file, name));
        old
    };
    // /dev/full can be neither written nor made empty.
    let real = change(OpenOptions::new().read(true).write(true).open("/dev/full").unwrap());
    let refused = records.put("none").done().await.err().unwrap();
    assert_eq!((refused.code, refused.kind), ("command_record", Kind::Retry));
    change(full());
    let blind = out(&records, &["blind"]).await;
    let sealed = change(real);
    assert_eq!(sealed.metadata().unwrap().len(), 0, "the empty file says that no name is known");
    before.iter().chain(&blind).for_each(Pending::over);
    records.settle().await;
    // The same in the file that the next process finds.
    records.disk.lock().unwrap().empty().unwrap();
    dies(&records);
    assert_eq!(told(&at), (vec![], 1, 1));
    std::fs::remove_dir_all(dir).unwrap();
}

/// A file that a kill or another program broke says that it does not know.
#[test]
fn a_broken_file_certifies_nothing() {
    let dir = scratch("ids-broken");
    let head = line(&format!("{HEAD} 2"));
    let good = line(&format!("{:013} good", now_ms()));
    for (n, (bytes, ids, unnamed)) in [
        (vec![], 0, 1),
        (head.to_vec(), 0, 2),
        ([head, good, line("")].concat(), 1, 2),
        ([head, line("what is this"), good].concat(), 1, 3),
        ([&head[..], &good[..40]].concat(), 0, 3),
        (vec![0xff; ROW], 0, 1),
    ]
    .into_iter()
    .enumerate()
    {
        let at = dir.join(n.to_string());
        std::fs::create_dir(&at).unwrap();
        std::fs::write(at.join("a.ids"), bytes).unwrap();
        std::fs::write(at.join("other"), "no record").unwrap();
        let (names, more, files) = told(&at);
        assert_eq!((names.len(), more, files), (ids, unnamed, 1), "row {n}");
    }
    std::fs::remove_dir_all(dir).unwrap();
}
