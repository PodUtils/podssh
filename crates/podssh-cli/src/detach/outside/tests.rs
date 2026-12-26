//! What a start that fails half-way leaves behind, on Windows itself.

use std::io::Read;
use std::os::windows::io::AsHandle;
use std::time::Instant;

use windows_sys::Win32::Foundation::{SetHandleInformation, HANDLE_FLAG_INHERIT};

use super::*;

const SOON: Duration = Duration::from_secs(60);

fn cmd(line: &str) -> Command {
    let mut cmd = Command::new("cmd.exe");
    cmd.args(["/d", "/c", line]);
    cmd
}

/// The plain start gives the process its three streams and no other handle of
/// this one, also where its own starter left it one that is inherited: the
/// reader of that pipe sees its end while the process runs.
#[test]
fn the_plain_start_hands_no_handle_on() {
    let (mut read, write) = io::pipe().unwrap();
    // SAFETY: this test's own handle, which a child inherits from here on.
    let set =
        unsafe { SetHandleInformation(write.as_handle().as_raw_handle(), HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT) };
    assert_ne!(set, 0, "{}", io::Error::last_os_error());
    let (mut said, out) = io::pipe().unwrap();
    let streams = [Stream::Null, Stream::Given(out.into()), Stream::Null];
    let flags = windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;
    let away = plain(&mut cmd("echo here & ping -n 60 127.0.0.1 >nul"), streams, flags).unwrap();
    let mut first = [0; 4];
    said.read_exact(&mut first).unwrap();
    assert_eq!(&first, b"here", "its own stream is its own");
    drop(write);
    let (tell, told) = std::sync::mpsc::channel();
    std::thread::spawn(move || tell.send(read.read(&mut [0; 1]).unwrap()));
    let end = told.recv_timeout(Duration::from_secs(10));
    let runs = away.try_wait().unwrap().is_none();
    away.kill().unwrap();
    assert_eq!((end, runs), (Ok(0), true), "the process holds a pipe that is not its own");
}

/// A call of WMI that was given up before the service had it starts nothing;
/// while its thread is there no other call goes out, and then they work again.
#[test]
fn a_call_of_wmi_that_was_given_up_starts_nothing() {
    let dir = std::env::temp_dir().join(format!("podssh-wmi-{:016x}", rand::random::<u64>()));
    std::fs::create_dir_all(&dir).unwrap();
    let line = |name: &str| format!("cmd.exe /d /c mkdir \"{}\"", dir.join(name).display());
    let late = wmi::create(line("late"), Duration::ZERO).unwrap_err();
    assert!(late.contains("no answer within"), "{late}");
    let second = wmi::create(line("second"), LIMIT).unwrap_err();
    assert!(second.contains("the call before this one"), "{second}");
    let until = Instant::now() + SOON;
    while wmi::LEFT.lock().unwrap().strong_count() > 0 {
        assert!(Instant::now() < until, "the thread of the call never ended");
        std::thread::sleep(Duration::from_millis(10));
    }
    wmi::create(line("third"), LIMIT).unwrap();
    while !dir.join("third").exists() {
        assert!(Instant::now() < until, "WMI started nothing");
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(!dir.join("late").exists() && !dir.join("second").exists(), "a call that was given up started its program");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A process that WMI starts after its limit asks on the pipe of its own
/// start, which is gone by then: it ends by itself.
#[test]
fn a_gift_that_is_replaced_is_gone_at_once() {
    let mut gift = gift::Gift::new().unwrap();
    let old = gift.name().to_string();
    gift = gift::Gift::new().unwrap();
    assert_ne!(gift.name(), old);
    let open = |name: &str| std::fs::OpenOptions::new().read(true).open(name);
    assert_eq!(open(&old).unwrap_err().kind(), io::ErrorKind::NotFound);
    open(gift.name()).unwrap();
}
