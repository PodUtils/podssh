//! The bytes of a key, a certificate or a signature file, read within a
//! bound (T-966): `podssh keygen -l -f /dev/zero` read until the memory ran
//! out. No such file comes near 1 MiB: an RSA key of 16384 bits is under
//! 13 KiB, a certificate of many principals a few KiB. A `known_hosts` file
//! has its own bound, 16 MiB. And a library's error about such a file, in
//! podssh's words (T-974).

use std::io::{self, Read};
use std::path::Path;
use std::time::Duration;

use zeroize::Zeroizing;

/// The most bytes of a key, a certificate or a signature file.
pub const MOST: u64 = 1 << 20;

/// The bytes of `path`; a file past [`MOST`] is an error of the kind
/// `InvalidData` that says so, read no further.
pub fn read(path: &Path) -> io::Result<Zeroizing<Vec<u8>>> {
    let file = open(path)?;
    let mut bytes = Zeroizing::new(Vec::new());
    file.take(MOST + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MOST {
        let why = format!("it is larger than {} MiB, which no key, certificate or signature is", MOST >> 20);
        return Err(io::Error::new(io::ErrorKind::InvalidData, why));
    }
    Ok(bytes)
}

/// A file opened by [`open`]: the bytes of a pipe that the open read to
/// learn whether a program writes to it, then the rest.
pub type KeyReader = io::Chain<io::Cursor<Zeroizing<Vec<u8>>>, std::fs::File>;

/// `path` opened to read a key, a certificate or a signature. Its open
/// waited for ever on a pipe (FIFO) that no program writes to, so that
/// `podssh keygen -y -f FIFO` and `podssh agent add FIFO` hung with no line
/// (T-1194): such a pipe is refused after [`NO_WRITER_WAIT`], in which a
/// writer that starts beside podssh (`mkfifo k; cat key > k &`) can open
/// its end. A pipe that a program writes to, as `<(cat key)` gives, is read
/// as before, and so is a device.
pub fn open(path: &Path) -> io::Result<KeyReader> {
    open_waiting(path, NO_WRITER_WAIT, || ())
}

/// How long [`open`] waits for the writer of a pipe that has none.
pub const NO_WRITER_WAIT: Duration = Duration::from_secs(1);

/// [`open`] with the wait given; `none_yet` runs each time the pipe is found
/// with no writer, before the wait goes on.
fn open_waiting(path: &Path, wait: Duration, mut none_yet: impl FnMut()) -> io::Result<KeyReader> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::{FileTypeExt, OpenOptionsExt};
        let mut file = std::fs::OpenOptions::new().read(true).custom_flags(libc::O_NONBLOCK).open(path)?;
        let mut head = Zeroizing::new(Vec::new());
        if file.metadata()?.file_type().is_fifo() {
            // A read that does not wait: an end of file is a pipe with no
            // writer; "would block" is a writer that has not written yet.
            // The descriptor stays open while the wait goes on, so that a
            // writer's open succeeds and its write meets a reader.
            let mut buf = Zeroizing::new([0u8; 4096]);
            let until = std::time::Instant::now() + wait;
            loop {
                match file.read(&mut buf[..]) {
                    Ok(0) if std::time::Instant::now() < until => {
                        none_yet();
                        std::thread::sleep(Duration::from_millis(10));
                        continue;
                    }
                    Ok(0) => {
                        let why = "it is a pipe (FIFO) that no program writes to";
                        return Err(io::Error::new(io::ErrorKind::InvalidInput, why));
                    }
                    Ok(n) => head.extend_from_slice(&buf[..n]),
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => {}
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                    Err(e) => return Err(e),
                }
                break;
            }
        }
        // Reads wait again, as a reader of a pipe or a terminal expects.
        use std::os::fd::AsRawFd;
        let fd = file.as_raw_fd();
        // SAFETY: fcntl on a descriptor that `file` owns and keeps open.
        let flags = unsafe { libc::fcntl(fd, libc::F_GETFL) };
        if flags >= 0 {
            // SAFETY: as above; only the O_NONBLOCK bit changes.
            unsafe { libc::fcntl(fd, libc::F_SETFL, flags & !libc::O_NONBLOCK) };
        }
        Ok(io::Cursor::new(head).chain(file))
    }
    #[cfg(not(unix))]
    {
        let _ = (wait, &mut none_yet);
        Ok(io::Cursor::new(Zeroizing::new(Vec::new())).chain(std::fs::File::open(path)?))
    }
}

/// Whether `path` is a pipe (a FIFO, or `/dev/fd/N` of `<(...)`), by its
/// metadata alone: no open, so no wait and no byte read.
pub fn is_pipe(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::FileTypeExt;
        std::fs::metadata(path).is_ok_and(|m| m.file_type().is_fifo())
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        false
    }
}

/// The text of `path`, as [`read`]; bytes that are not UTF-8 are refused,
/// as a key file is text.
pub fn read_text(path: &Path) -> io::Result<Zeroizing<String>> {
    let bytes = read(path)?;
    match std::str::from_utf8(&bytes) {
        Ok(text) => Ok(Zeroizing::new(text.to_string())),
        Err(_) => Err(io::Error::new(io::ErrorKind::InvalidData, "it is not text, as a key file is")),
    }
}

/// [`read_text`], its failure as a line: `PATH: why`, with no `(os error N)`.
pub fn text_of(path: &Path) -> Result<Zeroizing<String>, String> {
    read_text(path).map_err(|e| format!("{}: {}", path.display(), podssh_ws::text::said(&e)))
}

/// [`read`], its failure as [`text_of`] says it.
pub fn bytes_of(path: &Path) -> Result<Zeroizing<Vec<u8>>, String> {
    read(path).map_err(|e| format!("{}: {}", path.display(), podssh_ws::text::said(&e)))
}

/// The one warning of a private key file that others can read, or none
/// (T-1211): each reader of a key file the user names (`ssh -i`, `agent
/// add`, `keygen -y`, `-s`, `-Y sign`, `-p`, `-c`) says this line and goes
/// on. OpenSSH refuses such a key; on the hosts podssh targets `chmod` may
/// do nothing, and the manual says so.
pub fn readable_by_others(path: &Path) -> Option<String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(path).ok()?.permissions().mode() & 0o777;
        (mode & 0o077 != 0).then(|| {
            format!("warning: the key file {} can be read by others (mode {mode:04o}); using it anyway", path.display())
        })
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        None
    }
}

/// The words of a key library's error, by what it names: a key whose text
/// is cut said "Base64 decoding error: invalid length at 160", one whose
/// lengths are wrong "SshKey: length invalid". The library's own text stays
/// where no row knows it.
const WORDS: &[(&str, &str)] = &[
    ("Base64", "its base64 text is cut or damaged"),
    ("length invalid", "a length inside it is wrong: the file is cut or damaged"),
    ("did not contain valid UTF-8", "it is not text, as a key file is"),
    ("unexpected trailing data", "it has bytes after its end"),
    ("PEM", "its PEM armour is damaged"),
];

/// The names that russh puts before an error of the library under it.
const LIBRARIES: &[&str] = &["SshKey: ", "SshEncoding: ", "Der: ", "Spki: ", "Pkcs1: ", "Pkcs8: ", "Sec1: "];

/// A key library's error about a file, as a sentence of podssh's: a row's
/// words, else the error without the name of its library.
pub fn why(e: &dyn std::fmt::Display) -> String {
    let said = podssh_ws::text::said(e);
    if let Some((_, words)) = WORDS.iter().find(|(mark, _)| said.contains(mark)) {
        return (*words).to_string();
    }
    LIBRARIES.iter().find_map(|name| said.strip_prefix(name)).map_or_else(|| said.clone(), str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str, bytes: &[u8]) -> std::path::PathBuf {
        let path = std::env::temp_dir().join(format!("podssh-key-text-{name}-{}", std::process::id()));
        std::fs::write(&path, bytes).unwrap();
        path
    }

    /// Each file and what the reader makes of it: its text, or the words
    /// of its refusal.
    #[test]
    fn a_file_is_read_within_its_bound_and_as_text() {
        let most = MOST as usize;
        let cases: [(&str, Vec<u8>, Result<usize, &str>); 4] = [
            ("small", b"ssh-ed25519 AAAA k\n".to_vec(), Ok(19)),
            ("most", vec![b'a'; most], Ok(most)),
            ("past", vec![b'a'; most + 1], Err("larger than 1 MiB, which no key, certificate or signature is")),
            ("binary", vec![0xff, 0xfe, 0x00], Err("it is not text, as a key file is")),
        ];
        for (name, bytes, want) in cases {
            let path = scratch(name, &bytes);
            let got = text_of(&path).map(|text| text.len());
            let _ = std::fs::remove_file(&path);
            match (got, want) {
                (Ok(len), Ok(want)) => assert_eq!(len, want, "{name}"),
                (Err(why), Err(want)) => {
                    assert!(why.contains(want) && why.starts_with(&path.display().to_string()), "{name}: {why}")
                }
                (got, want) => panic!("{name}: {got:?}, not {want:?}"),
            }
        }
        let missing = text_of(Path::new("/nonexistent/podssh-key")).unwrap_err();
        assert!(!missing.contains("os error"), "{missing}");
    }

    #[cfg(unix)]
    fn fifo(name: &str) -> (std::path::PathBuf, std::path::PathBuf) {
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("podssh-fifo-{name}-{}-{nanos}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let fifo = dir.join("key");
        let c = std::ffi::CString::new(fifo.to_str().unwrap()).unwrap();
        // SAFETY: a path in a directory of this test.
        assert_eq!(unsafe { libc::mkfifo(c.as_ptr(), 0o600) }, 0);
        (dir, fifo)
    }

    /// A pipe (FIFO) with no writer is refused after a short wait, not
    /// waited on for ever.
    #[cfg(unix)]
    #[test]
    fn a_fifo_with_no_writer_is_refused_after_a_short_wait() {
        let (dir, fifo) = fifo("none");
        let started = std::time::Instant::now();
        let why = text_of(&fifo).unwrap_err();
        assert!(why.contains("it is a pipe (FIFO) that no program writes to") && !why.contains("os error"), "{why}");
        let took = started.elapsed();
        assert!(took >= NO_WRITER_WAIT && took < Duration::from_secs(30), "{took:?}");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A writer that opens after the pipe was found with none is read whole,
    /// whether it writes at once or only after the open returned. The writer
    /// starts from the reader's own report that there is none, so no order
    /// of the threads changes the result.
    #[cfg(unix)]
    #[test]
    fn a_fifo_waits_for_its_writer() {
        for late in [false, true] {
            let (dir, fifo) = fifo("late");
            let (go, wait_for_go) = std::sync::mpsc::channel::<()>();
            let mut waiting = Some(wait_for_go);
            let mut writer = None;
            let opened = open_waiting(&fifo, Duration::from_secs(30), || {
                let Some(wait_for_go) = waiting.take() else { return };
                let fifo = fifo.clone();
                writer = Some(std::thread::spawn(move || {
                    let mut w = std::fs::OpenOptions::new().write(true).open(&fifo).unwrap();
                    if late {
                        wait_for_go.recv().unwrap();
                    }
                    std::io::Write::write_all(&mut w, b"ssh-ed25519 AAAA key\n").unwrap();
                }));
            });
            let _ = go.send(());
            let mut text = String::new();
            opened.unwrap().read_to_string(&mut text).unwrap();
            writer.expect("the pipe was found with no writer").join().unwrap();
            assert_eq!(text, "ssh-ed25519 AAAA key\n", "late: {late}");
            std::fs::remove_dir_all(&dir).unwrap();
        }
    }

    /// The reader stops at the bound: a file with no end is refused, not
    /// read whole.
    #[cfg(unix)]
    #[test]
    fn a_file_with_no_end_is_refused_at_the_bound() {
        let why = text_of(Path::new("/dev/zero")).unwrap_err();
        assert!(why.contains("larger than 1 MiB"), "{why}");
    }

    /// Each mode and whether its file is said: any bit of the group or of
    /// the others, and only those; a file that is not there says nothing.
    #[cfg(unix)]
    #[test]
    fn a_mode_that_others_can_read_is_said_and_a_private_one_is_not() {
        use std::os::unix::fs::PermissionsExt;
        let path = scratch("mode", b"k");
        for (mode, said) in [(0o600, false), (0o640, true), (0o604, true), (0o644, true), (0o400, false), (0o610, true)]
        {
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode)).unwrap();
            let line = readable_by_others(&path);
            assert_eq!(line.is_some(), said, "{mode:o}");
            if let Some(line) = line {
                assert!(line.ends_with(&format!("(mode {mode:04o}); using it anyway")), "{line}");
            }
        }
        let _ = std::fs::remove_file(&path);
        assert!(readable_by_others(&path).is_none());
    }

    #[test]
    fn a_library_s_error_is_said_in_podssh_s_words() {
        for (library, words) in [
            ("Base64 decoding error: invalid length at 160", "its base64 text is cut or damaged"),
            ("SshKey: length invalid", "a length inside it is wrong: the file is cut or damaged"),
            ("stream did not contain valid UTF-8", "it is not text, as a key file is"),
            ("an error of no row (os error 5)", "an error of no row"),
            ("Pkcs8: unknown scheme", "unknown scheme"),
            ("SshKey: algorithm unknown", "algorithm unknown"),
        ] {
            assert_eq!(why(&library), words, "{library}");
        }
    }
}
