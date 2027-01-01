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

/// Two separate stock daemons, a directory, a real kill at a saved chunk
/// and a client with no usable temporary directory.
#[test]
fn a_tree_continues_between_two_servers() {
    use mux_home_kit::{sshd, wait};
    use std::process::Stdio;
    use std::time::Duration;

    let extra = "Subsystem sftp internal-sftp\n";
    let Some(lab) = Lab::with_server(1, extra) else { return };
    let second = lab.dir.join("second");
    std::fs::create_dir(&second).unwrap();
    let server = sshd::start_with(&second, &lab.dir.join("id.pub"), extra).unwrap();
    lab.put(&["add", "m2", "--host-key", &lab.key(&second)], &lab.words(server.port));
    lab.start();
    let src = lab.dir.join("src");
    let dst = second.join("dst");
    std::fs::create_dir(&src).unwrap();
    std::fs::create_dir(&dst).unwrap();
    let cache = lab.dir.join("cache");
    let bytes = vec![19; 24 << 20];
    std::fs::write(src.join("large"), &bytes).unwrap();
    std::fs::write(src.join("two\nlines"), b"contents").unwrap();
    std::fs::write(src.join("omit"), b"no").unwrap();
    std::os::unix::fs::symlink("large", src.join("link")).unwrap();
    let mut cmd = Command::new(program());
    cmd.args(["cp", "--timeout", "90s", "-v", "-r", "--exclude", "omit", "-l", "32000"])
        .arg(format!("m1:{}/.", src.display())).arg(format!("m2:{}", dst.display()))
        .env("PODSSH_MUX_HOME", &lab.home.dir).env("PODSSH_CACHE_DIR", &cache)
        .env("TMPDIR", src.join("omit")).env("HOME", &lab.dir)
        .stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn().unwrap();
    wait("one complete chunk", Duration::from_secs(60), || {
        assert!(child.try_wait().unwrap().is_none(), "copy ended before a checkpoint");
        std::fs::read_dir(&cache).ok()?.flatten().find_map(|entry| {
            if entry.path().extension()? != "resume" { return None; }
            let data = std::fs::read(entry.path()).ok()?;
            let record: serde_json::Value = serde_json::from_slice(&data).ok()?;
            (record["offset"].as_u64()? >= 8 << 20).then_some(())
        })
    });
    child.kill().unwrap();
    child.wait().unwrap();
    assert!(!dst.join("large").exists());
    let got = cmd.output().unwrap();
    let err = String::from_utf8_lossy(&got.stderr);
    assert!(got.status.success() && err.contains("continuing "), "{err}");
    assert_eq!(std::fs::read(dst.join("large")).unwrap(), bytes);
    assert_eq!(std::fs::read(dst.join("two\nlines")).unwrap(), b"contents");
    assert_eq!(std::fs::read_link(dst.join("link")).unwrap(), std::path::Path::new("large"));
    assert!(!dst.join("omit").exists());
}
