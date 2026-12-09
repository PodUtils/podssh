//! Each kind of path that a user can name where a file is asked: one rule,
//! one line in podssh's words, at once (T-1235).

use super::*;
use std::path::PathBuf;
use std::time::Duration;

/// A directory of one test, removed when it ends.
struct Dir(PathBuf);

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn dir() -> Dir {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().subsec_nanos();
    let dir = std::env::temp_dir().join(format!("podssh-public-file-{}-{nanos}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    Dir(dir)
}

/// [`read_public`] of `path` in a thread, so that a read that waits fails
/// the test instead of hanging it.
fn read_bounded(path: &Path, most: u64) -> std::io::Result<Vec<u8>> {
    let (tx, rx) = std::sync::mpsc::channel();
    let path = path.to_path_buf();
    std::thread::spawn(move || {
        let _ = tx.send(read_public(&path, most));
    });
    rx.recv_timeout(Duration::from_secs(10)).unwrap_or_else(|_| panic!("the read waited"))
}

#[test]
fn each_path_that_is_no_file_of_the_bound_is_refused_at_once_in_podssh_words() {
    let dir = dir();
    let fifo = dir.0.join("fifo");
    let name = std::ffi::CString::new(fifo.as_os_str().as_encoded_bytes()).unwrap();
    // SAFETY: a valid C string; mkfifo reads it and keeps nothing.
    let made_fifo = unsafe { libc::mkfifo(name.as_ptr(), 0o600) } == 0;
    if !made_fifo {
        eprintln!("the FIFO's row did not run: {}", std::io::Error::last_os_error());
    }
    let large = dir.0.join("large");
    std::fs::write(&large, [b'x'; 2048]).unwrap();
    let small = dir.0.join("small");
    std::fs::write(&small, b"ok\n").unwrap();
    // (the path, the kind of the error, the words of its line)
    let rows: Vec<(PathBuf, ErrorKind, &str)> = vec![
        (PathBuf::from("/dev/zero"), ErrorKind::InvalidInput, "a device, not a regular file"),
        (dir.0.clone(), ErrorKind::InvalidInput, "a directory, not a file"),
        (dir.0.join("missing"), ErrorKind::NotFound, "no such file"),
        (dir.0.join("gone/missing"), ErrorKind::NotFound, "does not exist"),
        (large.clone(), ErrorKind::FileTooLarge, "holds more than 1 KiB"),
    ];
    let fifo_row = (fifo.clone(), ErrorKind::InvalidInput, "a pipe (FIFO), not a regular file");
    for (path, kind, words) in rows.into_iter().chain(made_fifo.then_some(fifo_row)) {
        let e = read_bounded(&path, 1024).expect_err(&path.display().to_string());
        assert_eq!(e.kind(), kind, "{}: {e}", path.display());
        let said = public_said(&path, &e);
        assert!(said.contains(words), "{}: {said}", path.display());
        assert!(!said.contains("os error") && !said.contains('\n'), "{said}");
        assert!(!said.contains("Is a directory") && !said.contains("No such file"), "the system's words: {said}");
    }
    assert_eq!(read_bounded(&small, 3).unwrap(), b"ok\n", "a file at the bound is read whole");
}
