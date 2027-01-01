//! `podssh job` (T-193) against the test's SSH server, whose commands run
//! in sh as on a POSIX host (`job_harness`), so that the far script of the
//! binary runs as it runs there. With tmux: two jobs start, the list shows
//! both running, a stop of one ends its tmux session and leaves the other
//! running (the planted defect, a stop of each session named podssh-job-,
//! ends both), and the log gives a job's output after its end, with its
//! status in the list. With no tmux on PATH: start exits 255, names tmux,
//! and starts nothing; with a stand-in apt-get there, start and --persist
//! name the command that installs it (T-481). With --no-tmux, with no tmux
//! on PATH (T-481): two jobs run under nohup, a stop of one ends it and
//! leaves the other, a job's status stays, a PID file that names another
//! process never gets it signalled (the planted defect, a stop by the PID
//! of the file, kills it), and with no setsid a stop ends the command and
//! the server lives. `log --follow` (T-485): ticks once each as they come,
//! then the status, on one connection; a quiet job across three calls with
//! no byte lost or twice (the planted defect, each call from offset 0,
//! gives a byte twice); `--from-end`, `--timeout`, `--jsonl`, and a lost
//! job. `job events` (T-1170, T-1171): the states of a job as JSON lines in
//! order with the job's exit code; with `--status-protocol` a job that wrote
//! OSC 7501 `state=blocked` is `blocked`, and a stand-in webhook gets the
//! event (`--notify-url`), while without the flag no byte is read as a status.
//! With no tmux on this host, the test of tmux says so and passes.
#![cfg(unix)]

mod cleanup;
#[path = "job_harness/heartbeat.rs"]
mod heartbeat;
mod job_harness;
mod ssh_harness;

use std::os::unix::fs::PermissionsExt;
use std::time::{Duration, Instant};

use job_harness::{alive, bin_of, on_path, scratch, Far};

/// The tools of the far script with no tmux, and setsid where this host
/// has it.
fn plain_tools(setsid: bool) -> Vec<&'static str> {
    let mut tools = vec!["sh", "mkdir", "cat", "mv", "rm", "sleep", "nohup"];
    if setsid && on_path("setsid").is_some() {
        tools.push("setsid");
    }
    tools
}

/// A far host with no tmux, for `log --follow` (T-485): the tools of the
/// jobs with no tmux, and tail and wc.
fn follow_far(name: &str) -> Far {
    let mut tools = plain_tools(true);
    tools.extend(["tail", "wc"]);
    let bin = bin_of(&format!("{name}-bin"), &tools, &[]);
    Far::new(name, bin.display().to_string(), None)
}

/// A far host for `job events` with `--status-protocol`: the tools of the
/// jobs with no tmux, tail, tr and wc.
fn events_far(name: &str) -> Far {
    let mut tools = plain_tools(true);
    tools.extend(["tail", "tr", "wc"]);
    let bin = bin_of(&format!("{name}-bin"), &tools, &[]);
    Far::new(name, bin.display().to_string(), None)
}

/// Each line of `lines` as a JSON object.
fn objects(lines: &[(Instant, String)]) -> Vec<serde_json::Value> {
    lines.iter().map(|(_, l)| serde_json::from_str(l).unwrap_or_else(|e| panic!("{l}: {e}"))).collect()
}

/// The text of each line that a run printed.
fn texts(lines: &[(Instant, String)]) -> Vec<&str> {
    lines.iter().map(|(_, line)| line.as_str()).collect()
}

/// Whether the process `pid` ends within 20 s.
fn ends(pid: i32) -> bool {
    let until = Instant::now() + Duration::from_secs(20);
    while alive(pid) {
        if Instant::now() >= until {
            return false;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    true
}

/// `podssh job start --no-tmux HOST -- COMMAND`: the ID that it printed.
fn start_plain(far: &Far, command: &str) -> String {
    let (code, out, err) = far.job("start", &["--no-tmux", "--", command]);
    assert_eq!(code, 0, "{err}");
    let id = out.trim().to_string();
    assert!(id.len() == 8 && id.bytes().all(|b| b.is_ascii_hexdigit()), "{out}");
    id
}

#[test]
fn two_jobs_run_and_a_stop_of_one_leaves_the_other() {
    let Some(far) = Far::with_tmux("two") else { return };
    let (a, b) = (far.start("sleep 300"), far.start("sleep 300"));
    let (code, list, err) = far.job("list", &[]);
    assert_eq!(code, 0, "{err}");
    for id in [&a, &b] {
        let running = |l: &str| l.starts_with(id.as_str()) && l.contains("running") && l.ends_with("sleep 300");
        assert!(list.lines().any(running), "{id}: {list}");
    }
    assert!(far.has_session(&format!("podssh-job-{a}")));
    let (code, _, err) = far.job("stop", &[a.as_str()]);
    assert_eq!(code, 0, "{err}");
    assert!(err.contains("stopped"), "{err}");
    assert!(!far.has_session(&format!("podssh-job-{a}")), "the stopped job's session is gone");
    let (_, list, _) = far.job("list", &[]);
    assert!(!list.contains(&a), "{list}");
    // The planted defect ends each session named podssh-job-: the other job
    // would be lost here.
    assert!(list.lines().any(|l| l.starts_with(b.as_str()) && l.contains("running")), "{list}");
    assert!(far.has_session(&format!("podssh-job-{b}")));
    // A job that prints and ends: its output and its status stay.
    let c = far.start("printf 'J\\n'; exit 5");
    let line = far.line_of(&c, Duration::from_secs(20), |l| l.contains("done")).expect("the job is listed");
    assert!(line.contains("done") && line.contains("  5  "), "{line}");
    let (code, out, err) = far.job("log", &[c.as_str()]);
    assert_eq!((code, out.as_str()), (0, "J\n"), "{err}");
    for id in [&b, &c] {
        assert_eq!(far.job("stop", &[id.as_str()]).0, 0);
    }
    let (_, list, _) = far.job("list", &[]);
    assert_eq!(list, "", "each job is removed");
}

#[test]
fn with_no_tmux_start_exits_255_names_tmux_and_starts_nothing() {
    // A PATH of the tools that the far script needs, sleep among them
    // (T-481), and no tmux.
    let bin = scratch("no-tmux-bin");
    for tool in ["sh", "mkdir", "cat", "mv", "rm", "sleep"] {
        let found = on_path(tool).unwrap_or_else(|| panic!("{tool} is on no PATH of this host"));
        std::os::unix::fs::symlink(found, bin.join(tool)).unwrap();
    }
    let far = Far::new("no-tmux", bin.display().to_string(), None);
    let (code, out, err) = far.job("start", &["--", "sleep", "300"]);
    assert_eq!(code, 255, "{err}");
    assert!(out.is_empty(), "{out}");
    assert!(err.contains("has no tmux on PATH") && err.contains("starts none"), "{err}");
    let jobs = far.home.join(".podssh/jobs");
    let names: Vec<String> =
        std::fs::read_dir(&jobs).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    assert_eq!(names, ["v2.jobs.sh"], "no job was made");
    // An older client installs its dispatcher here. Its waiting runners still need it.
    let legacy = jobs.join("jobs.sh");
    std::fs::write(&legacy, b"legacy").unwrap();
    let mode = std::fs::metadata(&jobs).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o700, "the jobs' directory is the user's alone");
    let (code, out, err) = far.job("list", &[]);
    assert_eq!((code, out.as_str()), (0, ""), "{err}");
    assert_eq!(std::fs::read(legacy).unwrap(), b"legacy");
    let (code, _, err) = far.job("log", &["00000000"]);
    assert_eq!(code, 255, "{err}");
    assert!(err.contains("has no job 00000000"), "{err}");
}

/// T-481: the far host has no tmux and a package manager, a stand-in that
/// nothing runs; the refusals of `job start` and of `ssh --persist` name
/// the command that installs tmux, and `job` names --no-tmux. Whether sudo
/// comes first or "(as root)" after depends on the user that runs the test.
#[test]
fn with_no_tmux_and_apt_get_start_and_persist_name_the_command_that_installs_it() {
    let bin = bin_of("hint-bin", &["sh", "mkdir", "cat", "mv", "rm", "sleep"], &["apt-get"]);
    let far = Far::new("hint", bin.display().to_string(), None);
    let (code, out, err) = far.job("start", &["--", "sleep", "300"]);
    assert_eq!(code, 255, "{err}");
    assert!(out.is_empty(), "{out}");
    assert!(err.contains("has no tmux on PATH") && err.contains("apt-get install -y tmux"), "{err}");
    assert!(err.contains("--no-tmux runs the job without it"), "{err}");
    let host = far.host();
    let (code, _, err) = far.podssh("ssh", &["--persist", "-o", "BatchMode=yes", host.as_str()]);
    assert_eq!(code, 255, "{err}");
    assert!(err.contains("the server has no tmux on PATH; --persist needs it; to install it"), "{err}");
    assert!(err.contains("apt-get install -y tmux"), "{err}");
}

/// T-481: with --no-tmux and no tmux on PATH, two jobs run; a stop of one
/// ends its command and leaves the other; a job that ends keeps its
/// status and its output.
#[test]
fn with_no_tmux_two_jobs_run_and_a_stop_of_one_leaves_the_other() {
    let bin = bin_of("plain-bin", &plain_tools(true), &[]);
    let far = Far::new("plain", bin.display().to_string(), None);
    let a = start_plain(&far, "echo $$ > a.pid; exec sleep 300");
    let b = start_plain(&far, "echo $$ > b.pid; exec sleep 300");
    let (apid, bpid) = (far.pid_in("a.pid"), far.pid_in("b.pid"));
    let (code, list, err) = far.job("list", &[]);
    assert_eq!(code, 0, "{err}");
    for id in [&a, &b] {
        assert!(list.lines().any(|l| l.starts_with(id.as_str()) && l.contains("running")), "{id}: {list}");
    }
    let (code, _, err) = far.job("stop", &[a.as_str()]);
    assert_eq!(code, 0, "{err}");
    assert!(err.contains("stopped"), "{err}");
    assert!(ends(apid), "the stopped job's command ends");
    assert!(alive(bpid), "the other job's command runs on");
    let (_, list, _) = far.job("list", &[]);
    assert!(!list.contains(&a) && list.lines().any(|l| l.starts_with(b.as_str()) && l.contains("running")), "{list}");
    let c = start_plain(&far, "printf 'J\\n'; exit 5");
    let line = far.line_of(&c, Duration::from_secs(20), |l| l.contains("done")).expect("the job is listed");
    assert!(line.contains("done") && line.contains("  5  "), "{line}");
    let (code, out, err) = far.job("log", &[c.as_str()]);
    assert_eq!((code, out.as_str()), (0, "J\n"), "{err}");
    for id in [&b, &c] {
        assert_eq!(far.job("stop", &[id.as_str()]).0, 0);
    }
    assert!(ends(bpid));
    assert_eq!(far.job("list", &[]).1, "", "each job is removed");
}

/// T-481: a PID file that names another process, a `sleep` of the test's:
/// the stop never signals it, as only the runner signals, and only its own
/// child. The planted defect, a stop that sends TERM to the PID of the
/// file, ends the test's sleep.
#[test]
fn a_pid_file_that_names_another_process_never_gets_it_signalled() {
    let bin = bin_of("pidfile-bin", &plain_tools(true), &[]);
    let far = Far::new("pidfile", bin.display().to_string(), None);
    let id = start_plain(&far, "echo $$ > x.pid; exec sleep 300");
    let xpid = far.pid_in("x.pid");
    let mut other = std::process::Command::new("sleep").arg("300").spawn().expect("a sleep of the test's");
    let dir = far.job_dir(&id).expect("the job's directory");
    // The runner wrote its own PID; the test's process takes its place.
    std::fs::write(dir.join("pid"), format!("{}\n", other.id())).unwrap();
    let _ = std::fs::remove_file(dir.join("pid.start"));
    let (code, _, err) = far.job("stop", &[id.as_str()]);
    let lives = other.try_wait().unwrap().is_none();
    let _ = other.kill();
    let _ = other.wait();
    assert_eq!(code, 0, "{err}");
    assert!(lives, "the process that the PID file named was signalled: {err}");
    assert!(ends(xpid), "the job's own command ends, by its runner");
}

/// T-481: with no setsid on PATH, the runner leads no group of its own, so
/// TERM goes to the command alone: the command ends, and the test's server,
/// in whose process group the runner is, lives and answers.
#[test]
fn with_no_setsid_a_stop_ends_the_command_and_the_server_lives() {
    let bin = bin_of("nosetsid-bin", &plain_tools(false), &[]);
    let far = Far::new("nosetsid", bin.display().to_string(), None);
    let id = start_plain(&far, "echo $$ > s.pid; exec sleep 300");
    let spid = far.pid_in("s.pid");
    let (code, _, err) = far.job("stop", &[id.as_str()]);
    assert_eq!(code, 0, "{err}");
    assert!(ends(spid), "the command ends");
    let (code, list, err) = far.job("list", &[]);
    assert_eq!((code, list.as_str()), (0, ""), "the server answers: {err}");
}

/// T-485: a job that prints `tick N` each second for 5 s and exits 3:
/// `log --follow` prints each tick once, in order, each within 2 s of its
/// write (and 1 s more for the login), and exits 3, over one connection.
#[test]
fn log_follow_gives_each_tick_once_as_it_comes_then_the_status() {
    let far = follow_far("ticks");
    let began = Instant::now();
    let id = start_plain(&far, "for i in 1 2 3 4 5; do echo tick $i; sleep 1; done; exit 3");
    let before = far.connections();
    let (code, lines, err) = far.job_lines("log", &[id.as_str(), "--follow"], Duration::from_secs(60));
    assert_eq!(code, 3, "{err}");
    assert_eq!(texts(&lines), ["tick 1", "tick 2", "tick 3", "tick 4", "tick 5"], "{err}");
    assert_eq!(far.connections(), before + 1, "one connection: {err}");
    // Tick N is written N - 1 s after the job's start, which comes after
    // `began`.
    for (n, (at, line)) in lines.iter().enumerate() {
        let after = at.duration_since(began);
        assert!(after <= Duration::from_secs(n as u64 + 3), "{line} came {after:?} after the start");
    }
}

/// T-485: a job quiet for 45 s, then printing, is followed across three
/// calls of 20 s at most, with no byte lost or twice; `-v` says each call.
/// The planted defect, each call from the offset 0, gives A again.
#[test]
fn log_follow_goes_on_across_calls_with_no_byte_lost_or_twice() {
    let far = follow_far("quiet");
    let id = start_plain(&far, "echo A; sleep 45; echo B");
    let before = far.connections();
    let (code, lines, err) = far.job_lines("log", &[id.as_str(), "--follow", "-v"], Duration::from_secs(120));
    // What the far end held at the end, for a failure to name its side
    // (T-603: the macOS runner once saw A alone, and an exit of 0).
    let held = far.job_dir(&id).map_or_else(String::new, |d| {
        let read = |f: &str| std::fs::read_to_string(d.join(f)).ok();
        format!("out {:?}, state {:?}, status {:?}", read("out"), read("state"), read("status"))
    });
    assert_eq!(code, 0, "{err}\nthe far job: {held}");
    assert_eq!(texts(&lines), ["A", "B"], "{err}\nthe far job: {held}");
    let calls = err.lines().filter(|l| l.contains(&format!("job {id} on ")) && l.contains(" bytes from ")).count();
    assert!(calls >= 3, "{calls} calls: {err}");
    assert_eq!(far.connections(), before + 1, "one connection: {err}");
}

/// T-485: `--from-end` gives only what the job writes after the follow
/// began; `--timeout` exits 75 on a job that runs on.
#[test]
fn log_follow_from_the_end_and_its_timeout() {
    let far = follow_far("fromend");
    let id = start_plain(&far, "echo OLD; sleep 4; echo NEW; sleep 1");
    let until = Instant::now() + Duration::from_secs(10);
    while far.job("log", &[id.as_str()]).1 != "OLD\n" {
        assert!(Instant::now() < until, "no OLD in the log");
        std::thread::sleep(Duration::from_millis(100));
    }
    let (code, lines, err) = far.job_lines("log", &[id.as_str(), "--follow", "--from-end"], Duration::from_secs(60));
    assert_eq!(code, 0, "{err}");
    assert_eq!(texts(&lines), ["NEW"], "{err}");
    let long = start_plain(&far, "sleep 300");
    let began = Instant::now();
    let words = [long.as_str(), "--follow", "--timeout", "2s"];
    let (code, _, err) = far.job_lines("log", &words, Duration::from_secs(30));
    assert_eq!(code, 75, "{err}");
    assert!(began.elapsed() < Duration::from_secs(10), "{:?}", began.elapsed());
    assert!(err.contains("the --timeout of 2 s passed"), "{err}");
    // T-1291: with --jsonl the last object is a timeout, not the job's end.
    let words = [long.as_str(), "--follow", "--jsonl", "--timeout", "2s"];
    let (code, lines, err) = far.job_lines("log", &words, Duration::from_secs(30));
    assert_eq!(code, 75, "{err}");
    let last: serde_json::Value = serde_json::from_str(&lines.last().expect("an object").1).unwrap();
    assert_eq!(last["event"], "timeout", "{lines:?}");
    assert_eq!(last["status"], serde_json::Value::Null, "{lines:?}");
}

/// T-485: a job whose runner is gone is lost: `log --follow` exits 255,
/// and `--jsonl`'s last object says so; a job that ends gives each line
/// as an object, bytes that are not UTF-8 as base64, and its status.
#[test]
fn log_follow_ends_a_lost_job_with_255_and_jsonl_gives_each_line() {
    let far = follow_far("lost");
    let id = start_plain(&far, "printf 'a\\377b\\n'; echo c; exit 2");
    let (code, lines, err) = far.job_lines("log", &[id.as_str(), "--follow", "--jsonl"], Duration::from_secs(60));
    assert_eq!(code, 2, "{err}");
    let objects: Vec<serde_json::Value> = lines.iter().map(|(_, l)| serde_json::from_str(l).unwrap()).collect();
    assert_eq!(objects.len(), 3, "{lines:?}");
    assert_eq!(objects[0], serde_json::json!({ "event": "line", "base64": "Yf9i" }));
    assert_eq!(objects[1], serde_json::json!({ "event": "line", "text": "c" }));
    assert_eq!(objects[2], serde_json::json!({ "event": "end", "state": "done", "status": 2 }));
    // The runner and its command killed from outside: nothing is left to
    // write the status.
    let id = start_plain(&far, "echo $$ > l.pid; exec sleep 300");
    let command = far.pid_in("l.pid");
    let dir = far.job_dir(&id).expect("the job's directory");
    let runner: i32 = std::fs::read_to_string(dir.join("pid")).unwrap().trim().parse().unwrap();
    for pid in [runner, command] {
        // SAFETY: a signal to a process that this test made run.
        unsafe { libc::kill(pid, libc::SIGKILL) };
    }
    let (code, lines, err) = far.job_lines("log", &[id.as_str(), "--follow", "--jsonl"], Duration::from_secs(60));
    assert_eq!(code, 255, "{err}");
    assert!(err.contains("is lost: it left no status, and nothing runs it"), "{err}");
    let last: serde_json::Value = serde_json::from_str(&lines.last().expect("the end").1).unwrap();
    assert_eq!(last, serde_json::json!({ "event": "end", "state": "lost", "status": null }));
}

/// T-603: a job's status ends the follow only after one more call, which
/// begins after it and so reads each byte that came with it; a job that has
/// ended already is read whole, then once more.
#[test]
fn log_follow_reads_once_more_after_the_job_ended() {
    let far = follow_far("last");
    let id = start_plain(&far, "echo A; echo B");
    let until = Instant::now() + Duration::from_secs(20);
    while far.job_dir(&id).is_none_or(|d| !d.join("status").exists()) {
        assert!(Instant::now() < until, "the job ends");
        std::thread::sleep(Duration::from_millis(50));
    }
    let (code, lines, err) = far.job_lines("log", &[id.as_str(), "--follow", "-v"], Duration::from_secs(60));
    assert_eq!(code, 0, "{err}");
    assert_eq!(texts(&lines), ["A", "B"], "{err}");
    let calls = err.lines().filter(|l| l.contains(&format!("job {id} on ")) && l.contains(" bytes from ")).count();
    assert_eq!(calls, 2, "the call that read the output, then one after the status: {err}");
}

/// T-1170: the events of a job that runs 2 s and exits with 3, in order,
/// each once, with the code in `child_exited` and `end`, and the exit of
/// `job wait`.
#[test]
fn events_give_the_states_in_order_and_exit_with_the_status() {
    let far = events_far("events");
    let id = start_plain(&far, "sleep 2; exit 3");
    let (code, lines, err) = far.job_lines("events", &[id.as_str()], Duration::from_secs(60));
    assert_eq!(code, 3, "{err}");
    let events = objects(&lines);
    let names: Vec<&str> = events.iter().map(|e| e["event"].as_str().unwrap()).collect();
    let status = |e: &serde_json::Value| e["state"].as_str().map(str::to_string);
    assert!(matches!(names[0], "status" | "started"), "{names:?}");
    assert_eq!(&names[names.len() - 2..], ["child_exited", "end"], "{names:?}");
    assert_eq!(names.iter().filter(|n| **n == "started").count(), 1, "{names:?}");
    let states: Vec<String> = events.iter().filter(|e| e["event"] == "status").filter_map(status).collect();
    let mut once = states.clone();
    once.dedup();
    assert_eq!(states, once, "no state twice in a row: {states:?}");
    assert_eq!(states.last().map(String::as_str), Some("done"));
    for event in &events {
        assert_eq!((event["schema"].as_u64(), event["job"].as_str()), (Some(1), Some(id.as_str())));
        assert!(event["time_ms"].as_u64().is_some() && event["host"].is_string(), "{event}");
    }
    assert_eq!(events[events.len() - 2]["exit_code"], 3);
    assert_eq!(events[events.len() - 1]["exit_code"], 3);
}

/// T-1171: a job that writes OSC 7501 `state=blocked` is `blocked` with
/// `--status-protocol`; without it no byte of the output is read as a
/// status. The stand-in webhook gets the event, and a hook that fails is a
/// line while the stream goes on.
#[test]
fn a_blocked_job_is_told_by_the_protocol_alone_and_posts_its_hook() {
    use std::io::{Read, Write};
    let far = events_far("blocked");
    let job = "printf '\\033]7501;state=blocked:kind=permission\\007'; sleep 4";
    let states_of = |extra: &[&str], id: &str| {
        let mut words = vec![id];
        words.extend_from_slice(extra);
        let (code, lines, err) = far.job_lines("events", &words, Duration::from_secs(60));
        assert_eq!(code, 0, "{err}");
        let events = objects(&lines);
        let states: Vec<String> =
            events.iter().filter(|e| e["event"] == "status").map(|e| e["state"].as_str().unwrap().into()).collect();
        (states, err)
    };
    let plain_id = start_plain(&far, job);
    let (states, _) = states_of(&[], &plain_id);
    assert!(!states.iter().any(|s| s == "blocked"), "no flag, no status: {states:?}");

    let hook = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = hook.local_addr().unwrap().port();
    hook.set_nonblocking(true).unwrap();
    let received = std::thread::spawn(move || {
        let until = Instant::now() + Duration::from_secs(30);
        let mut conn = loop {
            match hook.accept() {
                Ok((conn, _)) => break conn,
                Err(_) if Instant::now() < until => std::thread::sleep(Duration::from_millis(20)),
                Err(_) => return "no request came".to_string(),
            }
        };
        conn.set_nonblocking(false).unwrap();
        conn.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        let mut got = Vec::new();
        let mut buf = [0u8; 4096];
        let whole = |got: &[u8]| String::from_utf8_lossy(got).contains("\"state\":\"blocked\"");
        while !whole(&got) {
            match conn.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => got.extend_from_slice(&buf[..n]),
            }
        }
        let _ = conn.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        String::from_utf8_lossy(&got).into_owned()
    });
    let blocked_id = start_plain(&far, job);
    let url = format!("http://127.0.0.1:{port}/hook/secret");
    let (states, err) = states_of(&["--status-protocol", "--notify-url", url.as_str()], &blocked_id);
    assert!(states.iter().any(|s| s == "blocked"), "{states:?}: {err}");
    let request = received.join().unwrap();
    assert!(request.starts_with("POST /hook/secret "), "{request}");
    assert!(request.contains("\"event\":\"status\"") && request.contains(&blocked_id), "{request}");

    // A hook that refuses is one line with the host alone; the job goes on.
    let dead = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let dead_url = format!("http://127.0.0.1:{}/hook/secret", dead.local_addr().unwrap().port());
    drop(dead);
    let failing_id = start_plain(&far, job);
    let (states, err) = states_of(&["--status-protocol", "--notify-url", dead_url.as_str()], &failing_id);
    assert!(states.iter().any(|s| s == "blocked"), "the stream goes on: {states:?}");
    assert!(err.contains("the notification to http://127.0.0.1:") && err.contains("failed"), "{err}");
    assert!(!err.contains("secret"), "no path of the URL: {err}");
}

#[test]
fn separate_logs_keep_the_commands_status_and_both_streams() {
    let mut tools = plain_tools(true);
    tools.extend(["wc", "tail"]);
    let bin = bin_of("split-bin", &tools, &[]);
    let far = Far::new("split", bin.display().to_string(), None);
    let (code, out, err) = far.job("start", &["--split", "--no-tmux", "--", "printf hello; printf error >&2; exit 23"]);
    assert_eq!(code, 0, "{err}");
    let id = out.trim().to_string();
    assert_eq!(far.job("wait", &[&id, "--timeout", "20s"]).0, 23);
    for (stream, want) in [("--stdout", "hello"), ("--stderr", "error")] {
        let (code, data, err) = far.job("log", &[&id, stream]);
        assert_eq!((code, data.as_str()), (0, want), "{err}");
    }
    for follow in [false, true] {
        let mut words = vec![id.as_str(), "--stdout", "--since", "2"];
        if follow {
            words.push("--follow");
        }
        let (code, data, err) = far.job("log", &words);
        assert_eq!(code, if follow { 23 } else { 0 }, "{err}");
        let rows: Vec<serde_json::Value> = data.lines().map(|s| serde_json::from_str(s).unwrap()).collect();
        assert_eq!(rows[0]["at"], 2);
        assert_eq!(rows[0]["base64"], "bGxv");
        assert_eq!(rows.last().unwrap()["next"], 5);
    }
    let (code, data, err) = far.job("log", &[&id]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(data, "stdout\nhello\nstderr\nerror");
}
