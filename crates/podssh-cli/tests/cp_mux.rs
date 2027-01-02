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
    let config_dir = lab.dir.join(".ssh");
    std::fs::create_dir_all(&config_dir).unwrap();
    let config = config_dir.join("config");
    std::fs::write(&config, "Host m1\n Port invalid\n").unwrap();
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
    run(&["mv", &path("there"), &path("moved")]);
    assert!(!lab.dir.join("there").exists());
    assert_eq!(std::fs::read(lab.dir.join("moved")).unwrap(), b"one");
    let explicit = Command::new(program())
        .args(["cp", "-F"])
        .arg(&config)
        .args([&path("moved"), "back"])
        .current_dir(&lab.dir)
        .env("HOME", &lab.dir)
        .env("PODSSH_MUX_HOME", &lab.home.dir)
        .env("PODSSH_OFFLINE", "1")
        .env("PODSSH_TIMEOUT", "30s")
        .output()
        .unwrap();
    let why = String::from_utf8_lossy(&explicit.stderr);
    assert!(!explicit.status.success() && why.contains("invalid"), "{why}");
    assert_eq!(lab.logins(), login);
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
    let mut bytes = vec![0; 24 << 20];
    bytes[0] = 19;
    bytes[16 << 20] = 23;
    std::fs::write(src.join("large"), &bytes).unwrap();
    std::fs::write(src.join("two\nlines"), b"contents").unwrap();
    std::fs::write(src.join("omit"), b"no").unwrap();
    std::os::unix::fs::symlink("large", src.join("link")).unwrap();
    let mut cmd = Command::new(program());
    cmd.args(["cp", "--timeout", "90s", "-v", "-r", "--sparse", "--exclude", "omit", "-l", "32000"])
        .arg(format!("m1:{}/.", src.display()))
        .arg(format!("m2:{}", dst.display()))
        .env("PODSSH_MUX_HOME", &lab.home.dir)
        .env("PODSSH_CACHE_DIR", &cache)
        .env("TMPDIR", src.join("omit"))
        .env("HOME", &lab.dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = cmd.spawn().unwrap();
    wait("one complete chunk", Duration::from_secs(60), || {
        assert!(child.try_wait().unwrap().is_none(), "copy ended before a checkpoint");
        std::fs::read_dir(&cache).ok()?.flatten().find_map(|entry| {
            if entry.path().extension()? != "resume" {
                return None;
            }
            let data = std::fs::read(entry.path()).ok()?;
            let record: serde_json::Value = serde_json::from_slice(&data).ok()?;
            (record["offset"].as_u64()? >= 8 << 20).then_some(())
        })
    });
    let logins = (lab.logins().len(), mux_home_kit::children(server.pid()).len());
    child.kill().unwrap();
    child.wait().unwrap();
    assert_eq!(logins, (2, 2), "one warm login and one bulk login per server");
    assert!(!dst.join("large").exists());
    let got = cmd.output().unwrap();
    let err = String::from_utf8_lossy(&got.stderr);
    assert!(got.status.success() && err.contains("continuing "), "{err}");
    assert_eq!(std::fs::read(dst.join("large")).unwrap(), bytes);
    use std::os::unix::fs::MetadataExt;
    assert!(dst.join("large").metadata().unwrap().blocks() * 512 < bytes.len() as u64 / 2);
    assert_eq!(std::fs::read(dst.join("two\nlines")).unwrap(), b"contents");
    assert_eq!(std::fs::read_link(dst.join("link")).unwrap(), std::path::Path::new("large"));
    assert!(!dst.join("omit").exists());
}

/// A bulk transfer has a login of its own while the warm login runs a command.
#[test]
fn a_large_download_leaves_the_warm_login_available() {
    use mux_home_kit::wait;
    use std::io::Read;
    use std::process::Stdio;
    use std::time::Duration;

    let Some(lab) = Lab::with_server(1, "Subsystem sftp internal-sftp\n") else { return };
    lab.start();
    let warm = lab.logins();
    let bytes = vec![27; 12 << 20];
    let path = lab.dir.join("big");
    std::fs::write(&path, &bytes).unwrap();
    let command = || {
        let mut cmd = Command::new(program());
        cmd.current_dir(&lab.dir)
            .env("PODSSH_MUX_HOME", &lab.home.dir)
            .env("HOME", &lab.dir)
            .env("PODSSH_TIMEOUT", "40s")
            .env_remove("PODSSH_OFFLINE")
            .stdin(Stdio::null());
        cmd
    };
    let mut copy = command()
        .args(["cp", "-l", "16000", &format!("m1:{}", path.display()), "back"])
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    wait("a separate bulk login", Duration::from_secs(30), || {
        if let Some(code) = copy.try_wait().unwrap() {
            let mut why = String::new();
            copy.stderr.take().unwrap().read_to_string(&mut why).unwrap();
            panic!("copy ended before a second login: {code} {why}");
        }
        (lab.logins().len() == warm.len() + 1).then_some(())
    });
    let ran = command().env("PODSSH_OFFLINE", "1").args(["each", "m1", "--", "echo ready"]).output().unwrap();
    assert!(ran.status.success() && String::from_utf8_lossy(&ran.stdout).contains("ready"));
    assert!(copy.try_wait().unwrap().is_none(), "the command completed during the copy");
    assert!(copy.wait().unwrap().success());
    assert_eq!(std::fs::read(lab.dir.join("back")).unwrap(), bytes);
}

#[test]
fn a_lost_command_is_unknown_and_runs_once() {
    for verb in ["run", "each"] {
        lose_reply(verb);
    }
}

fn lose_reply(verb: &str) {
    use mux_home_kit::wait;
    use std::process::Stdio;
    use std::time::Duration;

    let Some(lab) = Lab::with_server(1, "Subsystem sftp internal-sftp\nSetEnv COPY_TEST_DIR={test_dir}\n") else {
        return;
    };
    lab.start();
    let src = lab.dir.join("src");
    let project = lab.dir.join("project");
    std::fs::create_dir(&src).unwrap();
    std::fs::create_dir(&project).unwrap();
    let gate = lab.dir.join("gate");
    assert!(Command::new("mkfifo").arg(&gate).status().unwrap().success());
    let keep = std::fs::OpenOptions::new().read(true).write(true).open(&gate).unwrap();
    let mux = lab.pid(podssh_cli::mux::home::place::Who::All);
    let mut cmd = Command::new(program());
    let effect = "exec 3< ../gate; printf x >> count; cat <&3";
    match verb {
        "run" => cmd.args(["run", "--from", "src", &format!("m1:{}", project.display()), "--", effect]),
        _ => cmd.args(["each", "m1", "--", &format!("cd \"$COPY_TEST_DIR/project\" && {{ {effect}; }}")]),
    };
    cmd.current_dir(&lab.dir)
        .env("HOME", &lab.dir)
        .env("PODSSH_MUX_HOME", &lab.home.dir)
        .env("PODSSH_OFFLINE", "1")
        .env("PODSSH_TIMEOUT", "40s")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    let mut child = cmd.spawn().unwrap();
    let count = project.join("count");
    wait("remote command started", Duration::from_secs(30), || {
        assert!(child.try_wait().unwrap().is_none());
        (std::fs::read(&count).ok()?.as_slice() == b"x").then_some(())
    });
    lab.kill(mux);
    drop(keep);
    wait("client observed the lost reply", Duration::from_secs(25), || child.try_wait().unwrap());
    let out = child.wait_with_output().unwrap();
    assert!(!out.status.success());
    let why = String::from_utf8_lossy(&out.stderr);
    assert!(why.contains("outcome unknown"), "{why}");
    assert_eq!(std::fs::read(count).unwrap(), b"x");
}
