//! Each flag that names a file holding nothing secret (T-1235): `net take
//! FILE`, `relay spec --document`, `relay serve --cert` and `--key`. A
//! device (`/dev/zero`), a FIFO with no writer, a directory and a missing
//! file each end the run at once with the flag's documented code and one
//! line in podssh's words: `/dev/zero` once filled the memory, and a FIFO
//! hung the run. One table; each run has a time limit, and nothing binds.
//! The reads that had a bound of their own but opened with a wait (T-1239)
//! are a second table, of a FIFO with no writer and a device.
#![cfg(unix)]

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// A home of one test, removed when it ends.
struct Home(PathBuf);

impl Drop for Home {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// `podssh ARGS` in `home`: (code, stderr), or a failure past the limit.
fn podssh(home: &Path, args: &[String]) -> (i32, String) {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_podssh"));
    cmd.args(args).env("HOME", home).env("XDG_CACHE_HOME", home.join("cache"));
    for name in ["HTTPS_PROXY", "https_proxy", "ALL_PROXY", "all_proxy", "PODSSH_OFFLINE", "PODSSH_LISTEN"] {
        cmd.env_remove(name);
    }
    // The net's document is the default one of this home.
    cmd.env_remove("PODSSH_NET");
    let mut child = cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped()).spawn().unwrap();
    // A hang was the defect: a debug build on a slow runner ends far
    // inside this.
    let deadline = Instant::now() + Duration::from_secs(20);
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if Instant::now() > deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("{args:?} did not end within 20 s");
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    let mut err = String::new();
    child.stderr.take().unwrap().read_to_string(&mut err).unwrap();
    (status.code().unwrap_or(-1), err)
}

#[test]
fn a_device_a_fifo_a_directory_and_a_missing_file_end_each_flag_at_once() {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().subsec_nanos();
    let home = Home(std::env::temp_dir().join(format!("podssh-public-files-{}-{nanos}", std::process::id())));
    std::fs::create_dir_all(home.0.join("dir")).unwrap();
    let fifo = home.0.join("fifo");
    let name = std::ffi::CString::new(fifo.as_os_str().as_encoded_bytes()).unwrap();
    // SAFETY: a valid C string; mkfifo reads it and keeps nothing.
    let made_fifo = unsafe { libc::mkfifo(name.as_ptr(), 0o600) } == 0;
    if !made_fifo {
        eprintln!("the FIFO's rows did not run: {}", std::io::Error::last_os_error());
    }
    // A certificate file that reads, so that `--key`'s file is the one read
    // second; it is never parsed, as the key's read fails first.
    let cert = home.0.join("cert.pem");
    std::fs::write(&cert, b"").unwrap();
    let cert = cert.display().to_string();
    // (the path, the words of its line)
    let mut paths: Vec<(String, &str)> = vec![
        ("/dev/zero".to_string(), "a device, not a regular file"),
        (home.0.join("dir").display().to_string(), "a directory, not a file"),
        (home.0.join("missing.json").display().to_string(), "no such file"),
    ];
    if made_fifo {
        paths.push((fifo.display().to_string(), "a pipe (FIFO), not a regular file"));
    }
    let serve = ["relay", "serve", "--listen", "127.0.0.1:0"];
    // (the arguments with FILE where the path goes, the code, the line's start)
    type Flag<'a> = (Vec<&'a str>, i32, &'a str);
    let with = |more: [&'static str; 4]| -> Vec<&'static str> { serve.iter().copied().chain(more).collect() };
    let mut with_cert: Vec<&str> = serve.to_vec();
    with_cert.extend(["--cert", cert.as_str(), "--key", "FILE"]);
    let flags: [Flag; 4] = [
        (vec!["net", "take", "FILE"], 66, "podssh net: FILE: "),
        (vec!["relay", "spec", "--document", "FILE"], 78, "podssh relay: --document FILE: "),
        (with(["--cert", "FILE", "--key", "FILE"]), 78, "podssh relay serve: the certificate and its key FILE: "),
        (with_cert, 78, "podssh relay serve: the key FILE: "),
    ];
    for (args, code, start) in &flags {
        for (path, words) in &paths {
            let args: Vec<String> = args.iter().map(|a| a.replace("FILE", path)).collect();
            let started = Instant::now();
            let (rc, err) = podssh(&home.0, &args);
            assert_eq!(rc, *code, "{args:?}: {err}");
            assert!(err.contains(&start.replace("FILE", path)), "{args:?}: {err}");
            assert!(err.contains(words), "{args:?}: {err}");
            assert_eq!(err.lines().count(), 1, "one line: {args:?}: {err}");
            assert!(!err.contains("os error") && !err.contains("Is a directory"), "the system's words: {err}");
            assert!(started.elapsed() < Duration::from_secs(10), "{args:?} took {:?}", started.elapsed());
        }
    }
}

/// Each read that had a bound of its own but whose open waited (T-1239):
/// `--policy`, the files of `--carrier s3:` and `dns:`, `play`'s recording,
/// `serve --audit-verify` and `config import`. A FIFO with no writer and a
/// device each end the run at once with the read's documented code and one
/// line. Nothing connects: each is refused before a dial.
#[test]
fn a_fifo_and_a_device_end_each_bounded_read_at_once() {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().subsec_nanos();
    let home = Home(std::env::temp_dir().join(format!("podssh-bounded-reads-{}-{nanos}", std::process::id())));
    std::fs::create_dir_all(&home.0).unwrap();
    let fifo = home.0.join("fifo");
    let name = std::ffi::CString::new(fifo.as_os_str().as_encoded_bytes()).unwrap();
    // SAFETY: a valid C string; mkfifo reads it and keeps nothing.
    let made_fifo = unsafe { libc::mkfifo(name.as_ptr(), 0o600) } == 0;
    assert!(made_fifo, "a FIFO is the case of this test: {}", std::io::Error::last_os_error());
    let paths: [(String, &str); 2] = [
        (fifo.display().to_string(), "a pipe (FIFO), not a regular file"),
        ("/dev/zero".to_string(), "a device, not a regular file"),
    ];
    // (the arguments with FILE where the path goes, the code, words of the line)
    #[rustfmt::skip]
    let flags: [(&[&str], i32, &str); 6] = [
        (&["play", "FILE"], 1, "podssh play: FILE: "),
        (&["config", "import", "ansible", "FILE"], 66, "podssh config import: FILE: "),
        (&["serve", "--audit-verify", "FILE"], 66, "podssh serve: --audit-verify FILE: "),
        // Port 9 of the loopback: the policy is read before any probe.
        (&["doctor", "--hop", "u@127.0.0.1:9", "--policy", "FILE"], 78, "--policy FILE: "),
        (&["operator", "--carrier", "dns:FILE", "box"], 78, "--carrier dns:FILE: the file: "),
        (&["operator", "--carrier", "s3:FILE", "box"], 78, "--carrier s3:FILE: the file FILE: "),
    ];
    for (args, code, start) in &flags {
        for (path, words) in &paths {
            let args: Vec<String> = args.iter().map(|a| a.replace("FILE", path)).collect();
            let started = Instant::now();
            let (rc, err) = podssh(&home.0, &args);
            assert_eq!(rc, *code, "{args:?}: {err}");
            assert!(err.contains(&start.replace("FILE", path)), "{args:?}: {err}");
            assert!(err.contains(words), "{args:?}: {err}");
            assert_eq!(err.lines().count(), 1, "one line: {args:?}: {err}");
            assert!(!err.contains("os error"), "the system's words: {err}");
            assert!(started.elapsed() < Duration::from_secs(10), "{args:?} took {:?}", started.elapsed());
        }
    }
}
