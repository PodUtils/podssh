//! Machine replies over a stock sshd. ForceCommand gives the far script a
//! private home so the test never reads or writes the login's job store.
#![cfg(unix)]
mod cleanup;
#[allow(dead_code)]
#[path = "live_harness/sshd.rs"]
mod sshd;

use serde_json::Value;
use std::fs;
use std::net::Ipv4Addr;
use std::os::unix::fs::{symlink, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn successful(out: Output) -> Vec<u8> {
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    out.stdout
}

fn on_path(name: &str) -> Option<PathBuf> {
    std::env::split_paths(&std::env::var_os("PATH")?).map(|dir| dir.join(name)).find(|p| p.is_file())
}

fn exercise(shell: &Path) {
    let dir = std::env::temp_dir().join(format!("job-machine-{:016x}", rand::random::<u64>()));
    fs::create_dir(&dir).unwrap();
    cleanup::at_test_end(&dir);
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).unwrap();
    let bin = dir.join("bin");
    fs::create_dir(&bin).unwrap();
    symlink(shell, bin.join("sh")).unwrap();
    let wrapper = dir.join("login");
    // Pass the paths as ordinary shell words even when TMPDIR contains a quote.
    let quote = |p: &Path| format!("'{}'", p.display().to_string().replace('\'', "'\\''"));
    fs::write(
        &wrapper,
        format!("export HOME={} PATH={}:$PATH\nif [ -f \"$HOME/drop-reply\" ]; then exec >/dev/null; fi\nexec sh -c \"$SSH_ORIGINAL_COMMAND\"\n", quote(&dir), quote(&bin)),
    )
    .unwrap();
    let podssh = env!("CARGO_BIN_EXE_podssh");
    let key = dir.join("id");
    successful(
        Command::new(podssh).args(["keygen", "-q", "-t", "ed25519", "-N", "", "-f"]).arg(&key).output().unwrap(),
    );
    let force = format!("ForceCommand sh {}\n", quote(&wrapper));
    let Some(server) = sshd::here(sshd::start_with(&dir, &dir.join("id.pub"), &force)) else { return };
    let user = successful(Command::new("id").arg("-un").output().unwrap());
    let host = Ipv4Addr::LOCALHOST;
    let dest = format!("{}@{host}", std::str::from_utf8(&user).unwrap().trim());
    let known = dir.join("known");
    let public = fs::read_to_string(dir.join("sshd_host_key.pub")).unwrap();
    fs::write(&known, format!("[{host}]:{} {public}", server.port)).unwrap();
    let call = |verb: &str, args: &[&str]| {
        Command::new(podssh)
            .args(["job", verb, "--direct", "-F", "none", "-p", &server.port.to_string(), "-i"])
            .arg(&key)
            .args(["-o", &format!("UserKnownHostsFile={}", known.display()), "-o", "StrictHostKeyChecking=yes", &dest])
            .args(args)
            .env_remove("HTTPS_PROXY")
            .env_remove("https_proxy")
            .env("HOME", &dir)
            .output()
            .unwrap()
    };
    let json = |verb, args: &[&str]| -> Value { serde_json::from_slice(&successful(call(verb, args))).unwrap() };
    let id = "1234abcd";
    let start =
        ["--split", "--id", id, "--json", "--no-tmux", "--", "echo run >> count; printf abc; printf xyz >&2; exit 7"];
    // Drop the answer after the far shell receives the request.
    fs::write(dir.join("drop-reply"), []).unwrap();
    let unknown = call("start", &start);
    assert_eq!(unknown.status.code(), Some(255));
    let reply: Value = serde_json::from_slice(&unknown.stdout).unwrap();
    assert_eq!(reply["reason"], "unknown");
    assert_eq!(reply["id"], id);
    fs::remove_file(dir.join("drop-reply")).unwrap();
    assert_eq!(json("start", &start)["replay"], true);
    assert_eq!(call("wait", &[id, "--timeout", "20s"]).status.code(), Some(7));
    let status = json("status", &[id, "--json"]);
    let job = &status["job"];
    assert_eq!(job["state"], "done");
    assert_eq!(job["exit_code"], 7);
    assert_eq!(job["stdout_bytes"], 3);
    assert_eq!(job["stderr_bytes"], 3);
    assert_eq!(job["bytes"], 6);
    assert!(job["ended_s"].is_number());
    assert_eq!(json("list", &["--json"])["jobs"][0], *job);
    let page = successful(call("log", &[id, "--stderr", "--since", "1", "--limit", "1"]));
    let rows: Vec<Value> = String::from_utf8(page).unwrap().lines().map(|s| serde_json::from_str(s).unwrap()).collect();
    assert_eq!(rows[0]["base64"], "eQ==");
    assert_eq!(rows.last().unwrap()["next"], 2);
    assert_eq!(json("stop", &[id, "--json"])["outcome"], "ended");
    assert_eq!(json("start", &start)["replay"], true);
    assert_eq!(fs::read(dir.join("count")).unwrap(), b"run\n");
}

#[test]
fn job_machine_on_the_available_shells() {
    let shells: Vec<_> = ["dash", "bash", "busybox"].iter().filter_map(|name| on_path(name)).collect();
    if shells.is_empty() {
        exercise(&on_path("sh").unwrap());
    }
    for shell in shells {
        exercise(&shell);
    }
}
