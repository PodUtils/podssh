//! `mux exec --each NAMES` and `--all`: one command on many machines.
#![cfg(target_os = "linux")]

mod mux_ends_kit;
mod mux_home_kit;

use std::time::{Duration, Instant};

use mux_ends_kit::{lines, text, Held};
use mux_home_kit::Lab;
use serde_json::{json, Value};

/// The exit code and the line of each machine, by its name.
fn each(lab: &Lab, words: &[&str]) -> (i32, Vec<Value>) {
    let out = lab.typed(&[&["exec"], words].concat(), b"no input for anybody");
    let mut rows: Vec<Value> = text(&out.stdout).lines().map(|line| serde_json::from_str(line).unwrap()).collect();
    rows.sort_by_key(|row| row["name"].as_str().unwrap().to_string());
    assert!(out.stderr.is_empty(), "{}", text(&out.stderr));
    (out.status.code().unwrap(), rows)
}

#[test]
fn each_machine_has_a_line_with_all_of_its_end() {
    let Some(lab) = Lab::new(2) else { return };
    lab.start();
    for select in [&["--each", "m2,m1"][..], &["--all"]] {
        let (code, rows) = each(&lab, &[select, &["printf out; printf err >&2; cat; exit 7"]].concat());
        assert_eq!((code, rows.len()), (1, 2));
        for (row, name) in rows.iter().zip(["m1", "m2"]) {
            let want = json!({"schema": 1, "name": name, "ok": true, "sent": true, "code": 7, "exit_code": 7,
                "signal": null, "lost": false, "error": null, "reason_code": null, "kind": null, "stdout": "out",
                "stderr": "err", "stdout_truncated": false, "stderr_truncated": false,
                "id": row["id"], "milliseconds": row["milliseconds"]});
            assert_eq!(*row, want);
            assert!(row["id"].as_str().is_some_and(|id| id.len() == 16) && row["milliseconds"].is_u64());
        }
    }
    let (code, rows) = each(&lab, &["--all", "kill -TERM $$"]);
    assert_eq!((code, &rows[0]["signal"], &rows[0]["exit_code"]), (1, &"TERM".into(), &Value::Null));
    let (code, rows) = each(&lab, &["--all", "head -c 70000 /dev/zero | tr '\\0' x; echo y >&2"]);
    let row = &rows[1];
    assert_eq!((code, row["stdout"].as_str().unwrap().len()), (0, 65536), "the rest was read");
    assert_eq!((&row["stdout_truncated"], &row["stderr_truncated"]), (&true.into(), &false.into()));
    for bad in [
        &["--each", "m1,m1", "true"][..],
        &["--all", "--each", "m1", "true"],
        &["--each", "m1"],
        &["--all", "--id", "x", "true"],
    ] {
        let out = lab.typed(&[&["exec"], bad].concat(), b"");
        assert_eq!((out.status.code(), out.stdout.is_empty()), (Some(64), true), "{bad:?}: {}", text(&out.stderr));
    }
}

/// Twenty machines at once, and three that cannot: one whose time is over,
/// one that is away and one that is none. Each other ran once, side by side.
#[test]
fn a_machine_that_cannot_holds_up_no_other() {
    let Some(lab) = Lab::new(1) else { return };
    let (words, key) = (lab.words(lab.port()), lab.key(&lab.dir));
    let mut machines: Vec<Value> =
        (10..30).map(|n| json!({"name": format!("box{n}"), "args": words, "host_key": key})).collect();
    machines.push(json!({"name": "dead", "args": lab.program_way("dead", "exit 75"), "host_key": key}));
    machines.push(json!({"name": "ended", "args": words, "host_key": key, "valid_until": 0}));
    let path = lab.dir.join("home.json");
    std::fs::write(&path, json!({"machines": machines}).to_string()).unwrap();
    lab.good(&["apply", path.to_str().unwrap(), "--prune"]);
    lab.good(&["start", "--all"]);
    let ran = lab.dir.join("ran");
    let names: Vec<String> = machines.iter().map(|m| m["name"].as_str().unwrap().to_string()).collect();
    let names = format!("{},nobody", names.join(","));
    let command = format!("echo ran >> '{}'", ran.display());
    let asked = Instant::now();
    let (code, rows) = each(&lab, &["--each", &names, "--wait", "15", &command]);
    assert!(code == 1 && asked.elapsed() < Duration::from_secs(20), "{:?}", asked.elapsed());
    assert_eq!((rows.len(), lines(&ran)), (23, 20));
    assert!(rows[..20].iter().all(|row| row["exit_code"] == 0 && row["sent"] == true));
    let no: Vec<_> = rows[20..].iter().map(|r| (&r["name"], &r["code"], &r["sent"], &r["kind"])).collect();
    let want = [("dead", 75, "retry"), ("ended", 77, "refused"), ("nobody", 78, "refused")];
    for (got, (name, code, kind)) in no.iter().zip(want) {
        assert_eq!(*got, (&name.into(), &code.into(), &false.into(), &kind.into()));
    }
    assert_eq!((&rows[21]["reason_code"], &rows[22]["reason_code"]), (&"expired".into(), &"no_such_machine".into()));
}

/// `--wait` bounds the wait until a command is sent, and no command that runs:
/// it goes to its end, and its line says so.
#[test]
fn a_command_that_runs_past_the_wait_goes_to_its_end() {
    let Some(lab) = Lab::new(2) else { return };
    lab.start();
    let mut held = Held::new(&lab, "held");
    // The two commands can start together. Only one can create this directory.
    let ran = lab.dir.join("ran");
    let command = format!(
        "echo run >> '{}'; mkdir '{}' 2>/dev/null && {{ {}; }}",
        ran.display(),
        lab.dir.join("first").display(),
        held.command(0)
    );
    let (code, rows) = std::thread::scope(|scope| {
        let rows = scope.spawn(|| each(&lab, &["--each", "m1,m2", "--wait", "3", &command]));
        held.has_begun(1);
        // Longer than the wait, and the second that a client adds to it.
        std::thread::sleep(Duration::from_secs(5));
        held.let_go();
        rows.join().unwrap()
    });
    assert_eq!((code, held.runs(), lines(&ran)), (1, 1, 2));
    let long = rows.iter().find(|row| row["exit_code"] == 0).unwrap();
    assert_eq!((&long["sent"], &long["lost"], &long["code"]), (&true.into(), &false.into(), &0.into()), "{long}");
    assert!(long["milliseconds"].as_u64().is_some_and(|ms| ms >= 5000), "{long}");
    assert_eq!(rows.iter().filter(|row| row["exit_code"] == 1).count(), 1);
}

/// With `--no-start` nothing starts; without it a home that nobody stopped
/// does, once for all.
#[test]
fn no_start_holds_for_many_too() {
    let Some(lab) = Lab::new(2) else { return };
    let (code, rows) = each(&lab, &["--all", "--no-start", "true"]);
    assert_eq!((code, lab.processes().len()), (1, 0));
    assert!(
        rows.iter().all(|r| r["code"] == 69 && r["sent"] == false && r["reason_code"] == "not_running"),
        "{rows:?}"
    );
    assert_eq!(each(&lab, &["--all", "true"]).0, 0);
    assert_eq!(lab.processes().len(), 2);
}
