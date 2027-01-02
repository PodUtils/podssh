//! `mux apply FILE`: a whole home from one document.
#![cfg(target_os = "linux")]

mod mux_ends_kit;
mod mux_home_kit;

use mux_ends_kit::{exec, text, why, Held, SOON};
use mux_home_kit::{wait, Lab};
use serde_json::{json, Value};

struct File<'a>(&'a Lab, std::path::PathBuf);

impl File<'_> {
    fn of(lab: &Lab) -> File<'_> {
        File(lab, lab.dir.join("home.json"))
    }

    fn apply(&self, document: &Value, flags: &[&str]) -> (i32, Value) {
        std::fs::write(&self.1, document.to_string()).unwrap();
        self.0.ask(&[&["apply", self.1.to_str().unwrap()], flags].concat())
    }
}

fn machine(lab: &Lab, name: &str, more: Value) -> Value {
    let mut all = json!({"name": name, "args": lab.words(lab.port()), "host_key": lab.key(&lab.dir)});
    all.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    all
}

fn actions(answer: &Value, of: &str) -> Vec<String> {
    answer[of].as_array().unwrap().iter().map(|row| row["action"].as_str().unwrap().to_string()).collect()
}

/// Sixty machines and a tunnel in one call, which the second time touches
/// nothing; then one changes, and with `--prune` the others go.
#[test]
fn a_home_becomes_what_the_document_says() {
    let Some(lab) = Lab::new(1) else { return };
    let (file, port) = (File::of(&lab), lab.forward_port());
    let mut machines: Vec<Value> = (0..60).map(|n| machine(&lab, &format!("box{n}"), json!({}))).collect();
    let tunnel = json!({"machine": "box1", "kind": "D", "spec": port.to_string()});
    let all = json!({"schema": 1, "machines": machines, "tunnels": [tunnel]});
    let (code, answer) = file.apply(&all, &[]);
    assert_eq!((code, &answer["applied"]), (0, &false.into()), "{answer}");
    assert_eq!(
        (actions(&answer, "machines"), actions(&answer, "tunnels")),
        (vec!["added".into(); 60], vec!["added".into()])
    );
    let kept = std::fs::read(lab.home.registry()).unwrap();
    assert_eq!(actions(&file.apply(&all, &[]).1, "machines"), vec!["unchanged"; 60]);
    assert_eq!(std::fs::read(lab.home.registry()).unwrap(), kept);

    machines.truncate(2);
    machines[0] = machine(&lab, "box0", json!({"idle_limit": "5m", "valid_until": "2099-01-01T00:00:00Z", "ahead": 1}));
    let two = json!({"machines": machines, "tunnels": [tunnel]});
    let (code, answer) = file.apply(&two, &["--prune"]);
    assert_eq!(code, 0, "{answer}");
    // `m1` was in the home before.
    let want = [vec!["changed", "unchanged"], vec!["removed"; 59]].concat();
    assert_eq!(
        (actions(&answer, "machines"), actions(&answer, "tunnels")),
        (want.iter().map(|w| w.to_string()).collect(), vec!["unchanged".into()])
    );
    lab.start();
    let state = lab.all_up();
    let hash = |name: usize| (&state["machines"][name]["name"], &state["machines"][name]["settings_hash"]);
    for (n, row) in answer["machines"].as_array().unwrap().iter().take(2).enumerate() {
        assert_eq!(hash(n), (&row["name"], &row["settings_hash"]));
    }

    // While it runs: another limit ends nothing, and a machine that goes
    // leaves the others alone.
    let mut held = Held::new(&lab, "held");
    let command = held.command(6);
    std::thread::scope(|scope| {
        let runs = scope.spawn(|| exec(&lab, &["box0", &command]));
        held.has_begun(1);
        let one = json!({"machines": [machine(&lab, "box0", json!({"valid_until": "2098-01-01T00:00:00Z"}))]});
        let (code, answer) = file.apply(&one, &["--prune"]);
        assert_eq!((code, &answer["applied"]), (0, &true.into()), "{answer}");
        assert_eq!(
            (actions(&answer, "machines"), actions(&answer, "tunnels")),
            (vec!["changed".into(), "removed".into()], vec!["removed".into()])
        );
        assert!(!why(&exec(&lab, &["box1", "true"])).1);
        held.let_go();
        assert_eq!(runs.join().unwrap().0, 6);
    });
}

/// A document with one fault changes nothing, not even the good part of it,
/// and makes no home.
#[test]
fn a_document_with_a_fault_changes_nothing() {
    let Some(lab) = Lab::new(1) else { return };
    let file = File::of(&lab);
    let good = machine(&lab, "new", json!({}));
    let before = std::fs::read(lab.home.registry()).unwrap();
    let bad = [
        (json!({"machines": [good, {"name": "half"}]}), 64),
        (json!({"machines": [good, machine(&lab, "x", json!({"host_key": "ssh-ed25519 AAAA"}))]}), 78),
        (json!({"machines": [good, machine(&lab, "x", json!({"valid_until": "soon"}))]}), 64),
        (json!({"machines": [good, machine(&lab, "x", json!({"args": ["-p", "22"]}))]}), 64),
        (json!({"machines": [good], "tunnels": [{"machine": "nobody", "kind": "D", "spec": "1080"}]}), 78),
        (json!({"machines": [good], "tunnels": [{"machine": "new", "kind": "L", "spec": "x"}]}), 64),
        (json!({"machines": [good], "schema": 2}), 64),
    ];
    for (document, want) in &bad {
        let (code, answer) = file.apply(document, &["--prune"]);
        assert_eq!((code, &answer["ok"]), (*want, &false.into()), "{document}: {answer}");
        assert_eq!(std::fs::read(lab.home.registry()).unwrap(), before, "{document}");
    }
    std::fs::write(&file.1, bad[0].0.to_string()).unwrap();
    let nowhere = lab.dir.join("nowhere");
    let mut cmd = std::process::Command::new(mux_home_kit::program());
    let out = cmd.args(["mux", "apply", "--home"]).arg(&nowhere).arg(&file.1).output().unwrap();
    assert_eq!((out.status.code(), nowhere.exists()), (Some(64), false), "{}", text(&out.stderr));
}

/// What waits for a machine that the document does not name any more is not
/// sent, in each shape of the home; the document can come on stdin.
#[test]
fn what_waits_for_a_machine_that_goes_is_not_sent() {
    for shape in ["one", "each"] {
        let Some(lab) = Lab::new(2) else { return };
        let gate = Held::new(&lab, "dial");
        lab.put(&["change", "m2"], &lab.program_way("blocked", &gate.command(75)));
        lab.good(&["start", "--all", "--processes", shape]);
        std::thread::scope(|scope| {
            let waits = scope.spawn(|| exec(&lab, &["m2", "true"]));
            wait("it waits", SOON, || (lab.machine("m2")["sessions_waiting"] == 1).then_some(()));
            let document = json!({"machines": [machine(&lab, "m1", json!({}))]}).to_string();
            let out = lab.typed(&["apply", "--prune", "-"], document.as_bytes());
            assert_eq!(
                (out.status.code(), &*text(&out.stdout)),
                (Some(0), "m1\tunchanged\nm2\tremoved\n"),
                "{}",
                text(&out.stderr)
            );
            let end = waits.join().unwrap();
            assert!(!why(&end).1 && matches!(end.0, 69 | 78), "{shape}: {}", end.1);
        });
        assert_eq!(exec(&lab, &["m1", "exit 3"]).0, 3);
    }
}

/// A controller that repeats the same document is no use of the machines.
#[test]
fn unchanged_documents_do_not_keep_a_home_alive() {
    let Some(lab) = Lab::new(1) else { return };
    let file = File::of(&lab);
    let document = json!({"machines": [machine(&lab, "m1", json!({}))]});
    lab.good(&["start", "--until-idle", "2", "--wait", "30"]);
    let mut count = 0;
    wait("idle despite repeated apply", SOON, || {
        let (code, row) = file.apply(&document, &[]);
        assert_eq!(code, 0);
        assert_eq!(actions(&row, "machines"), ["unchanged"]);
        count += 1;
        lab.home.stopped().exists().then_some(())
    });
    assert!(count > 1);
}

/// The writer could have ended after saving the registry and before reload.
#[test]
fn repeating_a_saved_document_updates_the_running_engine() {
    use podssh_cli::mux::home::registry::Registry;
    let Some(lab) = Lab::new(1) else { return };
    lab.start();
    Registry::change(&lab.home, |registry| {
        registry.machines[0].settings.valid_until = Some(1);
        Ok(())
    })
    .unwrap();
    let file = File::of(&lab);
    let document = json!({"machines": [machine(&lab, "m1", json!({"valid_until": "1"}))]});
    let (code, answer) = file.apply(&document, &[]);
    assert_eq!(code, 0);
    assert_eq!(actions(&answer, "machines"), ["unchanged"]);
    assert_eq!(why(&exec(&lab, &["m1", "true"])), (77, false, "expired"));
}
