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

use serde_json::Value;

#[test]
fn deadlines() {
    let Some(lab) = Lab::new(1) else { return };
    let host = lab.words(lab.port()).pop().unwrap();
    let stalled = std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).unwrap();
    let slow = format!("{host}:{}", stalled.local_addr().unwrap().port());
    let o = client(&lab, "each")
        .args(["--parallel", "1", "--timeout", "0.5", "--jsonl", &format!("{slow},{host}"), "true"])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(255), "{}", String::from_utf8_lossy(&o.stderr));
    let rows: Vec<Value> =
        o.stdout.split(|c| *c == 10).filter(|s| !s.is_empty()).map(|s| serde_json::from_slice(s).unwrap()).collect();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["failure"], "timeout");
    assert_eq!(rows[0]["sent"], false);
    assert!(rows[1]["exit"].is_null());
    let o = client(&lab, "each")
        .args(["--json", "--host-timeout", "2", &host, "printf ready; timeout 6 tail -f /dev/null"])
        .output()
        .unwrap();
    let r: Value = serde_json::from_slice(&o.stdout).unwrap();
    let h = &r["hosts"][0];
    assert_eq!(h["kind"], "unknown");
    assert_eq!(h["failure"], "host-timeout");
    assert_eq!(h["stdout"], "ready");
    assert!(h["error"].as_str().unwrap().contains("outcome unknown"));
}

#[test]
fn watch_changes_once() {
    use std::os::unix::fs::PermissionsExt;
    let Some(lab) = Lab::new(1) else { return };
    let host = lab.words(lab.port()).pop().unwrap();
    let hook = lab.dir.join("hook");
    std::fs::write(&hook, "#!/bin/sh\nprintf '%s\\n' \"$1\" >> events\n").unwrap();
    std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o700)).unwrap();
    let probe = format!(r#"cd '{}' && echo "$SSH_CONNECTION" >> polls && mkdir once"#, lab.dir.display());
    let o = client(&lab, "each")
        .args(["--watch", "0.2", "--jsonl", "--timeout", "3", "--hook", "./hook", &host, &probe])
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let event: Value = serde_json::from_slice(&o.stdout).unwrap();
    assert_eq!(event["event"], "command.changed");
    let polls = std::fs::read_to_string(lab.dir.join("polls")).unwrap();
    assert!(polls.lines().count() >= 2);
    assert!(polls.lines().all(|line| !line.is_empty() && Some(line) == polls.lines().next()));
    assert_eq!(std::fs::read_to_string(lab.dir.join("events")).unwrap(), "command.changed\n");
}

#[test]
fn inventories() {
    let Some(lab) = Lab::new(1) else { return };
    let host = lab.words(lab.port()).pop().unwrap();
    let file = lab.dir.join("hosts");
    std::fs::write(&file, format!("# group\n{host}\n{host}\n")).unwrap();
    for path in ["hosts", "-"] {
        let o = client(&lab, "each")
            .args(["--hosts-file", path, "--json", "--", "printf", "ok"])
            .stdin(std::fs::File::open(&file).unwrap())
            .output()
            .unwrap();
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        let r: Value = serde_json::from_slice(&o.stdout).unwrap();
        assert_eq!(r["counts"]["ok"], 1);
        assert_eq!(r["hosts"][0]["stdout"], "ok");
    }
    lab.add("m,2", &[]);
    lab.start();
    // The client port identifies this SSH connection as well as its endpoints.
    let probe = r#"printf '%s' "$SSH_CONNECTION""#;
    let warm = lab.typed(&["exec", "m1", probe], b"");
    assert!(warm.status.success() && !warm.stdout.is_empty());
    let mut cmd = Command::new(program());
    std::fs::write(lab.dir.join("data"), "warm").unwrap();
    let o = cmd
        .current_dir(&lab.dir)
        .args(["each", "--home"])
        .arg(&lab.home.dir)
        .args(["--all", "--timeout", "10", "--stdin", "data", "--json", "--", &format!("cat; {probe}")])
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let r: Value = serde_json::from_slice(&o.stdout).unwrap();
    assert_eq!(r["counts"]["ok"], 2);
    let first = r["hosts"].as_array().unwrap().iter().find(|row| row["host"] == "m1").unwrap();
    assert_eq!(first["stdout"].as_str().unwrap().as_bytes(), [b"warm".as_slice(), &warm.stdout].concat());
}

#[test]
fn twenty() {
    let Some(lab) = Lab::new(1) else { return };
    let host = lab.words(lab.port()).pop().unwrap();
    let (user, addr) = host.split_once('@').unwrap();
    let stalled = std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).unwrap();
    let dead = std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).unwrap().local_addr().unwrap().port();
    let names = (0..20).map(|i| format!("n{i}")).collect::<Vec<_>>().join(" ");
    let config = format!(
        "Host n0\n Port {dead}\nHost n1\n Port {}\nHost {names}\n HostName {addr}\n User {user}\n Port {}\n",
        stalled.local_addr().unwrap().port(),
        lab.port()
    );
    std::fs::write(lab.dir.join("config"), config).unwrap();
    std::fs::write(lab.dir.join("input"), b"same\0bytes").unwrap();
    let o = Command::new(program())
        .current_dir(&lab.dir)
        .env("HOME", &lab.dir)
        .args([
            "each",
            "--direct",
            "-F",
            "config",
            "-i",
            "id",
            "-o",
            "StrictHostKeyChecking=accept-new",
            "-o",
            "UserKnownHostsFile=known",
            "--all",
            // Time for 18 logins at once on a busy host; one host stands still.
            "--host-timeout",
            "15",
            "--timeout",
            "60",
            "--stdin",
            "input",
            "--json",
            "--",
            "cat",
        ])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(255), "{}", String::from_utf8_lossy(&o.stderr));
    let r: Value = serde_json::from_slice(&o.stdout).unwrap();
    assert_eq!(r["counts"]["ok"], 18, "{}", String::from_utf8_lossy(&o.stderr));
    assert_eq!(r["counts"]["failed"], 2);
    let hosts = r["hosts"].as_array().unwrap();
    for host in hosts {
        match host["host"].as_str().unwrap() {
            "n0" => assert_eq!(host["failure"], "connect"),
            "n1" => assert_eq!(host["failure"], "host-timeout"),
            _ => assert_eq!(host["stdout"], "same\0bytes"),
        }
    }
}

#[test]
fn bounded_or_files() {
    let Some(lab) = Lab::new(1) else { return };
    let host = lab.words(lab.port()).pop().unwrap();
    let bytes = vec![b'y'; (1 << 20) + 1];
    std::fs::write(lab.dir.join("input"), &bytes).unwrap();
    for files in [false, true] {
        let mut cmd = client(&lab, "each");
        if files {
            cmd.args(["--output-dir", "out"]);
        }
        let o = cmd.args(["--jsonl", "--stdin", "input", &host, "cat"]).output().unwrap();
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        let h: Value = serde_json::from_slice(&o.stdout).unwrap();
        assert_eq!(h["sent"], true);
        assert!(h["kind"].is_null());
        assert_eq!(h["status"], 0);
        if files {
            let path = lab.dir.join(h["files"]["stdout"].as_str().unwrap());
            assert!(std::fs::read(path).unwrap() == bytes);
        } else {
            assert_eq!(h["truncated"], true);
            assert_eq!(h["stdout"].as_str().unwrap().len(), 1 << 20);
        }
    }
}

#[test]
fn script_upload_is_complete_before_execution() {
    use podssh_cli::{each::input::Files, ssh::args::SshArgs};
    use std::io::Write;
    use std::process::Stdio;
    let dir = std::env::temp_dir().join(format!("script-{}", rand::random::<u64>()));
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("source");
    std::fs::write(&path, "echo called >> count\nprintf %s \"$1\"").unwrap();
    let tools = dir.join("tools");
    std::fs::create_dir(&tools).unwrap();
    for tool in ["sh", "mktemp", "cat", "wc", "head", "tail", "rm"] {
        let path = std::env::var_os("PATH").unwrap();
        let found = std::env::split_paths(&path).map(|dir| dir.join(tool)).find(|path| path.is_file());
        std::os::unix::fs::symlink(found.expect(tool), tools.join(tool)).unwrap();
    }
    let input = dir.join("data");
    std::fs::write(&input, b"binary\0input").unwrap();
    for stdin in [None, Some(input.to_str().unwrap().to_string())] {
        let files = Files { script: Some(path.to_str().unwrap().into()), stdin, lf: false };
        let mut ssh = SshArgs { command: vec!["private-value".into()], ..Default::default() };
        let bytes = files.prepare(&mut ssh, &mut Vec::new()).unwrap().unwrap();
        let command = ssh.command.join(" ");
        for (i, n) in [bytes.len() - 1, bytes.len()].into_iter().enumerate() {
            let mut child = Command::new("/bin/sh")
                .args(["-c", &command])
                .current_dir(&dir)
                .env("PATH", &tools)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap();
            child.stdin.take().unwrap().write_all(&bytes[..n]).unwrap();
            let out = child.wait_with_output().unwrap();
            assert_eq!(dir.join("count").exists(), i == 1, "a short upload executed");
            assert_eq!(out.status.success(), i == 1);
            if i == 1 {
                assert_eq!(out.stdout, b"private-value");
                assert_eq!(std::fs::read(dir.join("count")).unwrap(), b"called\n");
                std::fs::remove_file(dir.join("count")).unwrap();
            }
        }
        assert!(!command.contains("private-value"));
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_silent_watch_host_does_not_trigger_a_login_storm() {
    use std::net::{Ipv4Addr, TcpListener, TcpStream};
    use std::sync::atomic::{AtomicBool, Ordering};

    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let address = listener.local_addr().unwrap();
    let finished = AtomicBool::new(false);
    std::thread::scope(|scope| {
        let count = scope.spawn(|| {
            let mut attempts = 0;
            while let Ok((connection, _)) = listener.accept() {
                if finished.load(Ordering::Acquire) {
                    break;
                }
                attempts += 1;
                drop(connection);
            }
            attempts
        });
        let out = Command::new(program())
            .args(["each", "--direct", "-F", "none", "--watch", "0.02", "--timeout", "0.8", "--jsonl"])
            .arg(address.to_string())
            .output();
        finished.store(true, Ordering::Release);
        let _ = TcpStream::connect(address);
        assert_eq!(count.join().unwrap(), 1);
        let out = out.unwrap();
        assert!(out.status.success());
        let event: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(event["event"], "machine.silent");
    });
}
