//! Keep the login between samples. A failed sample is never replayed.
use super::{
    limits::{seconds, Limits},
    EachArgs, Plan,
};
use futures_util::{stream, StreamExt};
use podssh_ssh::{Connection, Request};
use serde_json::json;
use std::{io::Write, time::Duration};
use tokio::time::{timeout, Instant};

#[derive(Default, Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    pub interval: Option<String>,
    pub disk: Option<String>,
    pub hook: Option<String>,
}

pub(super) struct Watch {
    every: Duration,
    disk: Option<u8>,
    hook: Option<String>,
    check: bool,
}
impl Watch {
    pub fn prepare(args: &mut EachArgs) -> Result<Option<Self>, String> {
        let Some(interval) = &args.watch.interval else {
            if args.watch != Settings::default() {
                return Err("--disk-limit and --hook need --watch".into());
            }
            return Ok(None);
        };
        if args.json
            || args.output_dir.is_some()
            || args.fail_fast
            || args.ssh.result_file.is_some()
            || args.input != Default::default()
            || args.ssh.snippet.is_some()
        {
            return Err("--watch takes an optional command and --jsonl, without input, output files, --json, --snippet or --fail-fast".into());
        }
        let every = seconds("watch", interval)?;
        let disk = args
            .watch
            .disk
            .as_ref()
            .map(|d| d.parse::<u8>().ok().filter(|n| *n <= 100).ok_or("--disk-limit takes a percentage from 0 to 100"))
            .transpose()?;
        let check = !args.ssh.command.is_empty();
        let mut probe = String::from("printf '%s\\n' \"$(cat /proc/sys/kernel/random/boot_id 2>/dev/null)\"; ");
        if disk.is_some() {
            probe.push_str("LC_ALL=C df -Pk / 2>/dev/null | awk 'NR==2 {print $5}'; ");
        }
        if check {
            let cmd = args.ssh.command.join(" ");
            probe.push_str(&format!("exec sh -c '{}' >/dev/null 2>&1", cmd.replace('\'', r"'\''")));
        } else {
            probe.push(':');
        }
        args.ssh.command = vec![probe];
        Ok(Some(Self { every, disk, check, hook: args.watch.hook.clone() }))
    }
}

#[derive(Default)]
struct State {
    silent: bool,
    retry_at: Option<Instant>,
    delay: Duration,
    boot: Option<String>,
    full: Option<bool>,
    status: Option<u32>,
    handles: Vec<Connection>,
}

impl State {
    fn due(&self) -> bool {
        self.retry_at.is_none_or(|at| Instant::now() >= at)
    }

    fn change(&mut self, sample: Option<(&str, u32)>, w: &Watch) -> Vec<&'static str> {
        let mut events = vec![];
        let Some((data, code)) = sample else {
            if !self.silent {
                events.push("machine.silent");
            }
            // Healthy hosts keep their cadence while an offline one backs off.
            self.delay = if self.silent {
                self.delay.saturating_mul(2).min(w.every.max(Duration::from_secs(60)))
            } else {
                w.every.max(Duration::from_secs(1))
            };
            self.retry_at = Some(Instant::now() + self.delay);
            self.silent = true;
            self.handles.clear();
            return events;
        };
        if self.silent {
            events.push("machine.back");
            self.silent = false;
            self.retry_at = None;
        }
        let mut lines = data.lines();
        if let Some(id) = lines.next().filter(|v| !v.is_empty())
            && self.boot.replace(id.to_owned()).is_some_and(|old| old != id)
        {
            events.push("machine.restarted");
        }
        if let Some(limit) = w.disk
            && let Some(percent) = lines.next().and_then(|s| s.trim_end_matches('%').parse::<u8>().ok())
        {
            let full = percent >= limit;
            if self.full.replace(full) != Some(true) && full {
                events.push("disk.full");
            }
        }
        if w.check && self.status.replace(code).is_some_and(|old| old != code) {
            events.push("command.changed");
        }
        events
    }
    async fn sample(&mut self, p: &Plan, limit: Duration) -> Option<(String, u32)> {
        if p.home.is_some() {
            let (end, ran) = super::host::ran(p, super::out::Place::Kept, None, None).await;
            let super::Ended::Status(code) = end else { return None };
            return Some((String::from_utf8(ran.kept?.stdout.bytes).ok()?, code as u32));
        }
        if self.handles.last().is_none_or(Connection::is_closed) {
            self.handles = crate::job::far::connect(&p.resolved, &p.log).await?;
        }
        let Request::Exec(command) = &p.resolved.options.request else { return None };
        let got = podssh_ssh::exec::capture(self.handles.last()?, command, limit, 4096).await.ok()?;
        Some((String::from_utf8(got.stdout).ok()?, got.status?))
    }
}

async fn stop() {
    #[cfg(unix)]
    if let Ok(mut term) = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
        tokio::select! {_=term.recv()=>{},_=tokio::signal::ctrl_c()=>{}}
        return;
    }
    let _ = tokio::signal::ctrl_c().await;
}

pub(super) async fn run(
    w: Watch,
    plans: &[Plan],
    parallel: usize,
    limits: Limits,
    jsonl: bool,
    out: &mut dyn Write,
) -> i32 {
    let mut states: Vec<_> = plans.iter().map(|_| State::default()).collect();
    let limit = limits.host.unwrap_or(Duration::from_secs(30));
    let work = async {
        if let Some(p) = plans.first() {
            super::host::first_token(&p.resolved, &p.log).await;
        }
        loop {
            let start = Instant::now();
            let mut samples = stream::iter(plans.iter().zip(&mut states).filter(|(_, state)| state.due()))
                .map(|(p, state)| async move {
                    let (sample, _) = podssh_ssh::outcome::scoped(timeout(limit, state.sample(p, limit))).await;
                    (p, state, sample.ok().flatten())
                })
                .buffer_unordered(parallel);
            while let Some((p, state, sample)) = samples.next().await {
                for event in state.change(sample.as_ref().map(|(s, c)| (s.as_str(), *c)), &w) {
                    let line = json!({"host":p.label,"event":event,"status":state.status,"boot_id":state.boot});
                    let wrote = if jsonl { writeln!(out, "{line}") } else { writeln!(out, "{}: {event}", p.label) };
                    if wrote.and_then(|_| out.flush()).is_err() {
                        return crate::exitmap::ioerr();
                    }
                    if let Some(hook) = &w.hook {
                        // Host data is never part of a local shell command.
                        let mut cmd = tokio::process::Command::new(hook);
                        cmd.args([event, &p.label])
                            .env("PODSSH_EVENT", line.to_string())
                            .kill_on_drop(true)
                            .stdin(std::process::Stdio::null())
                            .stdout(std::process::Stdio::null());
                        if !matches!(timeout(limit,cmd.status()).await,Ok(Ok(status)) if status.success()) {
                            p.log.error("local --hook failed");
                        }
                    }
                }
            }
            tokio::time::sleep_until(start + w.every).await;
        }
    };
    let until = async {
        if let Some(at) = limits.whole {
            tokio::time::sleep_until(at).await
        } else {
            std::future::pending::<()>().await
        }
    };
    tokio::select! {biased;_=stop()=>0,_=until=>0,code=work=>code}
}

#[test]
fn edges() {
    let mut s = State::default();
    let w = Watch { every: Duration::from_secs(1), disk: Some(90), check: true, hook: None };
    assert!(s.change(Some(("a\n89%", 0)), &w).is_empty());
    assert_eq!(s.change(None, &w), ["machine.silent"]);
    assert!(s.change(None, &w).is_empty());
    let back = Some(("b\n90%", 1));
    assert_eq!(s.change(back, &w), ["machine.back", "machine.restarted", "disk.full", "command.changed"]);
    assert!(s.change(back, &w).is_empty());
}

#[tokio::test(start_paused = true)]
async fn an_offline_host_backs_off_and_recovery_resets_it() {
    let mut state = State::default();
    let w = Watch { every: Duration::from_millis(10), disk: None, check: false, hook: None };
    let mut events = Vec::new();
    let mut tries = 0;
    for _ in 0..(12 * 3600) {
        if state.due() {
            tries += 1;
            events.extend(state.change(None, &w));
        }
        tokio::time::advance(Duration::from_secs(1)).await;
    }
    assert!(tries < 730, "{tries} logins in twelve hours");
    assert_eq!(events, ["machine.silent"]);
    assert_eq!(state.change(Some(("same", 0)), &w), ["machine.back"]);
    assert!(state.retry_at.is_none());
    assert!(state.change(Some(("same", 0)), &w).is_empty());
}
