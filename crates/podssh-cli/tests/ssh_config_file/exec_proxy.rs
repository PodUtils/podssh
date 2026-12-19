//! Exercise the command road through the real CLI and its local SSH server.
use std::process::Command;

use super::login::{run, server, user_key};
use super::{ssh, ssh_harness, Home};
use podssh_cli::ssh::resolve::resolve_or_refuse;

#[test]
fn only_the_command_line_can_choose_the_program_and_it_requires_a_pin() {
    let home = Home::new("exec-config");
    let config = home.file("config", "Host other\n ProxyCommand exec:unreachable\n");
    let err = resolve_or_refuse(&ssh(&["-F", &config, "other"]), &home.env()).unwrap_err();
    assert_eq!(err.code, 78);
    let err = resolve_or_refuse(&ssh(&["-F", "none", "-o", "ProxyCommand=exec:unreachable", "other"]), &home.env())
        .unwrap_err();
    assert!(err.message.contains("StrictHostKeyChecking=yes"), "{}", err.message);

    for (extra, program, why) in [
        (&["--direct"][..], "proxy", "one plain SSH destination"),
        (&["-J", "jump"], "proxy", "one plain SSH destination"),
        (&["-4"], "proxy", "one plain SSH destination"),
        (&["-S", "socket"], "proxy", if cfg!(windows) { "passes descriptors" } else { "ControlPath" }),
        (&[][..], "%n", "executable literally"),
        (&[][..], "proxy --host=%n", "whole argument"),
        (&["-o", "StrictHostKeyChecking=accept-new"], "proxy", "StrictHostKeyChecking=yes"),
        (&["-o", "UserKnownHostsFile=none"], "proxy", "UserKnownHostsFile"),
        (&["-o", "GlobalKnownHostsFile=other"], "proxy", "GlobalKnownHostsFile"),
    ] {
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
            "user@lease.dbr",
        ]);
        let err = resolve_or_refuse(&ssh(&args), &home.env()).unwrap_err();
        assert!(err.message.contains(why), "{extra:?}, {program}: {}", err.message);
    }
}

#[test]
fn a_proxy_serves_a_pinned_ssh_login_and_one_mux_for_two_aliases() {
    let home = Home::new("exec-mux");
    let handle = format!("exec-lease-{}", std::process::id());
    let (_server, port) = server(&home.0, "ed25519", None);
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
        &proxy,
    ];
    let invoke = |args: Vec<&str>| {
        let mut cmd = Command::new(bin);
        cmd.args(args);
        run(&home.0, cmd)
    };
    let via = |prefix: &[&str], tail: &[&str]| invoke([prefix, &opts, tail].concat());
    let (rc, stdout, stderr) = via(&["ssh"], &["tester@guest.dbr", "greet"]);
    assert_eq!((rc, stdout.as_str()), (0, ssh_harness::GREETING), "{stderr}");
    home.file("pin", &format!("lease {}\n", key("id_ed25519.pub").trim()));
    let (rc, stdout, stderr) = via(&["ssh"], &["tester@guest.dbr", "greet"]);
    assert!(rc != 0 && stdout.is_empty() && stderr.to_lowercase().contains("changed"), "{rc} {stdout} {stderr}");
    home.file("pin", &format!("lease {}\n", key("host_key_ed25519.pub").trim()));
    let (rc, _, err) = via(&["mux", "start", "--control-persist", "60s", "--mux-key", &handle], &["tester@guest.dbr"]);
    assert_eq!(rc, 0, "{err}");
    let first = invoke(vec!["mux", "exec", "-n", &handle, "greet"]);
    let second = invoke(vec!["mux", "exec", "-n", "--mux-key", &handle, "guest.dbr", "greet"]);
    let stop = invoke(vec!["mux", "stop", &handle]);
    for (rc, out, err) in [first, second] {
        assert_eq!((rc, out.as_str()), (0, ssh_harness::GREETING), "{err}");
    }
    assert_eq!(stop.0, 0, "{}", stop.2);
}
