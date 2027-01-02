//! `podssh job` (T-193): jobs on a far host that outlive the connection.
//! `start HOST -- COMMAND` starts the command in the host's tmux and prints
//! its ID; `list HOST` gives each job with its state and its exit status;
//! `log HOST ID` gives its output; `stop HOST ID` ends it and removes it.
//! A queue of detached jobs comes on top (T-197, [`queue`]): `submit`
//! queues a command, which a runner on the host starts when a slot is free;
//! `wait` reads the state until the job ends, and exits with its status;
//! `fetch` copies the output and named files back ([`fetch`]); `log
//! --follow` gives the output as it comes, then exits with the job's status
//! (T-485, [`follow`]); `events` gives the job's states as JSON lines
//! (T-1170, [`events`]). The host is a
//! plain POSIX host reached with SSH: nothing of podssh runs there but the
//! far script ([`far`]), under sh, with tmux, which it probes before
//! anything starts.
//!
//! **tmux holds each job.** The job outlives the connection, and `stop`
//! ends the tmux session of that exact name, so that no other process can
//! take its place, as a process ID given again could. With no tmux nothing
//! starts, and the exit is 255 with the reason and the command that would
//! install it, which podssh never runs (T-481). The output and the status
//! go to files of a private directory, so that they outlive the job too.
//!
//! **With `--no-tmux`, the user's choice** (T-481), a runner under nohup
//! holds the job: it is the command's parent, and signals its group, when a
//! file of `stop` asks; no call signals a process ID read from a file.
//!
//! **Exit codes are those of `podssh ssh`**: 64 a usage error and 78 a
//! setting, before anything connects; 255 a failure of podssh (no
//! connection, no login, no tmux, no such job); `wait` and `log --follow`
//! the job's status; 75 when the `--timeout` of `wait` or of `log --follow`
//! passed, or when `fetch` finds the job still queued or running; else 0.

mod args;
pub mod events;
pub mod far;
pub mod fetch;
pub mod follow;
pub mod launch;
pub mod list;
mod machine;
pub mod notify;
pub mod queue;

use std::io::Write;
use std::path::PathBuf;
use std::sync::Arc;

use podssh_ssh::{Connection, Log, EXIT_FAILURE};

use crate::exitmap::sysexits;
use crate::relay_settings::Refusal;
use crate::ssh::args::SshArgs;
use crate::ssh::resolve::{Env, Resolved};
pub use args::{action, files, id, new_id, now_ms, slots, Action, JobArgs, ID_LEN, MOST_SLOTS, SUBCOMMANDS};

/// The connection to `host`, resolved as `podssh ssh` resolves its
/// destination, with the `Host` blocks of ssh_config for it: no terminal and
/// no input, no agent and no forward.
pub(crate) fn plan(host: &str, args: &SshArgs, env: &Env) -> Result<Resolved, Refusal> {
    let mut ssh = args.clone();
    ssh.destination = Some(host.to_string());
    ssh.no_tty = true;
    ssh.stdin_null = true;
    let named = |r: Refusal| Refusal { message: format!("{host}: {}", r.message), code: r.code };
    let mut resolved = crate::mux::login::resolve("job", &ssh, env, false, &mut std::io::stderr()).map_err(named)?;
    resolved.options.forward_agent = podssh_ssh::Agent::Off;
    resolved.options.remote_forwards.clear();
    Ok(resolved)
}

/// Run `podssh job`; the process exit code. The answers go to `out`: an ID,
/// the list, a job's output; podssh's own words go to stderr.
pub fn run_job(args: &JobArgs, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    if args.json {
        return machine::run(args, out, err);
    }
    run(args, out, err)
}

fn run(args: &JobArgs, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let mut action = match action(args) {
        Ok(action) => action,
        Err(why) => return Refusal::usage(why).report("job", err),
    };
    // The hook's URL: the flag, the file, then the variable (T-1186). The
    // variable alone is ambient, so it counts only where the protocol is on.
    if let Action::Events { osc, notify, .. } = &mut action {
        let var = std::env::var(notify::URL_ENV).ok().filter(|_| *osc);
        match notify::resolve(notify.as_deref(), args.notify_file.as_deref(), var) {
            Ok(url) => *notify = url,
            Err((message, code)) => return Refusal { message, code }.report("job", err),
        }
    }
    let word = args.host.clone().unwrap_or_default();
    if let Err(refusal) = crate::pins::apply(args.ssh.relay_addr.as_deref()) {
        return refusal.report("job", err);
    }
    let env = Env::from_process();
    // `submit` takes a list of hosts, with braces and groups (T-184); each
    // other call takes one host, and `resolve` refuses a pattern of more.
    let labels = match &action {
        Action::Submit { .. } => match crate::hosts::expand(&word, &env.settings.groups) {
            Ok(labels) => labels,
            Err(refusal) => return refusal.report("job", err),
        },
        _ => vec![word],
    };
    let mut plans = Vec::with_capacity(labels.len());
    for label in &labels {
        match plan(label, &args.ssh, &env) {
            Ok(resolved) => plans.push(resolved),
            Err(refusal) => return refusal.report("job", err),
        }
    }
    let log = Arc::new(Log::new(plans[0].options.log_level));
    // Each note and warning once: the same of many hosts is one line.
    let mut said: Vec<&str> = Vec::new();
    for resolved in &plans {
        let notes = resolved.notes.iter().map(|n| (n, true));
        for (text, verbose) in notes.chain(resolved.warnings.iter().map(|w| (w, false))) {
            if !said.contains(&text.as_str()) {
                said.push(text);
                if verbose {
                    log.verbose(text);
                } else {
                    log.warning(text);
                }
            }
        }
    }
    // No plain line in a pipe, whose stdout and stderr are the jobs' (T-472).
    crate::cp::gauge::init(false, plans[0].options.log_level == podssh_ssh::LogLevel::Quiet, false);
    let runtime = match tokio::runtime::Builder::new_current_thread().enable_all().build() {
        Ok(rt) => rt,
        Err(e) => {
            log.error(&format!("could not start the async runtime: {}", podssh_ws::text::said(&e)));
            return EXIT_FAILURE;
        }
    };
    // On the heap: the future of a connection is large, and Windows gives
    // the main thread 1 MiB of stack.
    let work = |out: &mut dyn Write| {
        runtime.block_on(crate::ssh::transport::settled(Box::pin(perform(&action, &labels, &plans, &log, out))))
    };
    // A follow checks its own writes as they go (T-603); each other answer
    // (an ID, a list, a log) is checked as each command's is (T-965).
    let code = match action {
        Action::Follow { .. } | Action::Events { .. } => work(out),
        _ => crate::output::deliver("job", out, err, |out, _| work(out)),
    };
    runtime.shutdown_background();
    code
}

/// The calls of `action` on the hosts of `plans`: the exit code.
async fn perform(action: &Action, labels: &[String], plans: &[Resolved], log: &Arc<Log>, out: &mut dyn Write) -> i32 {
    let (host, resolved) = (labels[0].as_str(), &plans[0]);
    match action {
        Action::Submit { command, slots, plain } => submit(labels, plans, command, (*slots, *plain), log, out).await,
        Action::Wait { id, timeout } => {
            let waited = queue::wait(resolved, host, id, log);
            match timeout {
                Some(limit) => match crate::ssh::login_wait::command_timeout(*limit, Box::pin(waited)).await {
                    Ok(code) => code,
                    Err(_) => {
                        log.error(&format!(
                            "the --timeout of {} passed, and job {id} on {host} has not ended",
                            crate::cp::words::limit(*limit)
                        ));
                        sysexits::EX_TEMPFAIL
                    }
                },
                None => waited.await,
            }
        }
        Action::Events { id, timeout, osc, notify } => {
            let asked = events::Asked { osc: *osc, notify: notify.clone() };
            let streamed = events::events(resolved, (host, id), &asked, out, log);
            let Some(limit) = timeout else { return streamed.await };
            match crate::ssh::login_wait::command_timeout(*limit, Box::pin(streamed)).await {
                Ok(code) => code,
                Err(_) => {
                    log.error(&format!(
                        "the --timeout of {} passed, and job {id} on {host} has not ended",
                        crate::cp::words::limit(*limit)
                    ));
                    sysexits::EX_TEMPFAIL
                }
            }
        }
        Action::Fetch { id, dir, files } => {
            let dir = PathBuf::from(dir.clone().unwrap_or_else(|| format!("podssh-job-{id}")));
            fetch::fetch(resolved, host, id, &dir, files.as_deref(), log).await
        }
        Action::Follow { id, stream, since, from_end, jsonl, timeout } => {
            let mut sink = follow::Sink::new(&mut *out, *jsonl);
            sink.cursor = *since;
            let mut place = follow::Place { stream, from: since.or((!*from_end).then_some(0)), state: None };
            let followed = follow::follow(resolved, host, id, &mut sink, &mut place, log);
            let Some(limit) = timeout else { return followed.await };
            // The follow is dropped at the limit, and its sink says the end.
            let ended = crate::ssh::login_wait::command_timeout(*limit, Box::pin(followed)).await;
            match ended {
                Ok(code) => code,
                Err(_) => {
                    sink.stopped(place.state.as_deref());
                    log.error(&format!(
                        "the --timeout of {} passed, and job {id} on {host} has not ended",
                        crate::cp::words::limit(*limit)
                    ));
                    sysexits::EX_TEMPFAIL
                }
            }
        }
        _ => {
            let Some(handles) = far::connect(resolved, log).await else { return EXIT_FAILURE };
            let handle = handles.last().expect("the destination's connection");
            let code = match act(action, host, handle, log, out).await {
                Ok(()) => 0,
                Err(why) => {
                    log.error(&why);
                    EXIT_FAILURE
                }
            };
            podssh_ssh::run::disconnect_all(&handles).await;
            code
        }
    }
}

/// `submit` (T-197): to the one host, or to the host of the list with the
/// fewest jobs queued or running, read with one list of each. The ID on
/// stdout, after the host when the list had more than one. `how`: the
/// slots of `--slots`, and whether `--no-tmux` was given.
async fn submit(
    labels: &[String],
    plans: &[Resolved],
    command: &str,
    how: (Option<u32>, bool),
    log: &Arc<Log>,
    out: &mut dyn Write,
) -> i32 {
    let at = if labels.len() == 1 {
        0
    } else {
        let mut counts = Vec::with_capacity(labels.len());
        for (label, resolved) in labels.iter().zip(plans) {
            let Some(handles) = far::connect(resolved, log).await else {
                log.info(&format!("{label}: no connection, so it is left out"));
                counts.push(None);
                continue;
            };
            let counted = queue::count(handles.last().expect("the destination's connection"), label).await;
            podssh_ssh::run::disconnect_all(&handles).await;
            counts.push(match counted {
                Ok(n) => {
                    log.verbose(&format!("{label}: {n} jobs queued or running"));
                    Some(n)
                }
                Err(why) => {
                    log.info(&format!("{why}; {label} is left out"));
                    None
                }
            });
        }
        match queue::choose(&counts) {
            Some(at) => at,
            None => {
                log.error("no host of the list gave the list of its jobs; nothing was queued");
                return EXIT_FAILURE;
            }
        }
    };
    let host = labels[at].as_str();
    let Some(handles) = far::connect(&plans[at], log).await else { return EXIT_FAILURE };
    let queued = queue::submit(handles.last().expect("the destination's connection"), host, command, how).await;
    podssh_ssh::run::disconnect_all(&handles).await;
    match queued {
        Ok(id) => {
            let line = if labels.len() == 1 { id.clone() } else { format!("{host} {id}") };
            said_id(out, &line, &format!("job {id} is queued on {host}"));
            log.verbose(&format!("job {id} is queued on {host}: {command}"));
            0
        }
        Err(why) => {
            log.error(&why);
            EXIT_FAILURE
        }
    }
}

/// The ID of a job that started on stdout. A stdout that refuses it does
/// not lose the job: the line of 74 says `what` (the job, its host) in
/// place of the plain one (T-1130).
fn said_id(out: &mut dyn Write, line: &str, what: &str) {
    let wrote = writeln!(out, "{line}").and_then(|()| out.flush());
    if let Err(e) = &wrote
        && crate::output::failed(e)
    {
        let why = podssh_ws::text::said(e);
        crate::output::instead(format!("podssh job: {what}, but stdout could not take its ID: {why}"));
    }
}

/// The first line of an answer, when it says what was done; else why not.
pub(crate) fn first_line<'a>(host: &str, lines: &'a [String]) -> Result<&'a str, String> {
    let first = lines.first().ok_or_else(|| format!("{host} gave podssh job an empty answer"))?;
    match far::refusal(host, first) {
        Some(why) => Err(why),
        None => Ok(first),
    }
}

/// An answer that this binary does not know: another version of the far
/// script, or a fault of it.
pub(crate) fn unexpected(host: &str, line: &str) -> String {
    format!("{host} gave an answer that podssh job does not know: {line}")
}

/// One call on one connection: `start`, `list`, `log` or `stop`.
async fn act(action: &Action, host: &str, handle: &Connection, log: &Log, out: &mut dyn Write) -> Result<(), String> {
    match action {
        Action::Start { command, plain, request_id, json, options } => {
            machine::start(handle, host, command, (*plain, options), request_id.as_deref(), *json, out).await
        }
        Action::List { json: true } | Action::Activity | Action::Status(_) => {
            let id = match action {
                Action::Status(id) => Some(id.as_str()),
                _ => None,
            };
            let lines = far::lines(handle, host, &["details", id.unwrap_or("")]).await?;
            first_line(host, &lines)?;
            let jobs = list::details(&lines).ok_or_else(|| format!("{host}: incomplete job metadata"))?;
            let value = if let Some(id) = id {
                let job = jobs.first().ok_or_else(|| format!("{host} has no job {id}"))?;
                serde_json::json!({"schema": 1, "job": job})
            } else if matches!(action, Action::Activity) {
                let busy = jobs.iter().any(|job| {
                    matches!(job["state"].as_str(), Some("running" | "queued"))
                        || job["processes"]["found"].as_array().is_some_and(|p| !p.is_empty())
                });
                serde_json::json!({"schema": 1, "jobs": jobs, "activity": if busy { "busy" } else { "unknown" }})
            } else {
                serde_json::json!({"schema": 1, "host": host, "jobs": jobs})
            };
            writeln!(out, "{value}").map_err(|e| podssh_ws::text::said(&e))
        }
        Action::List { json: false } => {
            let lines = far::lines(handle, host, &["list"]).await?;
            first_line(host, &lines)?;
            let jobs = list::parse(&lines).ok_or_else(|| format!("{host}: the list of its jobs came cut"))?;
            let text = list::text(&jobs);
            let _ = out.write_all(text.as_bytes());
            Ok(())
        }
        Action::Log(id, stream, Some(since), limit) => {
            let mut sink = follow::Sink::new(out, false);
            sink.cursor = Some(*since);
            let offset = since.to_string();
            let cap = limit.map_or_else(String::new, |n| n.to_string());
            let words = ["page", id.as_str(), *stream, &offset, &cap];
            match far::stream(handle, host, &words, "out", &mut sink, true, &mut None).await? {
                far::Streamed::Out => sink.checkpoint().map_err(|e| podssh_ws::text::said(&e)),
                far::Streamed::Other(line) => Err(far::refusal(host, &line).unwrap_or_else(|| unexpected(host, &line))),
            }
        }
        Action::Log(id, stream, None, _) => {
            let mut sink = follow::Sink::new(out, false);
            match far::stream(handle, host, &["log", id.as_str(), stream], "out", &mut sink, false, &mut None).await? {
                far::Streamed::Out => Ok(()),
                far::Streamed::Other(line) => {
                    if let Some(why) = far::refusal(host, &line) {
                        return Err(why);
                    }
                    let state = line.strip_prefix("no-out ").ok_or_else(|| unexpected(host, &line))?;
                    log.info(&format!("job {id} on {host} has no output yet: it is {state}"));
                    Ok(())
                }
            }
        }
        Action::Stop(id, json) => {
            let lines = far::lines(handle, host, &["stop", id.as_str()]).await?;
            let first = first_line(host, &lines)?;
            let processes = lines.get(1).and_then(|row| list::processes(&row.split('\t').skip(1).collect::<Vec<_>>()));
            let message = stop_said(id, host, first);
            if !*json {
                if let Some(info) = processes {
                    log.info(&format!("processes: {info}"));
                }
                log.info(&message?);
                return Ok(());
            }
            {
                let outcome = first.split_whitespace().next();
                let result = serde_json::json!({
                    "schema": 1, "id": id, "outcome": outcome, "processes": processes,
                    "descendants": if outcome == Some("removed") { "never_started" } else { "unknown" },
                });
                writeln!(out, "{result}").map_err(|e| podssh_ws::text::said(&e))?;
            }
            message.map(|_| ())
        }
        Action::Submit { .. }
        | Action::Wait { .. }
        | Action::Fetch { .. }
        | Action::Follow { .. }
        | Action::Events { .. } => {
            unreachable!("perform runs them with connections of their own")
        }
    }
}

/// The line of `job stop` for the far script's answer `first`: what the
/// job was when the stop came, as the far script saw it (T-978); `Err` for
/// a job that runs on, and for an answer that this binary does not know.
/// The MCP tool `job_stop` returns the same line, from this binary.
pub(crate) fn stop_said(id: &str, host: &str, first: &str) -> Result<String, String> {
    let Some((word, rest)) = first.split_once(' ') else { return Err(unexpected(host, first)) };
    let (named, status) = match rest.split_once(' ') {
        Some((named, status)) => (named, Some(status)),
        None => (rest, None),
    };
    if named != id {
        return Err(unexpected(host, first));
    }
    let said = match (word, status) {
        ("stopped", None) => format!("job {id} on {host} stopped, and removed with its output"),
        ("removed", None) => format!("job {id} on {host} removed with its output; it was queued, and never ran"),
        ("ended", Some(status)) if status.parse::<i32>().is_ok() => {
            format!("job {id} on {host} had ended (status {status}); removed with its output")
        }
        ("gone", None) => {
            format!("job {id} on {host} was lost (no status, and nothing ran it); removed with what output it had")
        }
        // A job of --no-tmux whose runner is gone (T-481).
        ("lost", None) => format!(
            "job {id} on {host} removed with its output; its runner was gone, so nothing could end its command, \
             which may still run there"
        ),
        ("stuck", None) => {
            return Err(format!(
                "job {id} on {host} was asked to stop, and runs on after 15 s; it keeps its output, and podssh job \
                 stop {host} {id} asks again"
            ))
        }
        _ => return Err(unexpected(host, first)),
    };
    Ok(said)
}

#[cfg(test)]
mod tests;
