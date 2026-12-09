//! The program that shows what the host asked for with `podssh open` (T-1169), on the client. It
//! is found by a probe of PATH and never assumed: `xdg-open` or `gio open` on Linux, `open` on
//! macOS, `rundll32` of the system directory on Windows (no shell, so that a `&` in a URL is no
//! command). The program gets one argument, a URL that [`podssh_ssh::open_wire`] judged or a path
//! in a private directory; with none found, podssh prints it and runs nothing.

use std::ffi::{OsStr, OsString};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::Arc;

use podssh_ssh::open_serve::{Opened, Opener};
use podssh_ssh::Log;

/// The programs to look for, in order, each with the arguments before the target.
#[cfg(target_os = "macos")]
const CANDIDATES: &[(&str, &[&str])] = &[("open", &[])];
#[cfg(all(unix, not(target_os = "macos")))]
const CANDIDATES: &[(&str, &[&str])] = &[("xdg-open", &[]), ("gio", &["open"])];
#[cfg(not(unix))]
const CANDIDATES: &[(&str, &[&str])] = &[("rundll32.exe", &["url.dll,FileProtocolHandler"])];

/// The program and its whole argument list for `what`, found in `path` among `candidates`.
pub fn command(
    what: &Opened,
    path: Option<&OsStr>,
    candidates: &[(&str, &[&str])],
) -> Option<(PathBuf, Vec<OsString>)> {
    let target: OsString = match what {
        Opened::Url(url) => url.into(),
        Opened::Path(file) => file.into(),
    };
    candidates.iter().find_map(|(name, before)| {
        let program = found(path, name)?;
        let mut args: Vec<OsString> = before.iter().map(OsString::from).collect();
        args.push(target.clone());
        Some((program, args))
    })
}

#[cfg(unix)]
fn found(path: Option<&OsStr>, name: &str) -> Option<PathBuf> {
    podssh_ssh::server::scope::on_path(path, name)
}

/// Windows: the one program of the system directory, never one of PATH.
#[cfg(not(unix))]
fn found(_path: Option<&OsStr>, name: &str) -> Option<PathBuf> {
    let root = std::env::var_os("SystemRoot")?;
    let file = PathBuf::from(root).join("System32").join(name);
    file.is_file().then_some(file)
}

/// What a session's watch gives the requests of the host to.
pub struct Launch {
    log: Arc<Log>,
}

impl Launch {
    pub fn new(log: Arc<Log>) -> Self {
        Launch { log }
    }
}

impl Opener for Launch {
    fn open(&self, what: Opened) {
        let path = std::env::var_os("PATH");
        let Some((program, args)) = command(&what, path.as_deref(), CANDIDATES) else {
            let shown = match &what {
                Opened::Url(url) => format!("the URL is {url}"),
                Opened::Path(file) => format!("the file is {}", file.display()),
            };
            self.log.info(&format!("podssh open: no program here to open it with; {shown}"));
            return;
        };
        let started =
            Command::new(&program).args(&args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
        match started {
            // The opener may outlive the call; a thread reaps it so that none stays a zombie.
            Ok(mut child) => {
                std::thread::spawn(move || {
                    let _ = child.wait();
                });
            }
            Err(e) => self.log.info(&format!(
                "podssh open: {} did not start: {}",
                program.display(),
                podssh_ws::text::said(&e)
            )),
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    /// A directory with an executable of each name given.
    fn bin(names: &[&str]) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("podssh-open-client-{:016x}", rand::random::<u64>()));
        std::fs::create_dir_all(&dir).unwrap();
        for name in names {
            let file = dir.join(name);
            std::fs::write(&file, "#!/bin/sh\n").unwrap();
            std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        dir
    }

    /// The programs on PATH, what is opened, and the program and arguments that run.
    type Case<'a> = (&'a [&'a str], Opened, Option<(&'a str, Vec<&'a str>)>);

    /// What the opener is given, one table: a URL or a path as the one last argument, the first
    /// candidate that exists, and nothing where none does.
    #[test]
    fn the_opener_gets_one_target_and_is_found_not_assumed() {
        let table: &[Case] = &[
            (
                &["xdg-open"],
                Opened::Url("http://localhost:8080/cb".into()),
                Some(("xdg-open", vec!["http://localhost:8080/cb"])),
            ),
            (&["gio"], Opened::Path("/tmp/d/a.pdf".into()), Some(("gio", vec!["open", "/tmp/d/a.pdf"]))),
            (
                &["gio", "xdg-open"],
                Opened::Url("https://example.org/".into()),
                Some(("xdg-open", vec!["https://example.org/"])),
            ),
            (&["ls"], Opened::Url("https://example.org/".into()), None),
            (&[], Opened::Url("https://example.org/".into()), None),
        ];
        let candidates: &[(&str, &[&str])] = &[("xdg-open", &[]), ("gio", &["open"])];
        for (have, what, want) in table {
            let dir = bin(have);
            let got = command(what, Some(dir.as_os_str()), candidates);
            let got = got.map(|(program, args)| {
                (
                    program.file_name().unwrap().to_string_lossy().into_owned(),
                    args.iter().map(|a| a.to_string_lossy().into_owned()).collect::<Vec<_>>(),
                )
            });
            let want = want
                .as_ref()
                .map(|(program, args)| (program.to_string(), args.iter().map(|a| a.to_string()).collect::<Vec<_>>()));
            assert_eq!(got, want, "{have:?} {what:?}");
            let _ = std::fs::remove_dir_all(dir);
        }
    }

    /// No PATH, no program.
    #[test]
    fn with_no_path_there_is_no_program() {
        assert!(command(&Opened::Url("http://a/".into()), None, CANDIDATES).is_none());
    }
}
