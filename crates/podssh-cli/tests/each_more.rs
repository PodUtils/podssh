//! The script and its input on a stock server.
#![cfg(target_os = "linux")]
mod mux_home_kit;
use mux_home_kit::{program, Lab};
use std::process::Command;

fn client(lab: &Lab, verb: &str) -> Command {
    let mut cmd = Command::new(program());
    cmd.current_dir(&lab.dir).env("HOME", &lab.dir).arg(verb);
    let mut words = lab.words(lab.port());
    words.pop();
    cmd.args(words).args(["-o", "StrictHostKeyChecking=accept-new", "-o", "UserKnownHostsFile=known"]);
    cmd
}

#[test]
fn scripts() {
    let Some(lab) = Lab::new(1) else { return };
    let host = lab.words(lab.port()).pop().unwrap();
    let write = |data: &[u8]| std::fs::write(lab.dir.join("script"), data).unwrap();
    write(b"printf '%s' \"$1\"; cat");
    std::fs::write(lab.dir.join("input"), b"x\0y\r\n").unwrap();
    for verb in ["each", "run"] {
        let o = client(&lab, verb)
            .args(["--script", "script", "--stdin", "input", &host, "--", "a ' $x"])
            .output()
            .unwrap();
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        assert!(o.stdout.ends_with(b"a ' $xx\0y\r\n"));
    }
    write(b"printf '%s' \"$1\"");
    for verb in ["each", "run"] {
        let o = client(&lab, verb).args(["--script", "script", &host, "--", "-n 'quoted'"]).output().unwrap();
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        assert!(o.stdout.ends_with(b"-n 'quoted'") || o.stdout.ends_with(b"-n 'quoted'\n"));
    }
    write(b"#!/usr/bin/env sh\nprintf '%s' \"$1\"");
    let o = client(&lab, "run").args(["--script", "script", &host, "--", "one two"]).output().unwrap();
    assert!(o.status.success());
    assert_eq!(o.stdout, b"one two");
    let mut bytes = b"#!/bin/cat\r\n".to_vec();
    bytes.extend(vec![b'x'; 1 << 20]);
    write(&bytes);
    let o = client(&lab, "run").args(["--script", "script", &host]).output().unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert_eq!(o.stdout.len(), bytes.len());
    assert!(o.stdout == bytes);
    assert!(String::from_utf8_lossy(&o.stderr).contains("CRLF"));
    write(b"#!/bin/cat\r\nx");
    let o = client(&lab, "run").args(["--script", "script", "--lf", &host]).output().unwrap();
    assert_eq!(o.stdout, b"#!/bin/cat\nx");
    write(b"x\0y");
    let o = client(&lab, "each").args(["--script", "script", &host]).output().unwrap();
    assert_eq!(o.status.code(), Some(64));
    assert!(String::from_utf8_lossy(&o.stderr).contains("NUL"));
}

#[test]
fn project_streams_stay_out_of_the_tree() {
    use mux_home_kit::sshd;
    let Some(lab) = Lab::new(1) else { return };
    let server = lab.dir.join("server");
    std::fs::create_dir(&server).unwrap();
    let Some(sshd) = sshd::here(sshd::start_with(&server, &lab.dir.join("id.pub"), "Subsystem sftp internal-sftp\n"))
    else {
        return;
    };
    let mut words = lab.words(sshd.port);
    let host = words.pop().unwrap();
    let project = lab.dir.join("project");
    std::fs::create_dir(&project).unwrap();
    std::fs::write(project.join("code"), "cat text -").unwrap();
    std::fs::write(project.join("input"), "b").unwrap();
    std::fs::write(project.join("text"), "a").unwrap();
    let dest = lab.dir.join("copied");
    let target = format!("{host}:{}", dest.display());
    let output = Command::new(program())
        .current_dir(&lab.dir)
        .env("HOME", &lab.dir)
        .arg("run")
        .args(words)
        .args([
            "-o",
            "StrictHostKeyChecking=accept-new",
            "-o",
            "UserKnownHostsFile=known",
            "--from",
            "project",
            "--script",
            "project/code",
            "--stdin",
            "project/input",
            &target,
        ])
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(output.stdout, b"ab");
    assert!(dest.join("text").is_file());
    assert!(!dest.join("code").exists());
    assert!(!dest.join("input").exists());
}
