use super::{follow_far, objects, start_plain, Duration};

#[test]
fn a_quiet_job_reports_a_heartbeat_before_it_ends() {
    let far = follow_far("heartbeat");
    let id = start_plain(&far, "while [ ! -f resume ]; do sleep 1; done; exit 42");
    let resume = far.home.join("resume");
    let expected = id.clone();
    let (code, lines, err) = far.job_lines_with(
        "log",
        &[&id, "--follow", "--jsonl", "--timeout", "20s"],
        Duration::from_secs(40),
        move |line| {
            let row: serde_json::Value = serde_json::from_str(line).unwrap();
            if row["event"] == "heartbeat" {
                assert_eq!(row["id"], expected);
                assert_eq!(row["state"], "running");
                std::fs::write(&resume, []).unwrap();
            }
        },
    );
    assert_eq!(code, 42, "{lines:?} {err}");
    let rows = objects(&lines);
    assert_eq!(rows.last().unwrap()["event"], "end");
}
