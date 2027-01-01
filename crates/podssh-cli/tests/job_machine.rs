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

fn recorded_pid(path: &Path) -> u32 {
    let until = std::time::Instant::now() + std::time::Duration::from_secs(10);
    loop {
        if let Some(pid) = fs::read_to_string(path).ok().and_then(|s| s.trim().parse::<u32>().ok()) {
            return pid;
        }
        assert!(std::time::Instant::now() < until);
        std::thread::yield_now();
    }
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
    let queued = call("submit", &["--no-tmux", "--", "printf queued"]);
    assert_eq!(queued.status.code(), Some(255));
    let message = String::from_utf8(queued.stderr).unwrap();
    let (_, rest) = message.split_once("submit outcome unknown for job ").expect("keep the submitted ID");
    let queued_id = &rest[..8];
    fs::remove_file(dir.join("drop-reply")).unwrap();
    successful(call("wait", &[queued_id, "--timeout", "20s"]));
    assert_eq!(successful(call("log", &[queued_id])), b"queued");
    successful(call("stop", &[queued_id]));
    assert_eq!(json("start", &start)["replay"], true);
    assert_eq!(call("wait", &[id, "--timeout", "20s"]).status.code(), Some(7));
    let status = json("status", &[id, "--json"]);
    let job = &status["job"];
    assert_eq!(job["state"], "done");
    assert_eq!(job["exit_code"], 7);
    assert_eq!(job["stdout_bytes"], 3);
    assert_eq!(job["stderr_bytes"], 3);
    assert_eq!(job["bytes"], 6);
    let mut combined = start.to_vec();
    combined.remove(0);
    assert_eq!(call("start", &combined).status.code(), Some(255));
    assert!(job["started_s"].as_u64().unwrap() <= job["ended_s"].as_u64().unwrap());
    assert!(job["signal"].is_null());
    let listed = json("list", &["--json"]);
    assert_eq!(listed["jobs"][0]["id"], id);
    assert_eq!(listed["jobs"][0]["exit_code"], 7);
    let page = successful(call("log", &[id, "--stderr", "--since", "1", "--limit", "1"]));
    let rows: Vec<Value> = String::from_utf8(page).unwrap().lines().map(|s| serde_json::from_str(s).unwrap()).collect();
    assert_eq!(rows[0]["base64"], "eQ==");
    assert_eq!(rows.last().unwrap()["next"], 2);
    assert_eq!(json("stop", &[id, "--json"])["outcome"], "ended");
    assert_eq!(json("start", &start)["replay"], true);
    assert_eq!(fs::read(dir.join("count")).unwrap(), b"run\n");

    for (flags, expected) in [(&["--shell"][..], "2"), (&[][..], "x | wc -c")] {
        let mut args = vec!["--json", "--no-tmux"];
        args.extend_from_slice(flags);
        args.extend(["--", "echo", "x", "|", "wc", "-c"]);
        let reply = json("start", &args);
        let id = reply["id"].as_str().unwrap();
        successful(call("wait", &[id, "--timeout", "20s"]));
        let out = String::from_utf8(successful(call("log", &[id]))).unwrap();
        assert_eq!(out.trim(), expected);
        successful(call("stop", &[id]));
    }
    fs::create_dir(dir.join("job dir")).unwrap();
    let literal = [
        "--json",
        "--no-tmux",
        "--cwd",
        "job dir",
        "--env",
        "A=first",
        "--env",
        "B=second",
        "--",
        "sh",
        "-c",
        r#"printf '%s' "$A:$B:$1:$2" > result"#,
        "sh",
        "",
        "a ' $B; *\n\\n\n",
    ];
    let run = json("start", &literal);
    let run_id = run["id"].as_str().unwrap();
    successful(call("wait", &[run_id, "--timeout", "20s"]));
    let store = dir.join(".podssh/jobs");
    let folder = fs::read_dir(&store)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .find(|p| p.to_string_lossy().ends_with(run_id))
        .unwrap();
    assert!(folder.join("out").is_file());
    for file in ["stdout", "stderr", "o.pipe", "e.pipe", "out.pipe"] {
        assert!(!folder.join(file).exists());
    }
    assert_eq!(fs::read(dir.join("job dir/result")).unwrap(), b"first:second::a ' $B; *\n\\n\n");
    successful(call("stop", &[run_id]));
    let run = json("start", &["--json", "--no-tmux", "--log-max", "6", "--", "printf 1234567890"]);
    let run_id = run["id"].as_str().unwrap();
    successful(call("wait", &[run_id, "--timeout", "20s"]));
    let status = json("status", &[run_id, "--json"]);
    assert_eq!(status["job"]["lost_bytes"], 6);
    assert_eq!(successful(call("log", &[run_id])), b"7890");
    let page = successful(call("log", &[run_id, "--since", "0", "--limit", "2"]));
    let rows: Vec<Value> = String::from_utf8(page).unwrap().lines().map(|s| serde_json::from_str(s).unwrap()).collect();
    assert_eq!(rows[0]["lost_bytes"], 6);
    assert_eq!(rows[1]["at"], 6);
    assert_eq!(rows.last().unwrap()["next"], 8);
    successful(call("stop", &[run_id]));
    for (cmd, code) in [("exit 143", 143), ("kill -TERM $$", 143), ("exit 128", 128)] {
        let reply = json("start", &["--json", "--no-tmux", "--", cmd]);
        let id = reply["id"].as_str().unwrap();
        assert_eq!(call("wait", &[id, "--timeout", "20s"]).status.code(), Some(code));
        let status = json("status", &[id, "--json"]);
        let job = &status["job"];
        assert_eq!(job["status"], code);
        if code == 143 {
            assert_eq!(job["signal"], "maybe");
            assert!(job["exit_code"].is_null());
        } else {
            assert_eq!(job["exit_code"], code);
            assert!(job["signal"].is_null());
        }
        successful(call("stop", &[id]));
    }
    if cfg!(target_os = "linux") && on_path("setsid").is_some() {
        // Both ancestors exit before inspection. Only the environment links this new session.
        let cmd = "(setsid sh -c 'echo $$ > orphan; exec sleep 60' </dev/null >/dev/null 2>&1 &)";
        let reply = json("start", &["--json", "--no-tmux", "--", cmd]);
        let id = reply["id"].as_str().unwrap();
        successful(call("wait", &[id, "--timeout", "20s"]));
        let pid = recorded_pid(&dir.join("orphan"));
        let status = json("status", &[id, "--json"]);
        let activity = json("activity", &["--json"]);
        let stop = json("stop", &[id, "--json"]);
        assert_eq!(activity["activity"], "busy");
        for value in [&status["job"], &activity["jobs"][0], &stop] {
            let processes = &value["processes"];
            assert_eq!(processes["coverage"], "proc");
            assert_eq!(processes["found"][0]["pid"], pid);
            assert!(processes["found"][0]["start_ticks"].is_number());
        }
        assert_eq!(stop["processes"]["ended"][0], pid);
        if let Ok(stat) = fs::read_to_string(format!("/proc/{pid}/stat")) {
            assert!(stat.contains(") Z "));
        }

        // An orphan can keep the rotation pipe open after the direct child exits.
        let command = "(setsid sh -c 'echo $$ > pipe-writer; exec sleep 60' </dev/null &)";
        let reply = json("start", &["--json", "--no-tmux", "--log-max", "1024", "--", command]);
        let id = reply["id"].as_str().unwrap();
        let pid = recorded_pid(&dir.join("pipe-writer"));
        let stop = json("stop", &[id, "--json"]);
        assert!(stop["processes"]["ended"].as_array().unwrap().contains(&Value::from(pid)));
    }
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
