//! Output from one invocation must stay private and survive a later invocation.
#![cfg(target_os = "linux")]
mod mux_home_kit;
use mux_home_kit::{program, Lab};
use std::{fs, os::unix::fs::PermissionsExt, process::Command};

#[test]
fn output_is_private_and_previous_results_survive() {
    let Some(lab) = Lab::new(1) else { return };
    let mut words = lab.words(lab.port());
    let host = words.pop().unwrap();
    let run = |cmd: &str| {
        Command::new(program())
            .current_dir(&lab.dir)
            .env("HOME", &lab.dir)
            .arg("each")
            .args(&words)
            .args([
                "-o",
                "StrictHostKeyChecking=accept-new",
                "-o",
                "UserKnownHostsFile=known",
                "--output-dir",
                "out",
                &host,
                cmd,
            ])
            .output()
            .unwrap()
    };
    assert!(run("echo ran").status.success());
    let files = podssh_cli::each::out::paths(&lab.dir.join("out"), &host);
    for path in &files {
        assert_eq!(fs::metadata(path).unwrap().permissions().mode() & 0o777, 0o600);
    }
    for path in &files {
        fs::write(path, "previous").unwrap();
    }
    assert_eq!(run("echo ran").status.code(), Some(73));
    for path in &files {
        assert_eq!(fs::read(path).unwrap(), b"previous");
    }
    for path in &files[..2] {
        fs::remove_file(path).unwrap();
    }
    assert_eq!(run("echo ran").status.code(), Some(73));
    assert!(!files[0].exists());
    assert_eq!(fs::read(&files[2]).unwrap(), b"previous");
    fs::remove_file(&files[2]).unwrap();
    let collision = format!("printf previous > '{}'", files[2].display());
    let result = run(&collision);
    assert_eq!(result.status.code(), Some(74));
    assert_eq!(fs::read(&files[2]).unwrap(), b"previous");
}
