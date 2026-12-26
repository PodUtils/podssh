//! A program that is the way of a mux to the kit's sshd, and what is known of
//! each of its runs.

use std::process::Output;

use crate::kit::{ran, Kit};
use crate::live_harness;

/// A script that is the way: `before` runs first, then the bytes are copied.
/// Each run adds its pid to `pids`; the copy has the same pid.
pub fn way(k: &Kit, before: &str) -> String {
    let (dir, podssh, port) = (k.dir.display(), env!("CARGO_BIN_EXE_podssh"), k.port);
    let script = format!(
        "echo $$ >>{dir}/pids\nprintf %s \"${{PODSSH_MUX_MACHINE-none}}\" >{dir}/machine\n{before}\n\
         exec {podssh} pipe stdio tcp:127.0.0.1:{port}\n"
    );
    let path = k.dir.join("way.sh");
    std::fs::write(&path, script).unwrap();
    format!("ProxyCommand=exec:sh {}", path.display())
}

pub fn start_words(k: &Kit, way: &str, more: &[&str]) -> Vec<String> {
    let key = std::fs::read_to_string(k.dir.join("sshd_host_key.pub")).unwrap();
    std::fs::write(k.dir.join("pin"), format!("{} {key}", k.host)).unwrap();
    let mut words: Vec<String> = ["start", "-F", "none", "-i"].map(String::from).to_vec();
    words.push(k.dir.join("key").display().to_string());
    for option in [
        "BatchMode=yes".to_string(),
        "StrictHostKeyChecking=yes".into(),
        "GlobalKnownHostsFile=none".into(),
        format!("UserKnownHostsFile={}", k.dir.join("pin").display()),
        format!("HostKeyAlias={}", k.host),
        way.to_string(),
    ] {
        words.extend(["-o".to_string(), option]);
    }
    words.extend(more.iter().map(|w| w.to_string()));
    words.push(format!("{}@machine.example", live_harness::this_user()));
    words
}

/// `start` over `way`, its handle the kit's host.
pub fn start(k: &Kit, way: &str, more: &[&str]) -> Output {
    let words = start_words(k, way, &[&["--mux-key", &k.host][..], more].concat());
    ran(k.mux(&words.iter().map(String::as_str).collect::<Vec<_>>()), b"")
}

pub fn pids(k: &Kit) -> Vec<i32> {
    let text = std::fs::read_to_string(k.dir.join("pids")).unwrap_or_default();
    text.lines().map(|pid| pid.parse().unwrap()).collect()
}

pub fn lives(pid: i32) -> bool {
    // SAFETY: signal 0 asks only whether the pid is there.
    unsafe { libc::kill(pid, 0) == 0 }
}

/// The machine's row, asked for as `list` asks who serves: with no key.
pub fn row(k: &Kit) -> serde_json::Value {
    use std::io::{Read, Write};
    // A start that has just begun has neither the home nor the socket yet.
    let stream = k.home().exists().then(|| std::os::unix::net::UnixStream::connect(k.socket()));
    let Some(Ok(mut stream)) = stream else { return serde_json::Value::Null };
    let body = br#"{"schema":2,"key":null,"destination":null,"request":{"schema":1,"op":"status"}}"#;
    let mut frame = vec![1];
    frame.extend_from_slice(&(body.len() as u32).to_be_bytes());
    frame.extend_from_slice(body);
    let mut reply = Vec::new();
    if stream.write_all(&frame).and_then(|()| stream.read_to_end(&mut reply)).is_err() || reply.len() < 5 {
        return serde_json::Value::Null;
    }
    serde_json::from_slice(&reply[5..]).unwrap()
}
