//! File clients and commands share one login with a machine of a home.
#![cfg(target_os = "linux")]

mod mux_home_kit;

use mux_home_kit::{program, Lab};
use std::process::Command;

#[test]
fn a_home_serves_files_and_commands_without_a_second_login() {
    let Some(lab) = Lab::with_server(1, "Subsystem sftp internal-sftp\nSetEnv HOME={test_dir}\n") else { return };
    lab.start();
    let login = lab.logins();
    assert_eq!(login.len(), 1);
    let run = |words: &[&str]| {
        let out = Command::new(program())
            .args(words)
            .current_dir(&lab.dir)
            .env("PODSSH_MUX_HOME", &lab.home.dir)
            .env("PODSSH_OFFLINE", "1")
            .env("PODSSH_TIMEOUT", "30s")
            .env("HOME", &lab.dir)
            .output()
            .unwrap();
        assert!(out.status.success(), "{}: {}", words[0], String::from_utf8_lossy(&out.stderr));
        assert_eq!(lab.logins(), login);
        String::from_utf8_lossy(&out.stdout).into_owned()
    };
    let path = |leaf: &str| format!("m1:{}", lab.dir.join(leaf).display());
    std::fs::create_dir(lab.dir.join("src")).unwrap();
    std::fs::write(lab.dir.join("src/item"), b"one").unwrap();
    run(&["cp", "src/item", &path("there")]);
    run(&["cp", &path("there"), "back"]);
    assert_eq!(std::fs::read(lab.dir.join("back")).unwrap(), b"one");
    run(&["run", "--from", "src", &path("project"), "--", "cat item >> count"]);
    assert_eq!(std::fs::read(lab.dir.join("project/count")).unwrap(), b"one");
    assert!(run(&["each", "m1", "--", "echo ready"]).contains("ready"));
    assert!(run(&["each", "m1", "--", "printenv HOME"]).contains(&lab.dir.display().to_string()));
    run(&["job", "list", "m1"]);
    std::fs::write(lab.dir.join("batch"), "pwd\n").unwrap();
    run(&["sftp", "-b", "batch", "m1"]);
}
