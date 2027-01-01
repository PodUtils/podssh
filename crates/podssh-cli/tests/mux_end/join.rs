//! Admission at the boundaries between a start, a lock and a drain.
use super::{exec, mux_home_kit, ran, runtime, wait, writes, Heard, Instant, Lab, Line, SeqCst, Who, LIMIT};
use std::process::{Command, Stdio};
use std::time::Duration;

#[test]
fn check_json_keeps_the_machine_and_its_lock_reason() {
    let Some(lab) = Lab::new(1) else { return };
    let file = lab.dir.join("lock");
    lab.add("guarded", &["--lock-file", file.to_str().unwrap()]);
    lab.start();
    std::fs::write(&file, "maintenance\nprivate second line").unwrap();
    let (code, reply) = lab.ask(&["check", "guarded"]);
    assert_eq!(code, 77, "{reply}");
    assert_eq!(reply["ok"], false);
    assert_eq!(reply["kind"], "refused");
    assert_eq!(reply["reason_code"], "locked");
    assert_eq!(reply["lock_reason"], "maintenance");
    assert_eq!(reply["locked"], true);
    assert_eq!(reply["connected"], true);
    assert_eq!(reply["state"], "up");
    assert!(reply["pid"].is_u64() && reply["place"].is_string());
}

#[test]
fn a_lock_during_drain_keeps_the_admitted_command() {
    let Some(lab) = Lab::new(1) else { return };
    let rt = runtime();
    let lock = lab.dir.join("lock");
    lab.add("guarded", &["--lock-file", lock.to_str().unwrap()]);
    lab.start();
    let done = lab.dir.join("done");
    let command = writes(&lab, "first", &format!("while [ ! -f {} ]; do sleep 0.1; done", done.display()));
    let first = rt.spawn(exec(lab.home.clone(), "guarded", "first".into(), command));
    wait("the first command began", LIMIT, || (!ran(&lab).is_empty()).then_some(()));
    // Refusal before the drain must leave no receipt for the drain to report.
    std::fs::write(&lock, "busy").unwrap();
    let next = rt.block_on(exec(lab.home.clone(), "guarded", "second".into(), writes(&lab, "second", "true")));
    assert_eq!(next, Heard::NotSent(77, "locked".into()));
    std::fs::remove_file(&lock).unwrap();
    let drain = lab.command(&["stop", "guarded", "--drain", "4"]).spawn().unwrap();
    wait("the drain closed admission", LIMIT, || lab.log().contains("guarded: takes nothing any more").then_some(()));
    std::fs::write(&lock, "busy again").unwrap();
    let (code, reply) = mux_home_kit::read(&drain.wait_with_output().unwrap());
    std::fs::write(done, "").unwrap();
    assert_eq!(code, 79, "{reply}");
    assert_eq!(reply["unnamed"], 0);
    assert_eq!(super::named(&reply), vec!["first"]);
    assert_eq!(ran(&lab), vec!["first"]);
    assert_eq!(rt.block_on(first).unwrap(), Heard::Unknown);
}

#[test]
fn drain_during_stock_ssh_start_refuses_the_waiting_command() {
    let Some(lab) = Lab::new(1) else { return };
    let rt = runtime();
    let (line, _) = Line::of(&lab, "m1", &rt);
    line.held.store(true, SeqCst);
    let block = lab.typed(&["ssh-config", "m1", "box"], b"");
    assert!(block.status.success());
    let config = lab.dir.join("ssh_config");
    std::fs::write(&config, block.stdout).unwrap();
    let mut child = Command::new("ssh")
        .arg("-F")
        .arg(config)
        .arg("box")
        .arg(writes(&lab, "stock", "true"))
        .env("HOME", &lab.dir)
        .env_remove("SSH_AUTH_SOCK")
        .stdin(Stdio::null())
        .spawn()
        .unwrap();
    wait("stock ssh is waiting for its upstream session", LIMIT, || {
        (lab.machine("m1")["sessions_waiting"] == 1).then_some(())
    });
    let reply = lab.good(&["stop", "m1", "--drain", "5"]);
    line.held.store(false, SeqCst);
    assert_eq!(reply["remaining"], serde_json::json!([]));
    assert_eq!(reply["unnamed"], 0);
    let end = wait("ssh receives its refusal", LIMIT, || child.try_wait().unwrap());
    assert_eq!(end.code(), Some(255));
    assert!(ran(&lab).is_empty());
}

#[test]
fn removing_a_machine_waiting_for_its_line_names_the_uncertain_command() {
    let Some(lab) = Lab::new(1) else { return };
    let rt = runtime();
    let (line, _) = Line::of(&lab, "m1", &rt);
    lab.start();
    let run = rt.spawn(exec(lab.home.clone(), "m1", "once".into(), writes(&lab, "once", "sleep 25")));
    wait("the server started the command", LIMIT, || (!ran(&lab).is_empty()).then_some(()));
    line.held.store(true, SeqCst);
    wait("the mux saw silence", Duration::from_secs(20), || (lab.machine("m1")["state"] == "silent").then_some(()));
    let (code, reply) = lab.ask(&["remove", "m1", "--drain", "0"]);
    line.held.store(false, SeqCst);
    assert_eq!(code, 79, "{reply}");
    assert_eq!(reply["remaining"][0]["state"], "unknown");
    assert_eq!(super::named(&reply), vec!["once"]);
    assert_eq!(rt.block_on(run).unwrap(), Heard::Unknown);
    assert_eq!(ran(&lab), vec!["once"]);
}

#[test]
fn an_expired_request_cannot_use_a_ready_session() {
    use podssh_cli::mux::frame::Kind;
    use podssh_cli::mux::home::{client, wire};

    let Some(lab) = Lab::new(1) else { return };
    lab.start();
    assert!(lab.typed(&["exec", "-n", "m1", "true"], b"").status.success());
    let answer = runtime().block_on(async {
        let mut talk = client::reach(&lab.home, "m1", LIMIT).await.unwrap();
        let command = writes(&lab, "expired", "true");
        let ask = wire::request("exec", serde_json::json!({"command": command, "within": 0}));
        tokio::time::timeout(LIMIT, async {
            talk.send(Kind::Request, &ask).await.unwrap();
            talk.next(Kind::Reply).await.unwrap().unwrap()
        })
        .await
        .unwrap()
    });
    assert_eq!(answer["code"], 75, "{answer}");
    assert!(ran(&lab).is_empty());
}

#[test]
fn a_drain_remembers_a_command_after_its_owner_dies() {
    let Some(lab) = Lab::new(1) else { return };
    lab.start();
    let rt = runtime();
    let done = lab.dir.join("finish");
    let work = writes(
        &lab,
        "counted",
        &format!("while [ -d {} ] && [ ! -f {} ]; do sleep 0.1; done", lab.dir.display(), done.display()),
    );
    let job = rt.spawn(exec(lab.home.clone(), "m1", "counted".into(), work));
    wait("the command has started", LIMIT, || (!ran(&lab).is_empty()).then_some(()));
    let owner = lab.pid(Who::All);
    lab.kill(owner);
    let result = rt.block_on(job).unwrap();
    lab.all_up();
    let (code, report) = lab.ask(&["stop", "m1", "--drain", "0"]);
    std::fs::write(done, "").unwrap();
    assert_eq!(result, Heard::Unknown);
    assert_eq!(code, 79, "{report}");
    assert!(super::named(&report).iter().any(|id| id == "counted"), "{report}");
}

#[test]
fn an_unwritable_command_record_refuses_only_its_machine() {
    let Some(lab) = Lab::new(2) else { return };
    let records = lab.home.off("m1").with_extension("pending");
    std::fs::write(&records, "").unwrap();
    lab.start();
    let file = lab.dir.join("result");
    let run =
        lab.typed(&["exec", "-n", "--result", file.to_str().unwrap(), "m1", &writes(&lab, "blocked", "true")], b"");
    let result: serde_json::Value = serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
    assert_eq!(run.status.code(), Some(75), "{result}");
    assert_eq!(result["sent"], false);
    assert_eq!(result["reason_code"], "command_record");
    assert!(ran(&lab).is_empty());
    assert!(lab.typed(&["exec", "-n", "m2", "true"], b"").status.success());
}

#[test]
fn a_slow_config_during_recovery_leaves_other_machines_running() {
    use std::io::ErrorKind;
    use std::os::unix::fs::OpenOptionsExt;

    let Some(lab) = Lab::new(2) else { return };
    let rt = runtime();
    let (road, addr) = Line::of(&lab, "m2", &rt);
    let config = lab.dir.join("config-to-read");
    std::fs::write(&config, "").unwrap();
    let mut words = lab.words(addr);
    let option = words.iter().position(|word| word == "-F").unwrap();
    words[option + 1] = config.to_str().unwrap().into();
    lab.put(&["change", "m2"], &words);
    lab.start();

    std::fs::remove_file(&config).unwrap();
    assert!(Command::new("mkfifo").arg(&config).status().unwrap().success());
    std::fs::write(&lab.panic, "m2").unwrap();
    road.cut.store(true, SeqCst);
    let writer = wait("the recovering machine is reading its config", LIMIT, || {
        match std::fs::OpenOptions::new().write(true).custom_flags(libc::O_NONBLOCK).open(&config) {
            Ok(file) => Some(file),
            Err(e) if e.raw_os_error() == Some(libc::ENXIO) || e.kind() == ErrorKind::Interrupted => None,
            Err(e) => panic!("{e}"),
        }
    });
    let other = lab.typed(&["exec", "-n", "--wait", "3", "m1", "true"], b"");
    road.cut.store(false, SeqCst);
    std::fs::remove_file(&config).unwrap();
    std::fs::write(&config, "").unwrap();
    drop(writer);
    assert!(other.status.success(), "a config read stopped the other machine");
}

/// `check --json`, and `stop --wait` on a process that stands still.
#[test]
fn a_program_can_check_and_can_bound_a_stop() {
    let Some(lab) = Lab::new(1) else { return };
    assert_eq!(lab.ask(&["check", "m1"]).0, 69, "a question starts nothing");
    lab.start();
    let value = lab.good(&["check", "m1"]);
    assert_eq!((&value["schema"], &value["state"], &value["name"]), (&1.into(), &"up".into(), &"m1".into()), "{value}");
    assert!(value["pid"].is_u64() && value["place"].is_string(), "{value}");
    let (code, value) = lab.ask(&["check", "none"]);
    assert_eq!((code, &value["ok"], &value["reason_code"]), (78, &false.into(), &"no_such_machine".into()), "{value}");
    // Signal delivery is asynchronous. Start the clock only once the
    // process has stopped, so a prompt answer cannot win that race.
    let freeze = |pid| {
        mux_home_kit::signal(pid, libc::SIGSTOP);
        wait("process stopped", LIMIT, || {
            let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
            (pod_core::proc_stat::after_name(&stat)?.first() == Some(&"T")).then_some(())
        });
    };
    let pid = lab.pid(Who::All);
    freeze(pid);
    let began = Instant::now();
    let (code, value) = lab.ask(&["stop", "--wait", "2", "m1"]);
    let took = began.elapsed();
    mux_home_kit::signal(pid, libc::SIGCONT);
    assert_eq!((code, &value["reason_code"]), (75, &"busy_elsewhere".into()), "{value}");
    assert!(took >= Duration::from_secs(2) && took < Duration::from_secs(6), "{took:?}");
    assert_eq!(lab.ask(&["stop", "--wait", "5", "m1"]).0, 79, "the earlier drain was unconfirmed");
    lab.add("other", &[]);
    lab.good(&["start", "--all", "--processes", "each", "--wait", "20"]);
    let other = lab.pid(Who::Machine("other"));
    freeze(other);
    let result = lab.ask(&["stop", "--wait", "2", "m1"]);
    mux_home_kit::signal(other, libc::SIGCONT);
    assert_eq!(result.0, 0, "a stopped sibling held up this stop: {}", result.1);
}

/// The config goes bad while a fault of the program starts the machine again:
/// each command hears why at once, and the next change brings it back.
#[test]
fn a_machine_whose_words_went_bad_says_so_and_comes_back() {
    let Some(lab) = Lab::new(1) else { return };
    let rt = runtime();
    let (road, addr) = Line::of(&lab, "m1", &rt);
    let config = lab.dir.join("config-to-read");
    std::fs::write(&config, "").unwrap();
    let mut words = lab.words(addr);
    let option = words.iter().position(|word| word == "-F").unwrap();
    words[option + 1] = config.to_str().unwrap().into();
    lab.put(&["change", "m1"], &words);
    lab.start();
    std::fs::remove_file(&config).unwrap();
    std::fs::write(&lab.panic, "m1").unwrap();
    road.cut.store(true, SeqCst);
    wait("the words are refused", LIMIT, || lab.log().contains("m1: refused").then_some(()));
    road.cut.store(false, SeqCst);
    let run = lab.typed(&["exec", "-n", "--wait", "10", "m1", &writes(&lab, "bad", "true")], b"");
    let said = String::from_utf8_lossy(&run.stderr).into_owned();
    assert!(run.status.code() == Some(78) && said.contains("config-to-read"), "{:?} {said}", run.status);
    std::fs::write(&config, "").unwrap();
    lab.good(&["change", "m1", "--ahead", "1"]);
    lab.all_up();
    assert!(lab.typed(&["exec", "-n", "m1", &writes(&lab, "good", "true")], b"").status.success());
    assert_eq!(ran(&lab), ["good"]);
}
