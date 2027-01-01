//! Exercise the command road through the real CLI and its local SSH server.
use std::process::Command;

use super::login::{run, server, user_key};
use super::{ssh, ssh_harness, Home};
use podssh_cli::ssh::resolve::resolve_or_refuse;

#[test]
fn config_selects_no_program_without_a_consent() {
    let home = Home::new("exec-config");
    // With a complete pin policy, a later trust check cannot mask a provenance bug.
    let mine = std::env::current_exe().unwrap().display().to_string();
    for value in [&format!("exec:'{mine}'"), &format!("'{mine}' %h %p"), "exec:fixture/podssh proxy %h %p"] {
        let config = home.file("config", &format!("Host other\n ProxyCommand {value}\n"));
        let mut args = vec!["-F", &config];
        for option in ["StrictHostKeyChecking=yes", "UserKnownHostsFile=pin", "GlobalKnownHostsFile=none"] {
            args.extend(["-o", option]);
        }
        args.push("other");
        let err = resolve_or_refuse(&ssh(&args), &home.env()).err().unwrap_or_else(|| panic!("accepted {value}"));
        assert_eq!(err.code, 78, "{value}: {}", err.message);
        let why = if value.contains("fixture") { "working directory" } else { "--allow-proxy-command" };
        assert!(err.message.contains(why) && err.message.contains("ProxyCommand=none"), "{}", err.message);
    }
}

#[test]
fn command_line_refusals_never_start_the_helper() {
    let home = Home::new("exec-refusals");
    let err = resolve_or_refuse(&ssh(&["-F", "none", "-o", "ProxyCommand=exec:unreachable", "other"]), &home.env())
        .unwrap_err();
    assert!(err.message.contains("StrictHostKeyChecking=yes"), "{}", err.message);

    let marker = home.0.join("helper-started");
    let probe = std::env::current_exe().unwrap();
    let helper = format!(r#""{}" --exact exec_proxy::record_helper_start"#, probe.display());
    let mut control = Command::new(&probe);
    control.args(["--exact", "exec_proxy::record_helper_start"]).env("PODSSH_TEST_HELPER_MARKER", &marker);
    assert_eq!(run(&home.0, control).0, 0);
    std::fs::remove_file(&marker).expect("the positive control ran the helper");
    for key in ["ProxyCommand exec:", "KnownHostsCommand "] {
        let config = home.file("config", &format!("Host other\n {key}{helper}\n"));
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_podssh"));
        cmd.args([
            "ssh",
            "-F",
            &config,
            "-o",
            "StrictHostKeyChecking=yes",
            "-o",
            "UserKnownHostsFile=pin",
            "-o",
            "GlobalKnownHostsFile=none",
            // Nobody sits at a console that the run may have.
            "-o",
            "BatchMode=yes",
            "other",
        ])
        .env("PODSSH_TEST_HELPER_MARKER", &marker);
        let (code, out, stderr) = run(&home.0, cmd);
        assert_eq!((code, out.as_str()), (78, ""), "{key}: {stderr}");
        assert!(!marker.exists(), "{key}: helper started");
    }
    let cases = [
        (&["--direct"][..], helper.clone(), "plain SSH destination"),
        (&["-J", "jump"], helper.clone(), "plain SSH destination"),
        (&["-4"], helper.clone(), "plain SSH destination"),
        (&["-S", "socket"], helper.clone(), if cfg!(windows) { "passes descriptors" } else { "ControlPath" }),
        (&[][..], "%n".to_owned(), "executable literally"),
        (&[][..], "helper%h".to_owned(), "executable literally"),
        (&[][..], String::new(), "names no program"),
        (&[][..], "''".into(), "executable literally"),
        (&[][..], format!("{helper} --host=%n"), "whole argument"),
        (&["-o", "StrictHostKeyChecking=accept-new"], helper.clone(), "StrictHostKeyChecking=yes"),
        (&["-o", "UserKnownHostsFile=first second"], helper.clone(), "UserKnownHostsFile"),
        (&["-o", "UserKnownHostsFile=none"], helper.clone(), "UserKnownHostsFile"),
        (&["-o", "GlobalKnownHostsFile=other"], helper.clone(), "GlobalKnownHostsFile"),
    ];
    for (extra, program, why) in cases {
        let option = format!("ProxyCommand=exec:{program}");
        let mut args = vec!["-F", "none"];
        args.extend(extra);
        args.extend([
            "-o",
            "StrictHostKeyChecking=yes",
            "-o",
            "UserKnownHostsFile=pin",
            "-o",
            "GlobalKnownHostsFile=none",
            "-o",
            &option,
            "user@build.example",
        ]);
        let err = resolve_or_refuse(&ssh(&args), &home.env()).unwrap_err();
        assert_eq!(err.code, 64);
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_podssh"));
        cmd.arg("ssh").args(&args).env("PODSSH_TEST_HELPER_MARKER", &marker);
        let (code, _, stderr) = run(&home.0, cmd);
        assert_eq!(code, 64, "{extra:?}: {stderr}");
        assert!(!marker.exists(), "{extra:?}: helper started");
        assert!(err.message.contains(why), "{extra:?}, {program}: {}", err.message);
    }
}

#[cfg(windows)]
#[test]
fn windows_batch_helpers_are_refused_before_spawn() {
    let home = Home::new("exec-batch");
    let marker = home.0.join("started");
    let batch = home.file("fixture.CmD", "@echo started > \"%PODSSH_TEST_HELPER_MARKER%\"\n");
    let bat = home.file("fixture.BaT", "@echo started > \"%PODSSH_TEST_HELPER_MARKER%\"\n");
    let mut programs = vec![batch.clone(), bat, "fixture".to_owned()];
    let link = home.0.join("linked.exe");
    match std::os::windows::fs::symlink_file(&batch, &link) {
        Ok(()) => programs.push(link.display().to_string()),
        Err(e) if e.raw_os_error() == Some(1314) => {} // Making a link needs Developer Mode or the privilege.
        Err(e) => panic!("could not create the test link: {e}"),
    }
    for file in programs {
        let option = format!(r#"ProxyCommand=exec:"{file}""#);
        let args = [
            "-F",
            "none",
            "-o",
            "StrictHostKeyChecking=yes",
            "-o",
            "GlobalKnownHostsFile=none",
            "-o",
            "UserKnownHostsFile=pin",
            "-o",
            &option,
            "tester@build.example",
        ];
        if file != "fixture" {
            assert_eq!(resolve_or_refuse(&ssh(&args), &home.env()).unwrap_err().code, 64);
        }
        let mut command = Command::new(env!("CARGO_BIN_EXE_podssh"));
        command.arg("ssh").args(args);
        command.env("PODSSH_TEST_HELPER_MARKER", &marker).env("PATH", &home.0);
        let (code, out, err) = run(&home.0, command);
        let want = if file == "fixture" { 78 } else { 64 }; // By its name none is found.
        assert_eq!((code, out.as_str()), (want, ""), "{err}");
        assert!(!marker.exists());
    }
}

#[test]
fn record_helper_start() {
    if let Some(path) = std::env::var_os("PODSSH_TEST_HELPER_MARKER") {
        std::fs::write(path, "started").unwrap();
    }
}

#[test]
fn two_pinned_servers_keep_their_own_mux_handles() {
    let home = Home::new("exec-mux");
    let handle = format!("exec-lease-{}", std::process::id());
    let (first_server, port) = server(&home.0, "ed25519", None);
    let client = user_key(&home.0, "ed25519");
    let key = |path: &str| std::fs::read_to_string(home.0.join(path)).unwrap();
    let pin = home.file("pin", &format!("lease {}\n", key("host_key_ed25519.pub").trim()));
    let bin = env!("CARGO_BIN_EXE_podssh");
    let proxy = format!("ProxyCommand=exec:\"{bin}\" pipe stdio tcp:localhost:{port}");
    let file = format!("UserKnownHostsFile=\"{pin}\"");
    let opts = [
        "-F",
        "none",
        "-i",
        &client,
        "-o",
        "BatchMode=yes",
        "-o",
        "StrictHostKeyChecking=yes",
        "-o",
        "GlobalKnownHostsFile=none",
        "-o",
        &file,
        "-o",
        "HostKeyAlias=lease",
        "-o",
        "HostName=resolved.example",
        "-o",
        &proxy,
    ];
    let invoke = |args: Vec<&str>| {
        let mut cmd = Command::new(bin);
        cmd.args(args);
        run(&home.0, cmd)
    };
    let via = |prefix: &[&str], tail: &[&str]| invoke([prefix, &opts, tail].concat());
    let (rc, stdout, stderr) = via(&["ssh"], &["tester@build.example", "greet"]);
    assert_eq!((rc, stdout.as_str()), (0, ssh_harness::GREETING), "{stderr}");
    home.file("pin", &format!("lease {}\n", key("id_ed25519.pub").trim()));
    let (rc, stdout, stderr) = via(&["ssh"], &["tester@build.example", "greet"]);
    assert!(rc == 255 && stdout.is_empty() && stderr.to_lowercase().contains("changed"), "{rc} {stdout} {stderr}");
    for contents in [String::new(), format!("@revoked lease {}\n", key("host_key_ed25519.pub").trim())] {
        home.file("pin", &contents);
        let (code, out, err) = via(&["ssh"], &["tester@build.example", "greet"]);
        assert_eq!((code, out.as_str()), (255, ""), "{err}");
    }
    std::fs::remove_file(&pin).unwrap();
    let (code, out, err) = via(&["ssh"], &["tester@build.example", "greet"]);
    assert_eq!((code, out.as_str()), (255, ""), "{err}");
    home.file("pin", &format!("lease {}\n", key("host_key_ed25519.pub").trim()));
    let (rc, _, err) =
        via(&["mux", "start", "--control-persist", "60s", "--mux-key", &handle], &["tester@build.example"]);
    assert_eq!(rc, 0, "{err}");
    let first = invoke(vec!["mux", "exec", "-n", &handle, "greet"]);
    let second = invoke(vec!["mux", "exec", "-n", "--mux-key", &handle, "build.example", "greet"]);
    let other = Home::new("second-server");
    let (_server2, port2) = server(&other.0, "ed25519", None);
    let pin2 =
        other.file("pin", &format!("lease {}", std::fs::read_to_string(other.0.join("host_key_ed25519.pub")).unwrap()));
    let file2 = format!("UserKnownHostsFile=\"{pin2}\"");
    let proxy2 = format!("ProxyCommand=exec:\"{bin}\" pipe stdio tcp:localhost:{port2}");
    let mut opts2 = opts;
    for opt in &mut opts2 {
        if *opt == file {
            *opt = &file2;
        }
        if *opt == proxy {
            *opt = &proxy2;
        }
    }
    let handle2 = format!("{handle}-second");
    let start = |key: &str, options: &[&str], dest: &str| {
        invoke([&["mux", "start", "--control-persist", "60s", "--mux-key", key][..], options, &[dest]].concat())
    };
    let other_start = start(&handle2, &opts2, "tester@second.example");
    let check = |key: &str, dest: &str| invoke(vec!["mux", "check", "--mux-key", key, dest]);
    let resolved = check(&handle, "tester@resolved.example:22");
    let mut different_road = opts;
    *different_road.last_mut().unwrap() = &proxy2;
    let bad = [
        invoke(vec!["mux", "exec", "-n", "--mux-key", &handle, "second.example", "greet"]),
        invoke(vec!["mux", "exec", "-n", "--mux-key", &handle2, "other@second.example", "greet"]),
        invoke(vec!["mux", "forward", "add", "-D", "1080", "--mux-key", &handle, "second.example"]),
        invoke(vec!["mux", "stop", "--mux-key", &handle2, "build.example"]),
        check(&handle, "second.example"),
        check(&handle, "BUILD.example"),
        check(&handle2, "build.example"),
        check(&handle, "other@build.example"),
        check(&handle, "build.example:2222"),
        start(&handle, &opts2, "tester@build.example"),
        start(&handle, &different_road, "tester@build.example"),
        start(&handle, &opts, "tester@second.example"),
        start(&handle, &[&["-o", "HostName=changed.example"][..], &opts].concat(), "tester@build.example"),
        start(&handle, &[&["-o", "HostKeyAlias=changed"][..], &opts].concat(), "tester@build.example"),
        start(&handle, &opts, "other@build.example"),
        start(&handle, &opts, "tester@build.example:2222"),
    ];
    let again = start(&handle, &opts, "tester@build.example");
    home.file("pin", &format!("lease {}\n", key("id_ed25519.pub").trim()));
    let rotated = start(&handle, &opts, "tester@build.example");
    let stop = invoke(vec!["mux", "stop", &handle]);
    drop(first_server); // The second command can now succeed only on the second server.
    let other_login = invoke(vec!["mux", "exec", "-n", "--mux-key", &handle2, "second.example", "greet"]);
    let other_stop = invoke(vec!["mux", "stop", &handle2]);
    assert_eq!(resolved.0, 0, "{}", resolved.2);
    assert_eq!(other_start.0, 0, "{}", other_start.2);
    assert_eq!(again.0, 0, "{}", again.2);
    for (code, out, err) in bad.into_iter().chain([rotated]) {
        assert_eq!((code, out.as_str()), (255, ""), "{err}");
        assert!(err.contains("do not match"), "{err}");
    }
    for (rc, out, err) in [first, second, other_login] {
        assert_eq!((rc, out.as_str()), (0, ssh_harness::GREETING), "{err}");
    }
    assert_eq!(other_stop.0, 0, "{}", other_stop.2);
    assert_eq!(stop.0, 0, "{}", stop.2);
}

/// A real mux with its own server and an optional switch of the pin file
/// between the creation of the binding and the first SSH packet.
struct Lease {
    home: Home,
    _server: tokio::runtime::Runtime,
    client: String,
    proxy: String,
    pin: String,
}

impl Lease {
    fn new(name: &str, rotate: bool) -> Self {
        let home = Home::new(name);
        let client = user_key(&home.0, "ed25519");
        let server_home = home.0.join("server");
        std::fs::create_dir(&server_home).unwrap();
        let host = user_key(&server_home, "ed25519");
        let entry = |key: &str| format!("lease {}", std::fs::read_to_string(format!("{key}.pub")).unwrap());
        let genuine = entry(&host);
        let initial = if rotate { entry(&client) } else { genuine.clone() };
        let path = home.file("pin", &initial);
        let pin = format!(r#"UserKnownHostsFile="{path}""#);
        let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
        let port = runtime.block_on(ssh_harness::start_on_accept(std::path::Path::new(&host), move || {
            if rotate {
                std::fs::write(path, genuine).unwrap();
            }
        }));
        let bin = env!("CARGO_BIN_EXE_podssh");
        let proxy = format!("ProxyCommand=exec:\"{bin}\" pipe stdio tcp:localhost:{port}");
        Self { home, _server: runtime, client, proxy, pin }
    }

    fn call(&self, args: &[&str]) -> (i32, String, String) {
        let mut command = Command::new(env!("CARGO_BIN_EXE_podssh"));
        command.args(args);
        run(&self.home.0, command)
    }

    fn start(&self, handle: &str) -> (i32, String, String) {
        self.start_with(handle, &[])
    }

    fn start_with(&self, handle: &str, extra: &[&str]) -> (i32, String, String) {
        let mut args = vec![
            "mux",
            "start",
            "--control-persist",
            "60s",
            "--mux-key",
            handle,
            "-F",
            "none",
            "-i",
            &self.client,
            "-o",
            "BatchMode=yes",
            "-o",
            "StrictHostKeyChecking=yes",
            "-o",
            "GlobalKnownHostsFile=none",
            "-o",
            &self.pin,
            "-o",
            "HostKeyAlias=lease",
            "-o",
            &self.proxy,
        ];
        args.extend_from_slice(extra);
        args.push("tester@build.example");
        self.call(&args)
    }
}

#[test]
fn a_keyed_start_compares_the_effective_host_authentication_policy() {
    let lease = Lease::new("policy", false);
    let key = format!("policy-{}", std::process::id());
    let rsa = "HostKeyAlgorithms=rsa-sha2-512";
    let first = lease.start(&key);
    let changes = [rsa, "HostKeyAlgorithms=ssh-ed25519", "CASignatureAlgorithms=ssh-ed25519", "RequiredRSASize=4096"];
    let repeats = changes.map(|setting| lease.start_with(&key, &["-o", setting]));
    // Adding an existing name and asking for less than the RSA floor change nothing.
    let same = lease.start_with(
        &key,
        &[
            "-o",
            "HostKeyAlgorithms=+ssh-ed25519",
            "-o",
            "CASignatureAlgorithms=+ssh-ed25519",
            "-o",
            "RequiredRSASize=512",
        ],
    );
    let warm = lease.call(&["mux", "exec", "-n", &key, "greet"]);
    let stop = lease.call(&["mux", "stop", &key]);
    // With no master, the RSA-only policy cannot authenticate this Ed25519 host.
    let fresh = lease.start_with(&key, &["-o", rsa]);
    assert_eq!((first.0, same.0, stop.0, fresh.0), (0, 0, 0, 255), "{first:?} {same:?} {stop:?} {fresh:?}");
    assert_eq!((warm.0, warm.1.as_str()), (0, ssh_harness::GREETING), "{}", warm.2);
    for (setting, (code, out, err)) in changes.into_iter().zip(repeats) {
        assert_eq!((code, out.as_str()), (255, ""), "{setting}: {err}");
        assert!(err.contains("do not match"), "{setting}: {err}");
    }
}

#[test]
fn dump_shows_only_the_selected_exec_proxy_without_running_it() {
    let home = Home::new("proxy-dump");
    let marker = home.0.join("started");
    let probe = std::env::current_exe().unwrap();
    let helper = format!(r#"exec:"{}" --exact exec_proxy::record_helper_start"#, probe.display());
    for (first, expected) in [("none", None), (&helper, Some(format!("proxycommand {helper}")))] {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_podssh"));
        cmd.args([
            "ssh",
            "-G",
            "-F",
            "none",
            "-o",
            &format!("ProxyCommand={first}"),
            "-o",
            &format!("ProxyCommand={helper}"),
            "-o",
            "StrictHostKeyChecking=yes",
            "-o",
            "UserKnownHostsFile=pin",
            "-o",
            "GlobalKnownHostsFile=none",
            "tester@build.example",
        ])
        .env("PODSSH_TEST_HELPER_MARKER", &marker);
        let (code, out, err) = run(&home.0, cmd);
        assert_eq!(code, 0, "{err}");
        assert!(!marker.exists());
        let lines: Vec<_> = out.lines().filter(|line| line.starts_with("proxycommand ")).collect();
        assert_eq!(lines, expected.as_deref().into_iter().collect::<Vec<_>>());
    }
}

#[test]
fn the_pin_of_a_keyed_start_is_the_one_that_checked_the_host() {
    let lease = Lease::new("switch", true);
    let key = format!("switch-{}", std::process::id());
    let before = std::fs::read(lease.home.0.join("pin")).unwrap();
    let first = lease.start(&key);
    let after = std::fs::read(lease.home.0.join("pin")).unwrap();
    assert_ne!(before, after, "the server must have switched the file before key exchange");
    // The switched-in pin is valid. A repeat with the old contents must
    // never confirm a live master, even if that first start succeeded.
    let genuine = lease.start(&key);
    std::fs::write(lease.home.0.join("pin"), before).unwrap();
    let old = lease.start(&key);
    let stop = lease.call(&["mux", "stop", &key]);
    assert_eq!((first.0, genuine.0, old.0, stop.0), (255, 0, 255, 0), "{first:?} {genuine:?} {old:?} {stop:?}");
    assert!(first.1.is_empty() && old.1.is_empty());
}

#[cfg(unix)]
#[test]
fn ordinary_ssh_cannot_use_a_keyed_control_socket() {
    let lease = Lease::new("attach", false);
    let key = format!("attach-{}", std::process::id());
    let (rc, path, err) = lease.start(&key);
    assert_eq!(rc, 0, "{err}");
    let path = path.trim();
    let config = lease.home.file("config", &format!(
        "Host other\n ControlPath \"{path}\"\n HostName other.example\n User other\n Port 2222\n StrictHostKeyChecking yes\n"
    ));
    let requests = [
        lease.call(&["ssh", "-F", "none", "-S", path, "other@other.example", "greet"]),
        lease.call(&["ssh", "-F", &config, "other", "greet"]),
        lease.call(&["ssh", "-F", "none", "-S", path, "-O", "check", "other"]),
        lease.call(&["ssh", "-F", &config, "-O", "check", "other"]),
        lease.call(&["ssh", "-F", &config, "-O", "forward", "-D", "1080", "other"]),
        lease.call(&["ssh", "-F", &config, "-O", "exit", "other"]),
    ];
    let warm = lease.call(&["mux", "exec", "-n", &key, "greet"]);
    let stop = lease.call(&["mux", "stop", &key]);
    for (code, out, err) in &requests {
        assert_eq!((*code, out.as_str()), (255, ""), "{requests:?}");
        assert!(err.contains("podssh mux"), "{err}");
    }
    assert_eq!((warm.0, warm.1.as_str(), stop.0), (0, ssh_harness::GREETING, 0));
}

#[cfg(windows)]
#[test]
fn bare_handles_that_differ_in_case_have_distinct_pipes() {
    let a = Lease::new("lower", false);
    let b = Lease::new("upper", true);
    let lower = format!("case-{}", std::process::id());
    let upper = lower.to_ascii_uppercase();
    let (rc, pipe, err) = a.start(&lower);
    assert_eq!(rc, 0, "{err}");
    // B's first start has the wrong pin. Its handle must still be unused.
    let wrong = [
        b.start(&upper),
        a.call(&["mux", "check", &upper]),
        a.call(&["mux", "exec", "-n", &upper, "greet"]),
        a.call(&["mux", "forward", "add", "-D", "1080", &upper]),
        a.call(&["mux", "stop", &upper]),
    ];
    let second = b.start(&upper);
    let conflict = a.start(&upper);
    let listing = b.call(&["mux", "list"]);
    let check = a.call(&["mux", "check", &lower]);
    let first = a.call(&["mux", "exec", "-n", &lower, "greet"]);
    let stop = a.call(&["mux", "stop", &lower]);
    drop(a);
    let still = b.call(&["mux", "check", &upper]);
    let gone = b.call(&["mux", "exec", "-n", &lower, "greet"]);
    let other = b.call(&["mux", "exec", "-n", &upper, "greet"]);
    let end = b.call(&["mux", "stop", &upper]);
    for (code, out, err) in wrong.into_iter().chain([conflict, gone]) {
        assert_eq!((code, out.as_str()), (255, ""), "{err}");
    }
    assert_eq!(second.0, 0, "{}", second.2);
    assert!(!pipe.eq_ignore_ascii_case(&second.1));
    for handle in [&lower, &upper] {
        assert!(listing.1.contains(&format!("{handle}\trunning\t")), "{listing:?}");
    }
    assert_eq!((check.0, stop.0, still.0, end.0), (0, 0, 0, 0));
    for (rc, out, err) in [first, other] {
        assert_eq!((rc, out.as_str()), (0, ssh_harness::GREETING), "{err}");
    }
}
