//! `mux autostart on | off | status`: the home starts at the sign-in of the
//! user. This command alone changes the user's system, by one entry for
//! each home.
//!
//! Windows: a value of the user's `Run` key. A scheduled task was the other
//! way; it lost, as the right to make one at the logon depends on the
//! machine's policy, and as a console program in it opens a window. The
//! `Run` key asks for no right and is shown, and can be switched off, in the
//! Task Manager. It would open a window for a console program too, so the
//! entry goes through `conhost.exe --headless`, which gives the program a
//! console with none.
//!
//! Linux: a user unit of systemd where that answers. Elsewhere nothing is
//! changed, and the line says what to put where.

use serde_json::json;

use super::answer::{Done, Fail, Said};
use super::place::Home;

/// The start as a command line's words, for this home.
fn words(home: &Home) -> Done<Vec<String>> {
    let program = std::env::current_exe().map_err(|e| Fail::internal(crate::mux::home::place::said(&e)))?;
    let text = |path: &std::path::Path| path.to_str().map(String::from);
    let (Some(program), Some(dir)) = (text(&program), text(&home.dir)) else {
        return Err(Fail::config("a path that is no Unicode text cannot stand in the entry of a sign-in"));
    };
    Ok([&program, "mux", "start", "--all", "--home", &dir].map(String::from).to_vec())
}

pub fn run(home: &Home, what: Option<&str>, said: &mut Said<'_>) -> Done<i32> {
    let before = sys::entry(home)?;
    match what {
        Some("on") => {
            let words = words(home)?;
            let place = sys::set(home, &words)?;
            Ok(said.done(json!({"on": true, "place": place}), &format!("starts at the sign-in: {place}")))
        }
        Some("off") => {
            if before.is_some() {
                sys::clear(home)?;
            }
            let line = if before.is_some() { "does not start at the sign-in any more" } else { "was not on" };
            Ok(said.done(json!({"on": false, "was_on": before.is_some()}), line))
        }
        None | Some("status") => {
            let line = before.as_ref().map_or_else(|| "off".to_string(), |entry| format!("on: {entry}"));
            Ok(said.done(json!({"on": before.is_some(), "entry": before}), &line))
        }
        Some(other) => Err(Fail::usage(format!("autostart {other}: give on, off or status"))),
    }
}

/// The line for a host with no way of its own.
#[cfg(not(windows))]
fn by_hand(words: &[String]) -> String {
    let line: Vec<String> = words.iter().map(|w| pod_unit::quote::sh_word(w)).collect();
    line.join(" ")
}

#[cfg(target_os = "linux")]
mod sys {
    use std::path::PathBuf;
    use std::time::Duration;

    use super::*;
    use crate::mux::home::place::{read, remove, replace, said};

    const LIMIT: Duration = Duration::from_secs(20);

    fn unit(home: &Home) -> String {
        format!("podssh-mux-{}.service", home.digest())
    }

    fn file(home: &Home) -> Option<PathBuf> {
        let given = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).filter(|p| p.is_absolute());
        let own = || std::env::var_os("HOME").filter(|h| !h.is_empty()).map(|h| PathBuf::from(h).join(".config"));
        Some(given.or_else(own)?.join("systemd/user").join(unit(home)))
    }

    /// systemd's answer to `systemctl --user WORDS`.
    fn ask(words: &[&str]) -> Result<(), String> {
        use pod_core::process::RunFault;
        let all: Vec<&str> = std::iter::once("--user").chain(words.iter().copied()).collect();
        match pod_core::process::run_bounded("systemctl", &all, None, LIMIT) {
            Ok(ran) if ran.success() => Ok(()),
            Ok(ran) => Err(ran.said()),
            Err(RunFault::Start(e) | RunFault::Wait(e)) => {
                Err(format!("systemctl did not run: {}", crate::mux::home::place::said(&e)))
            }
            Err(late @ RunFault::Limit(_)) => Err(late.to_string()),
        }
    }

    pub fn entry(home: &Home) -> Done<Option<String>> {
        let Some(file) = file(home) else { return Ok(None) };
        let there = read(&file).map_err(|e| Fail::config(format!("{}: {}", file.display(), said(&e))))?;
        Ok(there.map(|_| file.display().to_string()))
    }

    /// The unit: it starts the home and is then only a name for it. Its stop
    /// stops the home in order; the end of the user's own manager, at the
    /// end of the session, ends what is left.
    pub(super) fn text(words: &[String]) -> String {
        let line = |words: &[String]| {
            let words: Vec<String> = words.iter().map(|w| pod_unit::quote::systemd_word(w)).collect();
            words.join(" ")
        };
        let stop: Vec<String> = words.iter().map(|w| if w == "start" { "stop".into() } else { w.clone() }).collect();
        format!(
            "# Written by podssh mux autostart; podssh mux autostart off removes it.\n[Unit]\n\
             Description=podssh mux: a warm connection for each machine\n\n[Service]\nType=oneshot\n\
             RemainAfterExit=yes\nExecStart={}\nExecStop={}\nKillMode=process\n\n[Install]\n\
             WantedBy=default.target\n",
            line(words),
            line(&stop)
        )
    }

    pub fn set(home: &Home, words: &[String]) -> Done<String> {
        let none = |why: String| {
            Fail::config(format!(
                "no user unit of systemd can be made here ({why}), and nothing was changed: put this line where your \
                 sign-in runs programs, such as ~/.profile: {}",
                by_hand(words)
            ))
        };
        let file = file(home).ok_or_else(|| none("no HOME".into()))?;
        ask(&["show", "-p", "Version"]).map_err(none)?;
        let write = |dir: Option<&std::path::Path>| -> std::io::Result<()> {
            dir.map_or(Ok(()), std::fs::create_dir_all)?;
            replace(&file, text(words).as_bytes())
        };
        write(file.parent()).map_err(|e| Fail::config(format!("{}: {}", file.display(), said(&e))))?;
        if let Err(why) = ask(&["daemon-reload"]).and_then(|()| ask(&["enable", &unit(home)])) {
            remove(&file);
            return Err(none(why));
        }
        Ok(file.display().to_string())
    }

    pub fn clear(home: &Home) -> Done<()> {
        // `disable` alone: what runs now goes on.
        let _ = ask(&["disable", &unit(home)]);
        if let Some(file) = file(home) {
            remove(&file);
        }
        let _ = ask(&["daemon-reload"]);
        Ok(())
    }
}

#[cfg(windows)]
mod sys {
    use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
    use windows_sys::Win32::System::Registry::{
        RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ,
    };

    use super::*;

    const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    /// The longest command that Windows runs from the key.
    const MOST: usize = 260;

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain([0]).collect()
    }

    fn value(home: &Home) -> Vec<u16> {
        wide(&format!("podssh mux {}", home.digest()))
    }

    fn failed(code: u32) -> Fail {
        let e = std::io::Error::from_raw_os_error(code as i32);
        Fail::config(format!(r"HKCU\{RUN}: {}", crate::mux::home::place::said(&e)))
    }

    pub fn entry(home: &Home) -> Done<Option<String>> {
        let (key, value) = (wide(RUN), value(home));
        let mut text = vec![0u16; 2048];
        let mut bytes = (text.len() * 2) as u32;
        // SAFETY: each pointer is to a NUL-ended text or a place of this
        // frame, whose size in bytes is given.
        let code = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                value.as_ptr(),
                RRF_RT_REG_SZ,
                std::ptr::null_mut(),
                text.as_mut_ptr().cast(),
                &mut bytes,
            )
        };
        match code {
            ERROR_SUCCESS => {
                text.truncate((bytes as usize / 2).saturating_sub(1));
                Ok(Some(String::from_utf16_lossy(&text)))
            }
            ERROR_FILE_NOT_FOUND => Ok(None),
            code => Err(failed(code)),
        }
    }

    pub fn set(home: &Home, words: &[String]) -> Done<String> {
        let system = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
        let line: Vec<String> = words.iter().map(|w| pod_unit::quote::windows_word(w)).collect();
        let line = format!(r"{system}\System32\conhost.exe --headless {}", line.join(" "));
        if line.encode_utf16().count() > MOST {
            return Err(Fail::config(format!(
                "the command of the sign-in is longer than the {MOST} characters that Windows runs, and nothing was \
                 changed: use a shorter path for the program or the home: {line}"
            )));
        }
        let (key, value, data) = (wide(RUN), value(home), wide(&line));
        // SAFETY: NUL-ended texts, and the size of the data in bytes.
        let code = unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                value.as_ptr(),
                REG_SZ,
                data.as_ptr().cast(),
                (data.len() * 2) as u32,
            )
        };
        if code == ERROR_SUCCESS {
            Ok(line)
        } else {
            Err(failed(code))
        }
    }

    pub fn clear(home: &Home) -> Done<()> {
        let (key, value) = (wide(RUN), value(home));
        // SAFETY: NUL-ended texts.
        match unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), value.as_ptr()) } {
            ERROR_SUCCESS | ERROR_FILE_NOT_FOUND => Ok(()),
            code => Err(failed(code)),
        }
    }
}

#[cfg(not(any(target_os = "linux", windows)))]
mod sys {
    use super::*;

    pub fn entry(_: &Home) -> Done<Option<String>> {
        Ok(None)
    }

    pub fn set(_: &Home, words: &[String]) -> Done<String> {
        Err(Fail::config(format!(
            "podssh makes no entry of a sign-in on this system, and nothing was changed: run this line there: {}",
            by_hand(words)
        )))
    }

    pub fn clear(_: &Home) -> Done<()> {
        Ok(())
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    /// A path with a blank and a `%` stays one word that systemd gives back.
    #[test]
    fn the_unit_starts_and_stops_the_home() {
        let words = ["/opt/a b/podssh", "mux", "start", "--all", "--home", "/h/50%"].map(String::from);
        let text = sys::text(&words);
        for line in [
            r#"ExecStart="/opt/a b/podssh" mux start --all --home "/h/50%%""#,
            r#"ExecStop="/opt/a b/podssh" mux stop --all --home "/h/50%%""#,
            "RemainAfterExit=yes",
            "KillMode=process",
        ] {
            assert!(text.lines().any(|l| l == line), "{line} in\n{text}");
        }
    }
}
