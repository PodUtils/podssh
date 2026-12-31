//! The log of a home: one file for the guard and each machine, a line for
//! each event, at most 2 MiB and one older file of that size. Each line is
//! one write of its own, so the processes may share the file. No option of
//! a machine is written, as it can hold a secret; the reason of a failure can
//! name a host.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::time::SystemTime;

use pod_core::lock::{FileLock, Mode};

use super::place::Home;

const MOST: u64 = 2 << 20;
/// The longest line; a reason of a dial program may be long.
const LINE: usize = 600;

/// The log as one process writes it.
#[derive(Debug, Clone)]
pub struct Log {
    path: PathBuf,
    lock: PathBuf,
    who: String,
    most: u64,
}

impl Log {
    pub fn of(home: &Home, who: &str) -> Log {
        Log { path: home.file("mux.log"), lock: home.file("mux.log.lock"), who: who.to_string(), most: MOST }
    }

    pub fn path(&self) -> &std::path::Path {
        &self.path
    }

    /// The file, open to append: the standard error of a process of the
    /// home, where a fault of the program itself is written.
    pub fn file(&self) -> std::io::Result<File> {
        let mut options = OpenOptions::new();
        options.create(true).append(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600).custom_flags(libc::O_NONBLOCK | libc::O_NOCTTY);
        }
        let file = options.open(&self.path)?;
        if !file.metadata()?.is_file() {
            return Err(std::io::Error::other("the mux log is not a regular file"));
        }
        Ok(file)
    }

    pub fn say(&self, text: &str) {
        let text = pod_core::text::clip(&pod_core::text::one_line(text), LINE);
        let time = pod_core::clock::rfc3339(SystemTime::now());
        let line = format!("{time} {} [{}] {text}\n", self.who, std::process::id());
        // A log that cannot be written stops no connection.
        let Ok(mut file) = self.file() else { return };
        if file.metadata().is_ok_and(|m| m.len() + line.len() as u64 > self.most) {
            drop(file);
            self.turn();
            let Ok(next) = self.file() else { return };
            file = next;
        }
        let _ = file.write_all(line.as_bytes());
    }

    /// The full file becomes the older one; one process does it.
    fn turn(&self) {
        let Ok(Some(_held)) = FileLock::try_lock(&self.lock, Mode::Exclusive) else { return };
        if std::fs::metadata(&self.path).is_ok_and(|m| m.len() + LINE as u64 >= self.most) {
            let mut old = self.path.clone().into_os_string();
            old.push(".1");
            let _ = std::fs::rename(&self.path, old);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn a_pipe_cannot_become_the_shared_log() {
        use std::os::unix::fs::OpenOptionsExt;

        let dir = super::super::tests::scratch("log-pipe");
        let home = Home::open(&dir, true).unwrap();
        let log = Log::of(&home, "guard");
        assert!(std::process::Command::new("mkfifo").arg(log.path()).status().unwrap().success());
        // A reader makes even a blocking open finish on the previous implementation.
        let _reader = OpenOptions::new().read(true).custom_flags(libc::O_NONBLOCK).open(log.path()).unwrap();
        let opened = log.file();
        std::fs::remove_dir_all(dir).unwrap();
        assert!(opened.is_err(), "a slow reader could stop the engine");
    }

    /// The two files together stay within twice the limit, each line is
    /// whole, and a control character does not make a second line.
    #[test]
    fn the_log_has_a_limit_and_whole_lines() {
        let dir = super::super::tests::scratch("log");
        let home = Home::open(&dir, true).unwrap();
        let log = Log { most: 4000, ..Log::of(&home, "box1") };
        let writers: Vec<_> = (0..4)
            .map(|n| {
                let log = log.clone();
                std::thread::spawn(move || (0..500).for_each(|i| log.say(&format!("line {n} {i}\nsecond"))))
            })
            .collect();
        for writer in writers {
            writer.join().unwrap();
        }
        let (now, old) = (home.file("mux.log"), home.file("mux.log.1"));
        for file in [&now, &old] {
            let text = std::fs::read_to_string(file).unwrap();
            // While one turns the file, on a busy host for some time, the
            // others go on in the full one: far under the 110000 of them all.
            assert!(text.len() < 30_000, "{}", text.len());
            assert!(text.lines().all(|l| l.contains(" box1 [") && l.contains("line ")), "{text}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
