use super::*;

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

#[test]
fn stop_preserves_a_replacement_tmux_session() {
    let Some(far) = Far::with_tmux("replacement") else { return };
    let keeper = far.start("sleep 300");
    let id = far.start("sleep 300");
    let name = format!("podssh-job-{id}");
    let target = format!("={name}");
    let tmux = job_harness::tmux().unwrap();
    let status = job_harness::far_tmux(&tmux, &far.home)
        .args(["kill-session", "-t", &target, ";", "new-session", "-d", "-s", &name, "sleep 300"])
        .status()
        .unwrap();
    assert!(status.success());
    assert_eq!(far.job("stop", &[&id]).0, 255);
    assert!(far.has_session(&name));
    assert_eq!(far.job("stop", &[&keeper]).0, 0);
}
