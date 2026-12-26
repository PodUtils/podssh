//! A home of `podssh mux` on Windows with real processes, whose machines are
//! away, as a host of CI has no server for them: named pipes, `LockFileEx`, a pipe that two processes serve in a
//! take-over, the entry of the sign-in, and a job that ends as a whole. The
//! same life is tested in full on Linux (`mux_home.rs`, `mux_takeover.rs`).
#![cfg(windows)]

mod win_job;

use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use podssh_cli::mux::home::place::{Home, Who};
use serde_json::Value;

const KEY: &str = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIJdD7y3aLq454yWBdwLWbieU1ebz9/cu7/QEXn9OIeZJ";
const SOON: Duration = Duration::from_secs(60);

/// The program of this build, or the file that stands for it on the Windows
/// where a build of another host is tested (`PODSSH_TEST_BINARY`).
fn program() -> String {
    std::env::var("PODSSH_TEST_BINARY").unwrap_or_else(|_| env!("CARGO_BIN_EXE_podssh").to_string())
}

struct Lab(PathBuf);

impl Lab {
    fn new(name: &str) -> Lab {
        let dir = std::env::temp_dir().join(format!("pmh {name} {:08x}", rand::random::<u32>()));
        Lab(dir)
    }

    fn home(&self) -> Home {
        Home::open(&self.0, true).unwrap()
    }

    fn command(&self, words: &[&str]) -> Command {
        let mut cmd = Command::new(program());
        cmd.args(["mux", "--json", "--home"]).arg(&self.0).args(words).env_remove("PODSSH_LISTEN");
        cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        cmd
    }

    fn ask(&self, words: &[&str]) -> (i32, Value) {
        let out = self.command(words).output().unwrap();
        let text = String::from_utf8_lossy(&out.stdout);
        let value = serde_json::from_str(&text)
            .unwrap_or_else(|e| panic!("{words:?}: {e}: {text:?} {}", String::from_utf8_lossy(&out.stderr)));
        (out.status.code().unwrap_or(-1), value)
    }

    fn good(&self, words: &[&str]) -> Value {
        let (code, value) = self.ask(words);
        assert_eq!((code, &value["ok"]), (0, &true.into()), "{words:?}: {value}\n{}", self.log());
        value
    }

    /// Once the process of the machines answers for each.
    fn all_served(&self) -> Value {
        let until = Instant::now() + SOON;
        loop {
            let (_, state) = self.ask(&["status"]);
            let served = |m: &Value| m["reason_code"] != "not_running" && m["state"] != "no_answer";
            if state["machines"].as_array().unwrap().iter().all(served) {
                return state;
            }
            assert!(Instant::now() < until, "{state}\n{}", self.log());
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    fn log(&self) -> String {
        std::fs::read_to_string(self.0.join("mux.log")).unwrap_or_default()
    }

    fn pid(&self) -> u64 {
        self.home().read_record(Who::All).unwrap()["pid"].as_u64().unwrap()
    }
}

impl Drop for Lab {
    fn drop(&mut self) {
        let _ = self.command(&["stop", "--all"]).output();
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Names that differ in the case are one; a process that is ended is started
/// again; `restart` changes each process; nothing runs after `stop`.
#[test]
fn a_home_lives_and_is_taken_over() {
    let lab = Lab::new("life");
    lab.good(&["add", "Box One", "--host-key", KEY, "--", "--direct", "-F", "none", "-p", "9", "u@127.0.0.1"]);
    lab.good(&["add", "two", "--host-key", KEY, "--", "--direct", "-F", "none", "-p", "9", "u@127.0.0.1"]);
    assert_eq!(lab.ask(&["add", "BOX ONE", "--host-key", KEY, "u@other"]).0, 78);
    lab.good(&["start", "--all"]);
    lab.all_served();
    let one = lab.pid();
    let ended = Command::new("taskkill").args(["/F", "/PID", &one.to_string()]).output().unwrap();
    assert!(ended.status.success(), "{}", String::from_utf8_lossy(&ended.stdout));
    let until = Instant::now() + SOON;
    while lab.pid() == one {
        assert!(Instant::now() < until, "{}", lab.log());
        std::thread::sleep(Duration::from_millis(100));
    }
    lab.all_served();
    lab.good(&["tunnel", "add", "two", "-R", "8022:localhost:22"]);
    for _ in 0..5 {
        let old = lab.pid();
        lab.good(&["restart"]);
        assert_ne!(lab.pid(), old);
        lab.all_served();
    }
    assert_eq!(lab.good(&["tunnel", "list"])["tunnels"].as_array().unwrap().len(), 1);
    assert_eq!(lab.good(&["stop", "--all"])["was_running"], true);
    assert_eq!(lab.ask(&["status"]).0, 69);
}

/// While others ask without a pause, each `restart` gives the name to a new
/// process, and the old one ends within 2 s; two at once are one change.
/// Before, the old one had an instance of the pipe, and took clients as long
/// as they came.
#[test]
fn a_process_that_is_replaced_leaves_under_load() {
    let lab = Lab::new("load");
    lab.good(&["add", "one", "--host-key", KEY, "--", "--direct", "-F", "none", "-p", "9", "u@127.0.0.1"]);
    lab.good(&["start", "--all"]);
    lab.all_served();
    let stop = std::sync::atomic::AtomicBool::new(false);
    let going = || !stop.load(std::sync::atomic::Ordering::SeqCst);
    let ends = |old: u64| {
        let until = Instant::now() + Duration::from_secs(2);
        while !lab.log().contains(&format!("[{old}] ends, as")) {
            assert!(Instant::now() < until, "{old} still takes clients\n{}", lab.log());
            std::thread::sleep(Duration::from_millis(50));
        }
    };
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                while going() {
                    lab.good(&["status"]);
                }
            });
        }
        let run = std::panic::AssertUnwindSafe(|| {
            for round in 0..5 {
                let old = lab.pid();
                lab.good(&["restart"]);
                assert_ne!(lab.pid(), old, "round {round}");
                ends(old);
            }
            let old = lab.pid();
            let calls: Vec<_> = (0..2).map(|_| lab.command(&["restart"]).spawn().unwrap()).collect();
            for call in calls {
                let out = call.wait_with_output().unwrap();
                assert!(out.status.success(), "{}\n{}", String::from_utf8_lossy(&out.stdout), lab.log());
            }
            ends(old);
        });
        let done = std::panic::catch_unwind(run);
        stop.store(true, std::sync::atomic::Ordering::SeqCst);
        done.unwrap_or_else(|e| std::panic::resume_unwind(e));
    });
}

/// A pipe that lets nobody in, as one of another user is to this one.
struct Closed(windows_sys::Win32::Foundation::HANDLE);

impl Closed {
    fn at(name: &std::path::Path) -> Closed {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Security as sec;
        let wide: Vec<u16> = name.as_os_str().encode_wide().chain(Some(0)).collect();
        let (mut list, mut descriptor) = ([0u64; 4], sec::SECURITY_DESCRIPTOR::default());
        // SAFETY: an empty list and a descriptor of this frame, which the call
        // that makes the pipe copies.
        let handle = unsafe {
            let at = (&raw mut descriptor).cast();
            assert_ne!(sec::InitializeAcl(list.as_mut_ptr().cast(), 32, sec::ACL_REVISION), 0);
            assert_ne!(sec::InitializeSecurityDescriptor(at, 1), 0);
            assert_ne!(sec::SetSecurityDescriptorDacl(at, 1, list.as_ptr().cast(), 0), 0);
            let attributes = sec::SECURITY_ATTRIBUTES {
                nLength: std::mem::size_of::<sec::SECURITY_ATTRIBUTES>() as u32,
                lpSecurityDescriptor: at,
                bInheritHandle: 0,
            };
            // PIPE_ACCESS_DUPLEX, and 4 instances at most.
            windows_sys::Win32::System::Pipes::CreateNamedPipeW(wide.as_ptr(), 3, 0, 4, 512, 512, 0, &attributes)
        };
        assert_ne!(handle, windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE, "{}", std::io::Error::last_os_error());
        Closed(handle)
    }
}

impl Drop for Closed {
    fn drop(&mut self) {
        // SAFETY: made by `at`, and closed once.
        unsafe { windows_sys::Win32::Foundation::CloseHandle(self.0) };
    }
}

/// Each name of a home that another user has: 77 and why, not a fault of the
/// program; and the home works once the name is free.
#[test]
fn a_name_that_another_user_has_is_refused_with_its_reason() {
    let lab = Lab::new("taken");
    lab.good(&["add", "one", "--host-key", KEY, "--", "--direct", "-F", "none", "-p", "9", "u@127.0.0.1"]);
    {
        let _taken = Closed::at(&lab.home().address(Who::Guard));
        let (code, value) = lab.ask(&["start", "--all"]);
        assert_eq!((code, &value["kind"]), (77, &"refused".into()), "{value}\n{}", lab.log());
        assert!(value["error"].as_str().unwrap().contains("another user has the name"), "{value}");
    }
    {
        let _taken = Closed::at(&lab.home().address(Who::All));
        let (code, value) = lab.ask(&["start", "--all", "--wait", "20"]);
        assert_eq!((code, &value["kind"]), (77, &"refused".into()), "{value}\n{}", lab.log());
        let exec = lab.command(&["check", "one"]).args(["--wait", "5"]).output().unwrap();
        assert_ne!(exec.status.code(), Some(0));
    }
    lab.all_served();
}

fn icacls(dir: &std::path::Path, words: &[&str]) -> (bool, String) {
    let out = Command::new("icacls").arg(dir).args(words).output().unwrap();
    (out.status.success(), String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Two administrators are two users: a home lets in no group of them, and one
/// that belongs to another user is not commanded, read or changed.
#[test]
fn a_home_is_its_users_alone() {
    let lab = Lab::new("owner");
    // As an administrator makes a directory: their group owns it.
    std::fs::create_dir(&lab.0).unwrap();
    lab.good(&["add", "one", "--host-key", KEY, "--", "--direct", "-F", "none", "-p", "9", "u@127.0.0.1"]);
    lab.good(&["start", "--all"]);
    lab.all_served();
    for part in ["", "m", "run"] {
        let (read, list) = icacls(&lab.0.join(part), &[]);
        // S-1-5-32-544 by its name of an English system, and any list with it.
        assert!(read && !list.contains("Administrators"), "{part}: {list}");
        assert!(list.contains("(OI)(CI)(F)"), "{part}: {list}");
    }
    let (pid, registry) = (lab.pid(), std::fs::read(lab.0.join("registry.json")).unwrap());
    // To give a directory away takes the rights of an administrator.
    if !icacls(&lab.0, &["/setowner", "*S-1-5-19"]).0 {
        eprintln!("did not run: this user cannot give a directory to another one");
        return;
    }
    let refused: Vec<_> = [
        &["status"][..],
        &["add", "two", "--host-key", KEY, "u@other"],
        &["remove", "one"],
        &["change", "one", "--dial-limit", "9"],
        &["tunnel", "add", "one", "-R", "8022:localhost:22"],
        &["restart"],
        &["start", "--all"],
        &["stop", "--all"],
        &["autostart", "on"],
    ]
    .into_iter()
    .map(|words| (words, lab.ask(words)))
    .collect();
    let user = std::env::var("USERNAME").unwrap();
    assert!(icacls(&lab.0, &["/setowner", &user]).0);
    for (words, (code, value)) in refused {
        assert_eq!((code, &value["kind"]), (77, &"refused".into()), "{words:?}: {value}");
    }
    assert_eq!(std::fs::read(lab.0.join("registry.json")).unwrap(), registry);
    lab.all_served();
    assert_eq!(lab.pid(), pid, "{}", lab.log());
    lab.good(&["remove", "one"]);
    assert!(!lab.log().contains("a fault of"), "{}", lab.log());
}

/// The guard and the machines go on when the job of the caller ends as a
/// whole, where the job lets a process leave and where it does not.
#[test]
fn a_home_outlives_the_job_of_its_starter() {
    for breakaway in [true, false] {
        let lab = Lab::new(if breakaway { "leaves" } else { "held" });
        lab.good(&["add", "one", "--host-key", KEY, "--", "--direct", "-F", "none", "-p", "9", "u@127.0.0.1"]);
        let job = win_job::Job::new(breakaway);
        // In a file of its own: each `cmd` reads its quotes.
        let script = std::env::temp_dir().join(format!("pmh-{:08x}.cmd", rand::random::<u32>()));
        let start = [&*program(), &lab.0.display().to_string()];
        std::fs::write(&script, format!("@\"{}\" mux start --all --home \"{}\"\r\n", start[0], start[1])).unwrap();
        let line = format!("call {}", script.display());
        let mut shell = Command::new("cmd");
        shell.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        let mut child = job.run(shell, &line);
        let ended = child.wait().unwrap();
        let _ = std::fs::remove_file(&script);
        assert!(ended.success(), "breakaway {breakaway}: {ended} {}", lab.log());
        lab.all_served();
        let pid = lab.pid();
        // Wine has no WMI: there the home ends with the job, and says so.
        if !breakaway && std::env::var_os("PODSSH_TEST_NO_WMI").is_some() {
            assert!(lab.log().contains("ends with that job"), "{}", lab.log());
            continue;
        }
        drop(job);
        std::thread::sleep(Duration::from_secs(1));
        lab.all_served();
        assert_eq!(lab.pid(), pid, "breakaway {breakaway}: {}", lab.log());
    }
}

/// On, shown, off; the entry of another home stays.
#[test]
fn the_entry_of_the_sign_in_is_of_one_home() {
    let (one, two) = (Lab::new("a"), Lab::new("b"));
    for lab in [&one, &two] {
        lab.home();
        assert_eq!(lab.good(&["autostart", "status"])["on"], false);
    }
    // A target directory can be deeper than the 260 characters allow.
    if one.ask(&["autostart", "on"]).0 == 78 {
        return;
    }
    two.good(&["autostart", "on"]);
    let entry = one.good(&["autostart", "status"])["entry"].as_str().unwrap().to_string();
    assert!(entry.contains("conhost.exe --headless") && entry.contains("start --all --home"), "{entry}");
    one.good(&["autostart", "off"]);
    assert_eq!(one.good(&["autostart"])["on"], false);
    assert_eq!(two.good(&["autostart"])["on"], true);
    two.good(&["autostart", "off"]);
}
