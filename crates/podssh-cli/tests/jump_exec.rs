//! A loopback carrier for the Windows lab and the delayed benchmark.
mod ssh_harness;

#[test]
#[ignore = "run by the jump benchmark with a throwaway key"]
fn lab_carrier() {
    let dir = std::path::PathBuf::from(std::env::var_os("JUMP_LAB").unwrap());
    let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
    let port = runtime.block_on(ssh_harness::start(&dir.join("host")));
    std::fs::write(dir.join("ready"), port.to_string()).unwrap();
    std::fs::rename(dir.join("ready"), dir.join("carrier")).unwrap();
    let mut end = String::new();
    std::io::stdin().read_line(&mut end).unwrap();
}

#[cfg(target_os = "linux")]
mod mux_home_kit;

#[cfg(target_os = "linux")]
#[test]
fn jump_shared_and_fallback_recover() {
    use mux_home_kit::{exec, program, runtime, wait, Lab};
    use std::sync::atomic::Ordering;
    use std::time::Duration;
    let Some(lab) = Lab::new(1) else { return };
    let rt = runtime();
    let (port, count) = rt.block_on(ssh_harness::start_counting(&lab.dir.join("id")));
    let path = lab.dir.join("dial");
    let pid = lab.dir.join("pid");
    std::fs::write(&path, format!("echo $$ >{}\nexec {} pipe stdio tcp:127.0.0.1:{port}\n", pid.display(), program()))
        .unwrap();
    let mut words = lab.words(lab.port());
    let proxy = format!("exec:sh {}", path.display());
    words.splice(
        0..1,
        ["-J", "user@hop", "--jump-proxy", &proxy, "--jump-host-key", "any", "--jump-login", "none", "--share-carrier"]
            .map(String::from),
    );
    lab.put(&["change", "m1"], &words);
    let quoted = words.join(" ").replace(&proxy, &format!(r#""{proxy}""#));
    lab.put(
        &["add", "m2", "--host-key", &lab.key(&lab.dir), "--fallback", &quoted],
        &lab.program_way("down", "exit 75"),
    );
    lab.good(&["start", "--all", "--processes", "solo", "--wait", "30"]);
    use podssh_cli::mux::home::place::Who;
    assert_eq!(lab.pid(Who::Guard), lab.pid(Who::All));
    let check = || {
        for name in ["m1", "m2"] {
            assert_eq!(rt.block_on(exec(&lab.home, name, "echo up")).unwrap().out, "up");
        }
    };
    check();
    assert_eq!(count.load(Ordering::SeqCst), 1);
    let original = std::fs::read_to_string(&pid).unwrap();
    lab.kill(original.trim().parse().unwrap());
    wait("a fresh carrier", Duration::from_secs(30), || (count.load(Ordering::SeqCst) > 1).then_some(()));
    lab.all_up();
    check();
    assert_eq!(count.load(Ordering::SeqCst), 2);
    assert_ne!(lab.ask(&["start", "--all", "--processes", "one"]).0, 0);
    lab.good(&["stop", "--all"]);
    lab.start();
    check();
    assert_eq!(lab.pid(Who::Guard), lab.pid(Who::All));
}

#[cfg(target_os = "linux")]
#[test]
fn jump_exec_checks_both_keys_and_never_offers_the_target_key_to_none() {
    use mux_home_kit::{program, runtime, Lab};
    use podssh_ssh::russh::keys::ssh_key;
    use std::process::Command;
    let Some(lab) = Lab::new(1) else { return };
    let rt = runtime();
    let port = rt.block_on(ssh_harness::start(&lab.dir.join("id")));
    let fingerprint = |name: &str| {
        let key = std::fs::read_to_string(lab.dir.join(name)).unwrap();
        ssh_key::PublicKey::from_openssh(&key).unwrap().fingerprint(ssh_key::HashAlg::Sha256).to_string()
    };
    let pin = fingerprint("id.pub");
    let other = fingerprint("sshd_host_key.pub");
    let file = lab.dir.join("known");
    std::fs::write(&file, format!("alias {}\n", lab.key(&lab.dir))).unwrap();
    let proxy = format!("exec:{} pipe stdio tcp:127.0.0.1:{port}", program());
    let mut way = lab.words(lab.port());
    way.remove(0);
    let run = |hop: &str, key: &str, extra: &[&str]| {
        let mut cmd = Command::new(program());
        cmd.env("HOME", &lab.dir)
            .env_remove("HTTPS_PROXY")
            .env_remove("https_proxy")
            .args([
                "ssh",
                "-J",
                hop,
                "--jump-proxy",
                &proxy,
                "--jump-host-key",
                key,
                "--jump-login",
                "none",
                "-o",
                "StrictHostKeyChecking=yes",
                "-o",
                "GlobalKnownHostsFile=none",
                "-o",
                &format!("UserKnownHostsFile={}", file.display()),
                "-o",
                "HostKeyAlias=alias",
                "-o",
                "ConnectTimeout=5",
                "-o",
                "BatchMode=yes",
            ])
            .args(extra)
            .args(&way)
            .arg("echo once")
            .output()
            .unwrap()
    };
    let ok = run("user@hop", &pin, &[]);
    assert_eq!(ok.stdout, b"once\n");
    assert!(ok.status.success());
    let any = run("user@hop", "any", &[]);
    assert_eq!((any.stdout.as_slice(), any.stderr.as_slice()), (&b"once\n"[..], &b""[..]), "any says nothing");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), format!("alias {}\n", lab.key(&lab.dir)));
    assert!(!lab.dir.join(".ssh").exists(), "no key of the carrier is recorded");
    // The harness accepts any public key for key-* but refuses none.
    for rejected in [
        run("key-user@hop", &pin, &[]),
        run("user@hop", &other, &[]),
        run("user@hop", "any", &["--login-method", "none"]),
    ] {
        assert!(!rejected.status.success());
        assert!(rejected.stdout.is_empty());
    }
    std::fs::write(&file, format!("alias {}", std::fs::read_to_string(lab.dir.join("id.pub")).unwrap())).unwrap();
    assert!(!run("user@hop", "any", &[]).status.success());
}

#[cfg(target_os = "linux")]
#[test]
fn jump_mux_start_runs_the_dialer_with_its_private_environment() {
    use mux_home_kit::{program, runtime, Lab};
    let Some(mut lab) = Lab::new(1) else { return };
    let rt = runtime();
    let port = rt.block_on(ssh_harness::start(&lab.dir.join("id")));
    let file = lab.dir.join("known");
    std::fs::write(&file, format!("alias {}\n", lab.key(&lab.dir))).unwrap();
    let env = lab.dir.join("env");
    podssh_relay::cache::create_new_private(&env).unwrap();
    std::fs::write(&env, "PRIVATE=present\n").unwrap();
    let path = lab.dir.join("program");
    std::fs::write(
        &path,
        format!(
            r#"[ "$PUBLIC:$PRIVATE:$PASSED" = "test:present:ok" ] || exit 77
exec {} pipe stdio tcp:127.0.0.1:{port}
"#,
            program()
        ),
    )
    .unwrap();
    let mut args = lab.words(lab.port());
    args.remove(0);
    lab.env.push(("PASSED".into(), "ok".into()));
    let proxy = format!("exec:sh {}", path.display());
    let known = format!("UserKnownHostsFile={}", file.display());
    let mut cmd = vec![
        "start",
        "--mux-key",
        "handle",
        "--wait",
        "15",
        "-J",
        "user@hop",
        "--jump-proxy",
        &proxy,
        "--jump-login",
        "none",
        "--jump-host-key",
        "any",
        "--dial-env",
        "PUBLIC=test",
        "--dial-env",
        "PASSED",
        "--dial-env-file",
        env.to_str().unwrap(),
        "-o",
        "BatchMode=yes",
        "-o",
        "StrictHostKeyChecking=yes",
        "-o",
        "GlobalKnownHostsFile=none",
        "-o",
        &known,
        "-o",
        "HostKeyAlias=alias",
    ];
    cmd.extend(args.iter().map(String::as_str));
    let result = lab.typed(&cmd, b"");
    let ran = result.status.success().then(|| lab.typed(&["exec", "handle", "echo once"], b""));
    let _ = lab.typed(&["stop", "handle"], b"");
    assert!(result.status.success(), "{}", String::from_utf8_lossy(&result.stderr));
    assert_eq!(ran.unwrap().stdout, b"once\n");
}
