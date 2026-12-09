use super::*;

/// A FIFO with no writer, or a device, named where a private file of
/// the cache goes is refused at once, with no wait at its open (T-1239).
#[test]
fn a_fifo_or_a_device_is_refused_with_no_wait() {
    let dir = std::env::temp_dir().join(format!("podssh-cache-fifo-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let fifo = dir.join("fifo");
    let name = std::ffi::CString::new(fifo.as_os_str().as_encoded_bytes()).unwrap();
    // SAFETY: a valid C string; mkfifo reads it and keeps nothing.
    assert_eq!(unsafe { libc::mkfifo(name.as_ptr(), 0o600) }, 0, "{}", std::io::Error::last_os_error());
    for path in [fifo.as_path(), Path::new("/dev/zero")] {
        let started = std::time::Instant::now();
        let why = read_private_up_to(path, MAX_FILE).unwrap_err();
        assert_eq!(why, format!("{} is not a regular file", path.display()));
        assert!(started.elapsed() < std::time::Duration::from_secs(5), "{why}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}
