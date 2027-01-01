#![cfg(target_os = "linux")]
#[allow(dead_code)]
#[path = "mux_end/line.rs"]
mod line;
mod mux_home_kit;

fn switches(pid: i32) -> u64 {
    std::fs::read_dir(format!("/proc/{pid}/task"))
        .unwrap()
        .flatten()
        .map(|task| {
            std::fs::read_to_string(task.path().join("status"))
                .unwrap_or_default()
                .lines()
                .filter(|line| {
                    line.starts_with("voluntary_ctxt_switches:") || line.starts_with("nonvoluntary_ctxt_switches:")
                })
                .filter_map(|line| line.split_whitespace().nth(1)?.parse::<u64>().ok())
                .sum::<u64>()
        })
        .sum()
}

#[test]
fn measure() {
    let lab = mux_home_kit::Lab::new(1).unwrap();
    let rt = mux_home_kit::runtime();
    let (road, _) = line::Line::with_delay(&lab, "m1", &rt, std::time::Duration::from_millis(35));
    lab.start();
    road.slow.store(true, std::sync::atomic::Ordering::SeqCst);
    let mut samples = Vec::new();
    let pid = lab.pid(podssh_cli::mux::home::place::Who::All);
    let mut before = 0;
    for i in 0..210 {
        if i == 10 {
            before = switches(pid);
        }
        let start = std::time::Instant::now();
        let output = lab.typed(&["exec", "-n", "m1", "true"], b"");
        assert!(output.status.success(), "exec failed");
        if i >= 10 {
            samples.push(start.elapsed().as_secs_f64() * 1000.0);
        }
    }
    samples.sort_by(f64::total_cmp);
    eprintln!(
        "WARM n=200 p50={:.2} p95={:.2} ms RTT=70 ms daemon_switches={}",
        (samples[99] + samples[100]) / 2.0,
        samples[189],
        switches(pid) - before
    );
}

#[test]
fn mixed() {
    let Some(caller) = std::env::var_os("READ2_CALLER") else { return };
    let lab = mux_home_kit::Lab::new(1).unwrap();
    lab.start();
    let result = lab.dir.join("result");
    let invoke = |args: &[&str]| {
        std::process::Command::new(&caller)
            .arg("mux")
            .arg("--home")
            .arg(&lab.home.dir)
            .args(args)
            .stdin(std::process::Stdio::null())
            .output()
            .unwrap()
    };
    let output = invoke(&["exec", "-n", "--result", result.to_str().unwrap(), "m1", "exit 7"]);
    assert_eq!(output.status.code(), Some(7));
    let record: serde_json::Value = serde_json::from_slice(&std::fs::read(&result).unwrap()).unwrap();
    assert_eq!(record["sent"], true);
    assert_eq!(record["exit_code"], 7);
    if std::env::var_os("READ2_OLD_OWNER").is_some() {
        let stopped = invoke(&["stop", "m1", "--drain", "0"]);
        assert_eq!(stopped.status.code(), Some(75));
        assert!(invoke(&["exec", "-n", "m1", "true"]).status.success());
    }
}
