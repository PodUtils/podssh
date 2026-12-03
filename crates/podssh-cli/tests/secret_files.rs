//! The one reader of a secret file (`podssh_cli::secret_file`): a regular
//! file of this user that others cannot read, at its own path and never
//! through a link, is read; each other path is refused by one true line that
//! names the file and its cause and holds no byte of the file, and the run
//! that refuses it exits 78. One table of modes, one of the kinds of path,
//! and one of the readers of podssh's secret files, each of which refuses
//! a link as the one reader does. The checks of a mode and of a link are
//! Unix's, so the file is Unix's alone; on Windows the reader checks the
//! access list of the handle, as the cache's own tests of it do.
#![cfg(unix)]

use std::path::{Path, PathBuf};

use podssh_cli::secret_file::{read, read_up_to, EXIT, MOST};

/// What each file of the tests holds, which no refusal may say.
const SECRET: &str = "sesame-of-the-secret-files-test";

/// A private directory of one test, removed when the test ends, pass or
/// fail.
struct Dir(PathBuf);

impl Dir {
    fn new(tag: &str) -> Dir {
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().subsec_nanos();
        let dir = std::env::temp_dir().join(format!("podssh-secret-files-{tag}-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::set_permissions(&dir, mode(0o700)).unwrap();
        Dir(dir)
    }

    fn at(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    /// A file of `text` with the mode `bits`.
    fn file(&self, name: &str, text: &[u8], bits: u32) -> PathBuf {
        let path = self.at(name);
        std::fs::write(&path, text).unwrap();
        std::fs::set_permissions(&path, mode(bits)).unwrap();
        path
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn mode(bits: u32) -> std::fs::Permissions {
    <std::fs::Permissions as std::os::unix::fs::PermissionsExt>::from_mode(bits)
}

/// A refusal's line: it names the file, says `cause`, and holds no byte of
/// the secret.
fn refused_in_words(path: &Path, why: &str, cause: &str) {
    let shown = path.display().to_string();
    assert!(why.contains(&shown), "{shown}: the line names no file: {why}");
    assert!(why.contains(cause), "{shown}: the line does not say {cause:?}: {why}");
    assert!(!why.contains(SECRET), "{shown}: the line holds the secret");
    assert!(!why.contains('\n'), "{shown}: more than one line: {why}");
}

#[test]
fn a_secret_file_refused_is_a_configuration_error() {
    assert_eq!(EXIT, 78);
    assert_eq!(MOST, 64 * 1024);
}

/// The mode alone decides, for a file of this user at its own path: no bit
/// of 0077, or the line names the mode and the remedy.
#[test]
fn a_file_is_read_only_when_its_mode_closes_it_to_others() {
    let dir = Dir::new("modes");
    let table: &[(u32, bool)] = &[
        (0o600, true),
        (0o400, true),
        (0o700, true),
        (0o640, false),
        (0o604, false),
        (0o644, false),
        (0o660, false),
        (0o620, false),
        (0o602, false),
        (0o610, false),
        (0o601, false),
        (0o666, false),
    ];
    for &(bits, read_it) in table {
        let path = dir.file(&format!("secret-{bits:o}"), format!("{SECRET}\n").as_bytes(), bits);
        match (read(&path), read_it) {
            (Ok(text), true) => assert_eq!(text, format!("{SECRET}\n"), "mode {bits:04o}"),
            (Err(why), false) => {
                refused_in_words(&path, &why, &format!("{bits:04o}"));
                assert!(why.contains("others can read it") && why.contains("chmod 600"), "{why}");
            }
            (Ok(_), false) => panic!("mode {bits:04o} was read"),
            (Err(why), true) => panic!("mode {bits:04o} was refused: {why}"),
        }
    }
}

/// Each path that is no private regular file at its own path, with the cause
/// that its line says. A link to a private file is refused as a link: the
/// file that it names would pass; so is a file with a second name.
#[test]
fn each_path_that_is_no_regular_file_of_its_own_is_refused_with_its_cause() {
    let dir = Dir::new("kinds");
    let target = dir.file("target", SECRET.as_bytes(), 0o600);
    assert_eq!(read(&target).expect("the private file itself"), SECRET);
    let link = dir.at("link");
    std::os::unix::fs::symlink(&target, &link).unwrap();
    let dangling = dir.at("dangling");
    std::os::unix::fs::symlink(dir.at("gone"), &dangling).unwrap();
    let to_dir = dir.at("to-dir");
    std::os::unix::fs::symlink(&dir.0, &to_dir).unwrap();
    let large = dir.file("large", &vec![b'x'; MOST as usize + 1], 0o600);
    let binary = dir.file("binary", &[0xff, 0xfe, 0x00, 0x80], 0o600);
    // A hard link: both names of the file are refused, as either can be the
    // second name of another file of the user's.
    let shared = dir.file("shared", SECRET.as_bytes(), 0o600);
    let hard = dir.at("hard");
    std::fs::hard_link(&shared, &hard).unwrap();
    let sub = dir.at("sub");
    std::fs::create_dir(&sub).unwrap();
    std::fs::set_permissions(&sub, mode(0o700)).unwrap();
    let table: Vec<(PathBuf, &str)> = vec![
        (link, "symbolic link"),
        (dangling, "symbolic link"),
        (to_dir, "symbolic link"),
        (dir.at("missing"), "no such file"),
        (dir.at("no-dir").join("missing"), "does not exist"),
        (sub, "not a regular file"),
        (hard, "a hard link"),
        (shared, "2 names"),
        (large, "more than 64 KiB"),
        (binary, "not text"),
    ];
    for (path, cause) in &table {
        let why = read(path).expect_err(cause);
        refused_in_words(path, &why, cause);
    }
    // A cap of the caller's own.
    let small = dir.file("small", b"12345", 0o600);
    refused_in_words(&small, &read_up_to(&small, 4).expect_err("over the cap"), "more than");
    assert_eq!(read_up_to(&small, 5).expect("at the cap"), "12345");
}

/// A FIFO is no regular file, and its open does not wait for a writer.
#[test]
fn a_fifo_is_refused_at_once() {
    let dir = Dir::new("fifo");
    let fifo = dir.at("fifo");
    let name = std::ffi::CString::new(fifo.as_os_str().as_encoded_bytes()).unwrap();
    // SAFETY: a valid C string; mkfifo reads it and keeps nothing.
    if unsafe { libc::mkfifo(name.as_ptr(), 0o600) } != 0 {
        eprintln!("did not run: this host makes no FIFO: {}", std::io::Error::last_os_error());
        return;
    }
    let (tx, rx) = std::sync::mpsc::channel();
    let path = fifo.clone();
    std::thread::spawn(move || {
        let _ = tx.send(read(&path));
    });
    let got = rx.recv_timeout(std::time::Duration::from_secs(20)).expect("the read of a FIFO hung");
    refused_in_words(&fifo, &got.expect_err("a FIFO"), "not a regular file");
}

/// Each reader of a secret file of podssh goes through the one reader: a
/// link to a private file, which each would read at its own path, is
/// refused with 78, by a line that names the link, never the secret.
#[test]
fn each_reader_of_a_secret_refuses_a_link_and_a_file_open_to_others() {
    let readers: [(&str, Reader); 8] = [
        ("--gsr-secret-file", gsr),
        ("PODSSH_CF_ACCESS_CLIENT_SECRET_FILE", access),
        ("--proxy-auth-file", proxy_auth),
        ("--shadowsocks", shadowsocks),
        ("--vless", vless),
        ("--trojan", trojan),
        ("--tuic", tuic),
        ("--hysteria", hysteria),
    ];
    let dir = Dir::new("readers");
    let target = dir.file("target", format!("{SECRET}\n").as_bytes(), 0o600);
    let link = dir.at("link");
    std::os::unix::fs::symlink(&target, &link).unwrap();
    let open = dir.file("open", format!("{SECRET}\n").as_bytes(), 0o644);
    for (name, reader) in readers {
        for (path, cause) in [(&link, "symbolic link"), (&open, "chmod 600")] {
            let (code, why) = match reader(path.to_str().unwrap()) {
                Ok(()) => panic!("{name}: {} was read", path.display()),
                Err(refused) => refused,
            };
            assert_eq!(code, 78, "{name}: {why}");
            // One form for each reader (T-1108): the source, a colon, then
            // the file, named once at the start of why.
            let form = format!("{name}: {}", path.display());
            assert!(why.starts_with(&form), "{name}: not of the one form {form:?}: {why}");
            refused_in_words(path, &why, cause);
        }
    }
}

/// A reader of a secret file of podssh: its code and its line when it refuses.
type Reader = fn(&str) -> Result<(), (i32, String)>;

fn gsr(p: &str) -> Result<(), (i32, String)> {
    podssh_cli::gsr::read(p, "--gsr-secret-file").map(|_| ()).map_err(|r| (r.code, r.message))
}

fn access(p: &str) -> Result<(), (i32, String)> {
    podssh_cli::access::secret_file("PODSSH_CF_ACCESS_CLIENT_SECRET_FILE", p).map(|_| ()).map_err(|m| (78, m))
}

fn proxy_auth(p: &str) -> Result<(), (i32, String)> {
    podssh_cli::pipe::credentials::Credentials::read(p).map(|_| ()).map_err(|r| (r.code, r.message))
}

fn shadowsocks(p: &str) -> Result<(), (i32, String)> {
    podssh_cli::shadowsocks::read(p).map(|_| ()).map_err(|r| (r.code, r.message))
}

fn vless(p: &str) -> Result<(), (i32, String)> {
    podssh_cli::vless::read(p).map(|_| ()).map_err(|r| (r.code, r.message))
}

fn trojan(p: &str) -> Result<(), (i32, String)> {
    podssh_cli::trojan::read(p).map(|_| ()).map_err(|r| (r.code, r.message))
}

fn tuic(p: &str) -> Result<(), (i32, String)> {
    podssh_cli::tuic::read(p).map(|_| ()).map_err(|r| (r.code, r.message))
}

fn hysteria(p: &str) -> Result<(), (i32, String)> {
    podssh_cli::hysteria::read(p).map(|_| ()).map_err(|r| (r.code, r.message))
}
