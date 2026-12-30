//! `--no-start` of `mux exec` and `mux connect`: a home that was stopped or
//! killed stays down, and a command that waited for a process that ended is
//! not sent by the next one. Processes against OpenSSH's sshd; where a host has
//! none each test says so and passes.
#![cfg(target_os = "linux")]

mod mux_home_kit;

use std::process::{Command, Output, Stdio};
use std::time::Duration;

use mux_home_kit::{children, wait, Lab};
use podssh_cli::mux::home::place::Who;
use serde_json::Value;

const SOON: Duration = Duration::from_secs(20);

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// `exec MORE m1 COMMAND` with a result file, not waited for.
fn exec(lab: &Lab, result: &str, more: &[&str], command: &str) -> Command {
    let mut cmd = Command::new(mux_home_kit::program());
    cmd.args(["mux", "exec", "-n", "--home"]).arg(&lab.home.dir).arg("--result").arg(lab.dir.join(result));
    cmd.args(more).args(["m1", command]).env("HOME", &lab.dir).env_remove("PODSSH_LISTEN");
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    cmd
}

fn result(lab: &Lab, name: &str) -> Value {
    serde_json::from_slice(&std::fs::read(lab.dir.join(name)).unwrap()).unwrap()
}

/// 69, and the result says that nothing was sent.
fn is_refused(lab: &Lab, name: &str, out: &Output) {
    let got = result(lab, name);
    assert_eq!(out.status.code(), Some(69), "{got} {}", text(&out.stderr));
    assert_eq!((&got["sent"], &got["reason_code"]), (&false.into(), &"not_running".into()), "{got}");
}

/// Stock `ssh` with the block that `ssh-config MORE m1` writes.
fn stock(lab: &Lab, more: &[&str], command: &str) -> Output {
    let out = lab.typed(&[&["ssh-config"][..], more, &["m1"]].concat(), b"");
    assert!(out.status.success(), "{}", text(&out.stderr));
    let config = lab.dir.join("stock");
    std::fs::write(&config, &out.stdout).unwrap();
    let mut ssh = Command::new("ssh");
    ssh.arg("-F").arg(&config).args(["m1", command]).env("HOME", &lab.dir).env_remove("PODSSH_MUX_HOME");
    ssh.stdin(Stdio::null()).output().unwrap()
}

/// The guard and the process of the machines, killed in this order: the
/// process would start a new guard.
fn kill_all(lab: &Lab) {
    let pids = [lab.pid(Who::Guard), lab.pid(Who::All)];
    pids.iter().for_each(|pid| lab.kill(*pid));
    wait("both are gone", SOON, || lab.processes().is_empty().then_some(()));
}

#[test]
fn a_home_that_ended_stays_down() {
    let Some(lab) = Lab::new(1) else { return };
    lab.start();
    let ran = lab.dir.join("ran");
    let touch = format!("touch {}", ran.display());
    let good = exec(&lab, "r", &["--no-start"], "echo up").output().unwrap();
    assert_eq!((good.status.code(), text(&good.stdout)), (Some(0), "up\n".into()), "{}", text(&good.stderr));
    let stays_down = |why: &str| {
        let out = exec(&lab, "r", &["--no-start"], &touch).output().unwrap();
        is_refused(&lab, "r", &out);
        assert!(text(&out.stderr).contains("podssh mux start"), "{}", text(&out.stderr));
        let out = stock(&lab, &["--no-start"], &touch);
        assert!(out.status.code() == Some(255) && text(&out.stderr).contains(why), "{}", text(&out.stderr));
        assert!(lab.processes().is_empty() && !ran.exists(), "{why}");
    };
    kill_all(&lab);
    stays_down("--no-start starts none");
    // With no such flag the next client starts it, as before.
    let out = exec(&lab, "r", &[], "echo back").output().unwrap();
    assert_eq!((out.status.code(), text(&out.stdout)), (Some(0), "back\n".into()), "{}", text(&out.stderr));
    lab.good(&["stop", "--all"]);
    stays_down("was stopped");
}

/// Commands wait for a machine that is away, and the process that they wait at
/// is killed. The guard starts it again, and only the command that may go to
/// another process runs.
#[test]
fn a_command_that_waited_ends_with_its_process() {
    let Some(lab) = Lab::new(1) else { return };
    let shut = lab.dir.join("shut");
    let (podssh, port) = (mux_home_kit::program(), lab.port());
    let way = format!(
        "while [ -e {} ]; do sleep 0.05; done\nexec {podssh} pipe stdio tcp:127.0.0.1:{port}\n",
        shut.display()
    );
    lab.put(&["change", "m1"], &lab.program_way("way.sh", &way));
    lab.start();
    std::fs::write(&shut, "").unwrap();
    for login in lab.logins() {
        children(login).into_iter().chain([login]).for_each(|pid| lab.kill(pid));
    }
    wait("the loss is seen", SOON, || (lab.machine("m1")["connected"] == false).then_some(()));
    let begin = |n: usize, more: &[&str]| {
        let command = format!("touch {}/ran-{n}", lab.dir.display());
        exec(&lab, &format!("r{n}"), more, &command).spawn().unwrap()
    };
    let mut all: Vec<_> = (1..20).map(|n| begin(n, &["--no-start"])).collect();
    all.insert(0, begin(0, &[]));
    wait("all wait", SOON, || (lab.machine("m1")["sessions_waiting"] == 20).then_some(()));
    lab.kill(lab.pid(Who::All));
    std::fs::remove_file(&shut).unwrap();
    for (n, child) in all.into_iter().enumerate() {
        let out = child.wait_with_output().unwrap();
        match n {
            0 => assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr)),
            _ => is_refused(&lab, &format!("r{n}"), &out),
        }
        assert_eq!(lab.dir.join(format!("ran-{n}")).exists(), n == 0, "{n}");
    }
    // The home runs, so a new one goes to the process that the guard started.
    let out = exec(&lab, "r", &["--no-start"], "echo new").output().unwrap();
    assert_eq!((out.status.code(), text(&out.stdout)), (Some(0), "new\n".into()), "{}", text(&out.stderr));
}
