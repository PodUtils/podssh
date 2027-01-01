//! A `ProxyCommand` of an `ssh_config` file (#462), as processes, against
//! OpenSSH's sshd: no command starts its program without a consent to its
//! exact words, and with it each one connects over the program, also where it
//! is the way of a jump host. Where a host has no sshd each test says so and
//! passes.
#![cfg(unix)]

mod cleanup;
#[path = "mux_engine/kit.rs"]
mod kit;
mod live_harness;

use std::process::{Command, Output, Stdio};

use kit::{kit, ran, text, Kit};

/// The config of a host `box` whose way is a program that adds a line to
/// `started`, and of `behind`, which is reached through it.
fn configure(k: &Kit, extra: &str) {
    let (dir, podssh, port) = (k.dir.display(), env!("CARGO_BIN_EXE_podssh"), k.port);
    let script = format!("echo x >>{dir}/started\nsleep 0.3\nexec {podssh} pipe stdio tcp:127.0.0.1:\"$2\"\n");
    std::fs::write(k.dir.join("way.sh"), script).unwrap();
    let key = std::fs::read_to_string(k.dir.join("sshd_host_key.pub")).unwrap();
    std::fs::write(k.dir.join("known_hosts"), format!("box,behind {key}")).unwrap();
    let config = format!(
        "Host box\n HostName 192.0.2.1\n Port {port}\n HostKeyAlias box\n ProxyCommand /bin/sh '{dir}/way.sh' %h %p{extra}\n\
         Host behind\n HostName 127.0.0.1\n Port {port}\n HostKeyAlias behind\n ProxyJump box\n\
         Host *\n User {}\n IdentityFile {dir}/key\n IdentitiesOnly yes\n UserKnownHostsFile {dir}/known_hosts\n",
        live_harness::this_user()
    );
    let path = k.dir.join("config");
    std::fs::write(&path, config).unwrap();
    std::fs::set_permissions(path, std::os::unix::fs::PermissionsExt::from_mode(0o600)).unwrap();
}

/// `podssh WORDS`, with nobody to ask.
fn podssh(k: &Kit, words: &[&str]) -> Output {
    let mux = k.mux(&[]);
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_podssh"));
    cmd.args(words).current_dir(&k.dir).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    for (name, value) in mux.get_envs() {
        match value {
            Some(value) => cmd.env(name, value),
            None => cmd.env_remove(name),
        };
    }
    cmd.env("XDG_CONFIG_HOME", k.dir.join("settings")).env_remove("SSH_ASKPASS").env_remove("DISPLAY");
    ran(cmd, b"")
}

fn starts(k: &Kit) -> usize {
    std::fs::read_to_string(k.dir.join("started")).unwrap_or_default().lines().count()
}

#[test]
fn each_command_needs_the_consent_and_then_goes_over_the_program() {
    let Some(k) = kit("consent", "Subsystem sftp internal-sftp\n") else { return };
    configure(&k, "");
    std::fs::write(k.dir.join("file"), "content").unwrap();
    let copied = k.dir.join("copied");
    let target = format!("box:{}", copied.display());
    let commands: &[&[&str]] = &[
        &["ssh", "box", "echo hello"],
        &["ssh", "behind", "echo hello"],
        &["cp", "--timeout", "30s", "file", &target],
        &["each", "box,behind", "--", "echo hello"],
        &["run", "box", "--", "echo hello"],
        &["job", "list", "box"],
        &["mux", "start", "box"],
        &["ping", "--count", "1", "box"],
    ];
    for words in commands {
        let out = podssh(&k, words);
        let said = text(&out.stderr);
        assert_eq!(out.status.code(), Some(78), "{words:?}: {said}");
        assert!(said.contains("--allow-proxy-command") && said.contains("config:5"), "{words:?}: {said}");
    }
    assert_eq!(starts(&k), 0, "a program started with no consent");

    // The flag shows the program and goes on; the time names its part.
    let out = podssh(&k, &["ssh", "-v", "--allow-proxy-command", "box", "echo hello"]);
    let said = text(&out.stderr);
    assert_eq!((out.status.code(), text(&out.stdout).as_str()), (Some(0), "hello\n"), "{said}");
    assert!(said.contains("\"/bin/sh\"") && said.contains("\"192.0.2.1\""), "{said}");
    let line = said.lines().find(|line| line.contains("of which the proxy took")).unwrap_or_else(|| panic!("{said}"));
    assert!(line.contains("connected in ") && !line.contains("took 0.0 s"), "{line}");

    for (n, words) in commands.iter().enumerate() {
        let before = starts(&k);
        let out = podssh(&k, words);
        assert_eq!(out.status.code(), Some(0), "{words:?}: {}", text(&out.stderr));
        assert!(starts(&k) > before, "{words:?} went another way");
        if n < 2 {
            assert_eq!(text(&out.stdout), "hello\n", "{words:?}");
        }
    }
    assert_eq!(std::fs::read_to_string(copied).unwrap(), "content");
    let before = starts(&k);
    let out = k.exec(&["-n", &k.host, "echo warm"], b"");
    assert_eq!((text(&out.stdout).as_str(), starts(&k)), ("warm\n", before), "{}", text(&out.stderr));

    // One more argument: refused everywhere, with what changed.
    configure(&k, " --more");
    for words in &commands[..6] {
        let out = podssh(&k, words);
        assert_eq!(out.status.code(), Some(78), "{words:?}");
        assert!(text(&out.stderr).contains("\"--more\" was added as word 5"), "{words:?}: {}", text(&out.stderr));
    }
    assert_eq!(starts(&k), before);

    // The start asks with the flag, and its run in the background goes by the
    // record that it made.
    assert_eq!(podssh(&k, &["mux", "stop", "box"]).status.code(), Some(0));
    let out = podssh(&k, &["mux", "start", "--allow-proxy-command", "box"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert!(text(&out.stderr).contains("--more") && starts(&k) > before, "{}", text(&out.stderr));
    assert_eq!(podssh(&k, &["mux", "stop", "box"]).status.code(), Some(0));
}

/// A machine of a home keeps the consent that `mux add` recorded, and not the
/// flag: a file that changes later starts nothing new.
#[test]
fn a_machine_of_a_home_keeps_no_open_consent() {
    let Some(k) = kit("consent-home", "MaxStartups 100\n") else { return };
    configure(&k, "");
    let key = std::fs::read_to_string(k.dir.join("sshd_host_key.pub")).unwrap();
    let config = k.dir.join("config").display().to_string();
    let add = |flag: &[&str]| {
        podssh(&k, &[&["mux", "add", "m", "--host-key", key.trim(), "--"], flag, &["-F", &config, "box"]].concat())
    };
    let out = add(&["--allow-proxy-command"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert!(text(&out.stderr).contains("starts this program"), "{}", text(&out.stderr));
    let kept = std::fs::read_to_string(k.home().join("registry.json")).unwrap();
    assert!(kept.contains("\"box\"") && !kept.contains("allow-proxy-command"), "{kept}");
    assert_eq!(podssh(&k, &["mux", "start", "m", "--wait", "30"]).status.code(), Some(0));
    assert_eq!(text(&podssh(&k, &["mux", "exec", "m", "echo here"]).stdout), "here\n");
    assert_eq!(podssh(&k, &["mux", "stop", "--all"]).status.code(), Some(0));
    let before = starts(&k);
    configure(&k, " --more");
    let out = podssh(&k, &["mux", "start", "m", "--wait", "10"]);
    assert_eq!((out.status.code() == Some(0), starts(&k)), (false, before), "{}", text(&out.stderr));
    let _ = podssh(&k, &["mux", "stop", "--all"]);
}

/// Text that a shell would run is never run, with the consent or not.
#[test]
fn words_for_a_shell_start_nothing() {
    let Some(k) = kit("shell", "") else { return };
    let mark = k.dir.join("ran");
    for extra in [
        format!("; touch {}", mark.display()),
        format!(" $(touch {})", mark.display()),
        format!(" \"`touch {}`\"", mark.display()),
        format!(" | touch {}", mark.display()),
    ] {
        configure(&k, &extra);
        let out = podssh(&k, &["ssh", "--allow-proxy-command", "box", "true"]);
        assert_eq!(out.status.code(), Some(78), "{extra}: {}", text(&out.stderr));
        assert!(text(&out.stderr).contains("is for a shell"), "{extra}: {}", text(&out.stderr));
    }
    // A host of the command line that is code to a shell goes into no word.
    configure(&k, "");
    let path = k.dir.join("config");
    let config = std::fs::read_to_string(&path).unwrap().replace("Host box\n HostName 192.0.2.1\n", "Host x*\n");
    std::fs::write(&path, config).unwrap();
    let host = format!("x$(touch {})", mark.display());
    let out = podssh(&k, &["ssh", "--allow-proxy-command", &host, "true"]);
    assert!(out.status.code() != Some(0) && !mark.exists(), "{}", text(&out.stderr));
    assert_eq!(starts(&k), 0);
}
