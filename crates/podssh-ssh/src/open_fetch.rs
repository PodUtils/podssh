//! A file that `podssh open` names, fetched over SFTP on the session's own connection into a private
//! directory (T-1169): mode 0700 for the directory and 0600 for the file, a name of its own made
//! with no character of a path, a size limit, and nothing kept when a step fails.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use podssh_ws::text::said;
use russh::client::Handle;

use crate::handler::Client;
use crate::sftp::{FileAttributes, Limits, OpenFlags, Sftp};

/// The largest file that is fetched.
pub const MAX_FILE: u64 = 64 * 1024 * 1024;
/// The longest name that is kept.
const NAME_MAX: usize = 100;

/// The last component of `remote`, with no control character, no separator and no `:` (a stream of
/// Windows' file system), and no dot first: never empty.
pub fn safe_name(remote: &str) -> String {
    let last = remote.rsplit('/').find(|part| !part.is_empty()).unwrap_or("");
    let clean: String =
        last.chars().map(|c| if c.is_control() || matches!(c, '\\' | ':' | '/') { '_' } else { c }).collect();
    let clean = clean.trim_start_matches('.');
    let clean: String = clean.chars().take(NAME_MAX).collect();
    if clean.is_empty() {
        "file".into()
    } else {
        clean
    }
}

/// The kinds of file that run code where they are opened: an opener of the
/// desktop (`FileProtocolHandler` on Windows above all, which has no mode
/// bit to stop it; `open` of a `.terminal` on macOS) starts them, so a host
/// that asks to open one is refused, whatever `--allow-open` allows.
const RUNS_CODE: &[&str] = &[
    "action",
    "app",
    "appimage",
    "applescript",
    "application",
    "bash",
    "bat",
    "bin",
    "chm",
    "cmd",
    "com",
    "command",
    "cpl",
    "csh",
    "deb",
    "desktop",
    "dmg",
    "exe",
    "fileloc",
    "gadget",
    "hta",
    "inetloc",
    "inf",
    "iso",
    "jar",
    "js",
    "jse",
    "ksh",
    "library-ms",
    "lnk",
    "msc",
    "msi",
    "msp",
    "pif",
    "pkg",
    "pl",
    "ps1",
    "psm1",
    "py",
    "rb",
    "reg",
    "rpm",
    "run",
    "scf",
    "scpt",
    "scr",
    "settingcontent-ms",
    "sh",
    "terminal",
    "tool",
    "url",
    "vb",
    "vbe",
    "vbs",
    "webloc",
    "workflow",
    "ws",
    "wsc",
    "wsf",
    "wsh",
    "zsh",
];

/// Whether a file named `name` runs code where it is opened: its last
/// extension, in any case, is one of [`RUNS_CODE`], or it has none (a
/// program of Unix, or a name that hides its kind).
pub fn runs_code(name: &str) -> bool {
    // Windows drops trailing dots and spaces from a name: `a.exe.` is `a.exe`.
    let name = name.trim_end_matches(['.', ' ']);
    match name.rsplit_once('.') {
        Some((_, ext)) => RUNS_CODE.iter().any(|kind| kind.eq_ignore_ascii_case(ext)),
        None => true,
    }
}

/// A new directory that only this user enters; the name has 64 random bits, and one that exists is
/// not taken (a pid is not unique across PID namespaces).
fn private_dir() -> Result<PathBuf, String> {
    let base = std::env::temp_dir();
    for _ in 0..8 {
        let dir = base.join(format!("podssh-open-{:016x}", rand::random::<u64>()));
        // The mode is set on Unix alone.
        #[cfg_attr(not(unix), allow(unused_mut))]
        let mut make = std::fs::DirBuilder::new();
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut make, 0o700);
        match make.create(&dir) {
            Ok(()) => return Ok(dir),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("no directory for the file: {}", said(&e))),
        }
    }
    Err("no directory for the file: each name was taken".into())
}

fn create(path: &Path) -> std::io::Result<std::fs::File> {
    let mut open = std::fs::OpenOptions::new();
    open.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut open, 0o600);
    open.open(path)
}

/// The file at `remote` (an absolute path on the host), as a path here; its directory is added to
/// `dirs`, which the session's end removes.
pub async fn fetch(handle: &Handle<Client>, remote: &str, dirs: &Mutex<Vec<PathBuf>>) -> Result<PathBuf, String> {
    if !remote.starts_with('/') {
        return Err("the host named no absolute path".into());
    }
    let name = safe_name(remote);
    if runs_code(&name) {
        return Err(format!(
            "not opened: {name} is a kind of file that runs code where it is opened (or has no extension); copy it \
             with podssh cp to look at it"
        ));
    }
    let sftp = Sftp::open(handle, Limits::default())
        .await
        .map_err(|e| format!("{}; podssh tx send FILE moves a file where the server has no SFTP", said(&e)))?;
    let dir = private_dir()?;
    dirs.lock().unwrap_or_else(|e| e.into_inner()).push(dir.clone());
    let path = dir.join(&name);
    let done = copy(&sftp, remote, &path).await;
    let _ = sftp.close_session();
    match done {
        Ok(()) => Ok(path),
        Err(why) => {
            let _ = std::fs::remove_dir_all(&dir);
            Err(why)
        }
    }
}

async fn copy(sftp: &Sftp, remote: &str, path: &Path) -> Result<(), String> {
    let attrs = sftp.stat(remote).await.map_err(|e| said(&e))?;
    if attrs.is_dir() {
        return Err("it is a directory".into());
    }
    let size = attrs.size.unwrap_or(0);
    if size > MAX_FILE {
        return Err(format!("{size} bytes; podssh open fetches {MAX_FILE} at most"));
    }
    let file = sftp.open_file(remote, OpenFlags::READ, FileAttributes::default()).await.map_err(|e| said(&e))?;
    let mut out = create(path).map_err(|e| format!("the copy could not be made: {}", said(&e)))?;
    let mut offset = 0u64;
    while let Some(chunk) = sftp.read(&file, offset, sftp.read_len()).await.map_err(|e| said(&e))? {
        if chunk.is_empty() {
            break;
        }
        offset += chunk.len() as u64;
        // A file that grows meanwhile does not pass the limit.
        if offset > MAX_FILE {
            return Err(format!("it grew past {MAX_FILE} bytes"));
        }
        out.write_all(&chunk).map_err(|e| format!("the copy could not be written: {}", said(&e)))?;
    }
    let _ = sftp.close(&file).await;
    out.flush().map_err(|e| said(&e))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One rule: a name that a path gives is a single safe component.
    #[test]
    fn a_name_is_one_safe_component() {
        let rows = [
            ("/home/u/report.pdf", "report.pdf"),
            ("/home/u/dir/", "dir"),
            ("/home/u/.bashrc", "bashrc"),
            ("/home/u/..", "file"),
            ("/", "file"),
            ("/tmp/a\\b:c", "a_b_c"),
            ("/tmp/a\nb", "a_b"),
        ];
        for (path, want) in rows {
            assert_eq!(safe_name(path), want, "{path:?}");
        }
        assert_eq!(safe_name(&format!("/tmp/{}", "x".repeat(500))).len(), NAME_MAX);
    }

    /// One table: a file that runs code where it is opened is refused, in any
    /// case and with Windows' trailing dots; a document is opened.
    #[test]
    fn a_file_that_runs_code_is_never_opened() {
        let cases = [
            ("report.pdf", false),
            ("page.html", false),
            ("photo.PNG", false),
            ("setup.exe", true),
            ("SETUP.EXE", true),
            ("run.bat", true),
            ("a.exe.", true),
            ("a.exe . ", true),
            ("link.lnk", true),
            ("x.terminal", true),
            ("tool.desktop", true),
            ("archive.tar.sh", true),
            ("notes.txt.js", true),
            ("Makefile", true),
            ("file", true),
        ];
        for (name, refused) in cases {
            assert_eq!(runs_code(name), refused, "{name}");
        }
    }

    #[test]
    fn a_private_directory_is_new_each_time() {
        let (a, b) = (private_dir().unwrap(), private_dir().unwrap());
        assert_ne!(a, b);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&a).unwrap().permissions().mode() & 0o777, 0o700);
        }
        let _ = (std::fs::remove_dir(&a), std::fs::remove_dir(&b));
    }
}
