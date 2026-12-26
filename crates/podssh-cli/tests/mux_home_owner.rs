//! Whose a home is, why its processes cannot start, and what is left of a
//! process that another one replaced (`src/mux/home/place.rs`, `host.rs`).
#![cfg(target_os = "linux")]

mod mux_home_kit;

use std::path::{Path, PathBuf};
use std::time::Duration;

use mux_home_kit::{alive, exec, read, runtime, wait, Lab};
use podssh_cli::mux::home::place::Who;

const SOON: Duration = Duration::from_secs(20);

/// A directory of another user, which this one can read.
fn of_another_user(lab: &Lab) -> PathBuf {
    // SAFETY: geteuid cannot fail.
    if unsafe { libc::geteuid() } != 0 {
        return PathBuf::from("/usr");
    }
    let dir = lab.dir.join("theirs");
    std::fs::create_dir(&dir).unwrap();
    std::os::unix::fs::chown(&dir, Some(65534), None).unwrap();
    dir
}

fn names(dir: &Path) -> Vec<std::ffi::OsString> {
    let mut names: Vec<_> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name()).collect();
    names.sort();
    names
}

/// Root on Linux and an administrator on Windows can write to another user's
/// home: each command refuses it, and changes nothing there.
#[test]
fn no_command_works_in_the_home_of_another_user() {
    let mut lab = Lab::new(0).unwrap();
    let theirs = of_another_user(&lab);
    let before = names(&theirs);
    let own = std::mem::replace(&mut lab.home.dir, theirs.clone());
    let said: Vec<(String, i32, serde_json::Value)> = [
        &["status"][..],
        &["start", "--all"],
        &["stop", "--all"],
        &["restart"],
        &["add", "m9", "--host-key", mux_home_kit::KEY, "u@127.0.0.1"],
        &["remove", "m1"],
        &["tunnel", "list"],
        &["autostart", "status"],
    ]
    .into_iter()
    .map(|words| {
        let (code, value) = lab.ask(words);
        (words.join(" "), code, value)
    })
    .collect();
    let result = lab.dir.join("result");
    let plain = ["check m1", "stop m1", "list", "start --direct u@127.0.0.1", "ssh-config m1"].map(|line| {
        let out = lab.typed(&line.split(' ').collect::<Vec<_>>(), b"");
        (line.to_string(), out.status.code(), String::from_utf8_lossy(&out.stderr).into_owned())
    });
    let ran = lab.typed(&["exec", "--result", &result.display().to_string(), "m1", "true"], b"");
    lab.home.dir = own;
    for (words, code, value) in said {
        assert_eq!((code, &value["kind"], &value["ok"]), (77, &"refused".into(), &false.into()), "{words}: {value}");
        assert!(value["error"].as_str().unwrap().contains("belongs to another user"), "{words}: {value}");
    }
    for (line, code, err) in plain {
        assert_eq!(code, Some(77), "{line}: {err}");
        assert!(err.contains("belongs to another user"), "{line}: {err}");
    }
    assert_eq!(ran.status.code(), Some(77));
    let result: serde_json::Value = serde_json::from_slice(&std::fs::read(&result).unwrap()).unwrap();
    assert_eq!((&result["sent"], &result["kind"]), (&false.into(), &"refused".into()), "{result}");
    assert_eq!(names(&theirs), before);
}

/// Who starts the home hears why the guard could not start, with its code;
/// the next start, once that is repaired, works.
#[test]
fn a_guard_that_cannot_start_says_why() {
    let Some(lab) = Lab::new(1) else { return };
    let address = lab.home.address(Who::Guard);
    std::fs::create_dir(&address).unwrap();
    std::fs::write(address.join("x"), "").unwrap();
    let (code, value) = lab.ask(&["start", "--all"]);
    assert_eq!((code, &value["reason_code"]), (78, &"config_bad".into()), "{value}");
    assert!(value["error"].as_str().unwrap().contains("no local stream"), "{value}");
    std::fs::remove_dir_all(&address).unwrap();
    lab.start();
}

/// The status says why the process of the machines cannot start.
#[test]
fn a_process_that_cannot_start_is_no_process_that_was_not_started() {
    let Some(lab) = Lab::new(1) else { return };
    let address = lab.home.address(Who::All);
    std::fs::create_dir(&address).unwrap();
    std::fs::write(address.join("x"), "").unwrap();
    lab.good(&["start", "--all"]);
    let machine = wait("the reason is in the status", SOON, || {
        let machine = lab.machine("m1");
        (machine["state"] == "refused").then_some(machine)
    });
    assert!(machine["waiting_reason"].as_str().unwrap().contains("no local stream"), "{machine}");
    std::fs::remove_dir_all(&address).unwrap();
    lab.all_up();
}

/// The end of a machine that is removed, changed or stopped is no fault.
#[test]
fn a_machine_that_is_removed_ends_with_no_fault() {
    let Some(lab) = Lab::new(1) else { return };
    lab.start();
    for n in 0..10 {
        let name = format!("x{n}");
        lab.add(&name, &[]);
        lab.all_up();
        lab.good(&["remove", &name]);
    }
    lab.good(&["stop", "m1"]);
    assert!(!lab.log().contains("a fault of"), "{}", lab.log());
}

/// The process that was replaced goes on with its command, and ends with the
/// home.
#[test]
fn a_stop_ends_the_process_that_was_replaced_too() {
    let Some(lab) = Lab::new(1) else { return };
    lab.start();
    let old = lab.pid(Who::All);
    let (runtime, home) = (runtime(), lab.home.clone());
    let started = lab.dir.join("started");
    let command = format!("touch {}; sleep 60", started.display());
    let long = runtime.spawn(async move { exec(&home, "m1", &command).await });
    wait("the command runs", SOON, || started.exists().then_some(()));
    let (code, value) = read(&lab.run(&["restart"]));
    assert_eq!(code, 0, "{value}");
    wait("the old process left", SOON, || lab.log().contains("left its name; 1 ").then_some(()));
    assert!(alive(old), "it ended with a command on it");
    lab.good(&["stop", "--all"]);
    wait("each process ended", Duration::from_secs(3), || lab.processes().is_empty().then_some(()));
    assert!(runtime.block_on(long).unwrap().is_err());
}
