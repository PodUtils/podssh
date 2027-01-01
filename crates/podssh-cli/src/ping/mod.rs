//! `podssh ping` (T-053): a short check of the path. With no destination,
//! the relay leg of each relay host: the time of each step to it, then
//! WebSocket pings, each with its time in its payload and matched to its
//! pong. With a destination, the SSH login too, the echo of single bytes
//! through `cat`, and the throughput down and up, each remote command named.
//! Each step has a limit, and so has the whole run. A node's roads are `node`'s.

// The refusals before anything is read (T-1124).
mod early;
mod far;
// `relay rank` probes each host with the leg of `ping` (T-606).
pub(crate) mod relay;
pub(crate) mod stats;

use std::io::Write;
use std::sync::Arc;
use std::time::{Duration, Instant};

use podssh_relay::relay::RelayList;
use podssh_ssh::Log;
use podssh_ws::Trust;

use crate::exitmap::sysexits::{EX_UNAVAILABLE, EX_USAGE};
use crate::relay_settings::Refusal;
use crate::ssh::args::SshArgs;
use crate::ssh::resolve::{self, Env, Transport};
use crate::ssh::transport::NotReached;
use stats::Summary;

/// The default and the largest `--count`.
const COUNT: usize = 10;
const MAX_COUNT: usize = 100;
/// The limit on the whole run.
const RUN_LIMIT: Duration = Duration::from_secs(600);

/// What `podssh ping` was given.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PingArgs {
    pub ssh: SshArgs,
    pub size: Option<String>,
    pub count: Option<String>,
    /// Where the relay leg goes, `HOST:PORT`.
    pub target: Option<String>,
    pub json: bool,
    /// `--under-load` and `--connect-runs` (T-660); `--load-apart` (T-666).
    pub under_load: bool,
    pub connect_runs: Option<String>,
    pub load_apart: bool,
    /// `--nodes NAME,...` or `--net`, with `--parallel` and `--timeout`.
    pub nodes: Option<String>,
    pub net: bool,
    pub parallel: Option<String>,
    pub timeout: Option<String>,
    pub refused: Vec<(String, &'static str, &'static str)>,
}

/// The relay legs of a run: the hosts, their trust, the target, and the
/// family that the relay dials.
struct Legs {
    relays: RelayList,
    trust: Trust,
    target: (String, u16),
    family: Option<u8>,
}

/// What a run measured, for the lines and the JSON.
#[derive(Default)]
struct Report {
    relays: Vec<relay::Leg>,
    far: Option<Far>,
    code: i32,
}

/// The measures through the destination.
#[derive(Default)]
struct Far {
    destination: String,
    login: Option<Duration>,
    /// The exit code when the destination was not reached.
    unreached: Option<i32>,
    echo: Option<Summary>,
    echoes: usize,
    /// The echo's raw times, and the measures of what a user feels (T-660).
    echo_samples: Vec<Duration>,
    connect: Option<cold::Cold>,
    under: Option<load::UnderLoad>,
    down: Option<(String, Result<Duration, String>)>,
    up: Option<(String, Result<Duration, String>)>,
    /// The status of the first remote program that failed.
    status: Option<i32>,
    failed: Option<String>,
}

/// Run `podssh ping`: 0 when the path works (a relay host gave its
/// measures, or with a destination each measure has its number); 64 for a
/// bad flag, before anything connects (also `--direct` or `-p` with no
/// destination, which has no host to measure); 69 when no relay host answers, or with
/// `PODSSH_OFFLINE`; with a destination, 255 as `podssh ssh` gives it when it
/// cannot be reached or logged in to, a remote program's status when one
/// fails (127 when the host lacks it), and 255 when a measure breaks.
pub fn run(args: &PingArgs, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let size = match args.size.as_deref().map(stats::size).transpose() {
        Ok(size) => size.unwrap_or(stats::DEFAULT_SIZE),
        Err(why) => return Refusal::usage(why).report("ping", err),
    };
    let count = match args.count.as_deref().map(|c| c.parse::<usize>()) {
        None => COUNT,
        Some(Ok(n)) if (1..=MAX_COUNT).contains(&n) => n,
        Some(_) => {
            let why = format!("--count {}: from 1 to {MAX_COUNT}", args.count.as_deref().unwrap_or_default());
            return Refusal::usage(why).report("ping", err);
        }
    };
    let plan = match feel::Plan::read(args) {
        Ok(plan) => plan,
        Err(why) => return Refusal::usage(why).report("ping", err),
    };
    // A flag of a destination with none (`--direct`, `--iroh-ticket`, `-p`)
    // would measure the relay leg alone, as if it were measured (T-1124).
    if let Some(refusal) = early::without_destination(args) {
        return refusal.report("ping", err);
    }
    let target = match args.target.as_deref() {
        Some(text) => match crate::proxy::parse_target(Some(text), None) {
            Ok(target) => target,
            Err(why) => return Refusal::usage(format!("--target {text}: {why}")).report("ping", err),
        },
        None => (relay::REFERENCE.0.to_string(), relay::REFERENCE.1),
    };
    if let Err(refusal) = crate::pins::apply(args.ssh.relay_addr.as_deref()) {
        return refusal.report("ping", err);
    }
    // With a destination, the run is resolved as `podssh ssh` resolves it.
    let resolved = match &args.ssh.destination {
        Some(_) => match crate::ssh::consent::resolve("ping", &args.ssh, &Env::from_process(), err) {
            Ok(resolved) => Some(resolved),
            Err(refusal) => return refusal.report("ping", err),
        },
        None => None,
    };
    let legs = match &resolved {
        Some(r) => match &r.transport {
            Transport::Relay { relays, trust, family, .. } => {
                Some(Legs { relays: relays.clone(), trust: trust.clone(), target, family: *family })
            }
            _ => None,
        },
        None => match crate::relay_settings::relays(
            args.ssh.relay_host.as_deref(),
            std::env::var(podssh_relay::relay::RELAY_ENV).ok(),
        ) {
            Ok(relays) => {
                let family = if args.ssh.ipv4 { Some(4) } else { args.ssh.ipv6.then_some(6) };
                Some(Legs { relays, trust: relay::trust(args.ssh.ca_file.as_deref()), target, family })
            }
            Err(refusal) => return refusal.report("ping", err),
        },
    };
    if legs.is_none() && args.target.is_some() {
        let why = "--target aims the relay leg, and this run does not go through the relay".to_string();
        return Refusal::usage(why).report("ping", err);
    }
    if podssh_relay::open::offline() {
        let _ = writeln!(err, "podssh ping: {}", podssh_relay::open::offline_line());
        return EX_UNAVAILABLE;
    }
    let level = resolved.as_ref().map_or(podssh_ssh::LogLevel::Info, |r| r.options.log_level);
    let log = Arc::new(Log::new(level));
    let runtime = match tokio::runtime::Builder::new_current_thread().enable_all().build() {
        Ok(rt) => rt,
        Err(e) => {
            let _ = writeln!(err, "podssh ping: could not start the async runtime: {}", podssh_ws::text::said(&e));
            return podssh_ssh::EXIT_FAILURE;
        }
    };
    let work = async {
        let mut report = Report::default();
        if let Some(legs) = &legs {
            for host in &legs.relays.hosts {
                let leg = relay::leg(host, &legs.trust, (&legs.target.0, legs.target.1), legs.family, count).await;
                say_leg(&leg, args.json, out);
                report.relays.push(leg);
            }
            if resolved.is_none() && report.relays.iter().all(|leg| leg.failed.is_some()) {
                report.code = EX_UNAVAILABLE;
            }
        }
        if let Some(resolved) = &resolved {
            let far = destination(resolved, plan, size, count, &log).await;
            report.code = far_code(&far);
            say_far(&far, size, args.json, out);
            report.far = Some(far);
        }
        report
    };
    let report = match runtime.block_on(async { tokio::time::timeout(RUN_LIMIT, work).await }) {
        Ok(report) => report,
        Err(_) => {
            let _ = writeln!(err, "podssh ping: the run passed its limit of {} s", RUN_LIMIT.as_secs());
            runtime.shutdown_background();
            return podssh_ssh::EXIT_FAILURE;
        }
    };
    runtime.shutdown_background();
    if args.json {
        let _ = writeln!(out, "{}", json(&report, size, count));
    }
    // A remote program's status is the host's, no failure of podssh (T-195).
    if report.far.as_ref().is_some_and(|far| far.login.is_some() && far.status.is_some_and(|s| s != 0)) {
        crate::error_program::not_a_failure();
    }
    report.code
}

/// The exit code of the destination's measures.
fn far_code(far: &Far) -> i32 {
    if far.login.is_none() {
        return far.unreached.unwrap_or(podssh_ssh::EXIT_FAILURE);
    }
    if let Some(status) = far.status.filter(|s| *s != 0) {
        return status;
    }
    let broke = |m: &Option<(String, Result<Duration, String>)>| matches!(m, Some((_, Err(_))));
    if far.failed.is_some() || broke(&far.down) || broke(&far.up) {
        podssh_ssh::EXIT_FAILURE
    } else {
        0
    }
}

/// The words of a destination not reached whose road logged each try
/// already, and gave no line of its own.
const NOT_REACHED: &str = "not reached; each try is said on stderr";

/// The code and the words of a destination not reached, as `podssh ssh`
/// gives the code: 255, but 64 for a target that the relay cannot carry,
/// which is the command line's fault. Never an empty line.
/// A cause on one line: its own lines (a hint under it) joined by "; ".
fn one_line(why: &str) -> String {
    joined(why.lines())
}

/// Lines as one: each after "; ", but after a line that ends its own
/// sentence or clause (".", ";" or ":"), after a space alone, so that no
/// line reads ".;" (T-949).
fn joined<'a>(parts: impl IntoIterator<Item = &'a str>) -> String {
    let mut out = String::new();
    for part in parts.into_iter().map(str::trim).filter(|l| !l.is_empty()) {
        if !out.is_empty() {
            out.push_str(if out.ends_with(['.', ';', ':']) { " " } else { "; " });
        }
        out.push_str(part);
    }
    out
}

fn unreached(not: &NotReached) -> (i32, String) {
    let code = if not.code == EX_USAGE { EX_USAGE } else { podssh_ssh::EXIT_FAILURE };
    // A line of the client can hold its own hint on a second line (the keys
    // that were tried): ping's result is one line, so each part is joined.
    let why = joined(not.lines.iter().flat_map(|l| l.lines()));
    let why = if why.is_empty() { NOT_REACHED.to_string() } else { why };
    (code, why)
}

#[cfg(test)]
mod joined_tests {
    /// A line that ends its sentence is followed by a space, another by
    /// "; ": the line of an unknown host reads "...SSH_ASKPASS). Its ...".
    #[test]
    fn lines_join_with_no_dot_before_a_semicolon() {
        let why =
            "'h' is not a known host, and there is no terminal (and no SSH_ASKPASS).\n  Its ED25519 key fingerprint \
                   is SHA256:x.\n  If that is the right key, re-run";
        let one = super::one_line(why);
        assert!(!one.contains(".;"), "{one}");
        assert!(one.contains("SSH_ASKPASS). Its ED25519"), "{one}");
        assert_eq!(super::one_line("refused\n  the keys tried: a, b"), "refused; the keys tried: a, b");
        assert_eq!(super::one_line("the cause:\n a hint"), "the cause: a hint");
        assert_eq!(super::one_line("\n \n"), "");
    }

    /// The login line names the user where the destination's form puts it.
    #[test]
    fn the_login_is_shown_in_the_form_of_its_destination() {
        assert_eq!(super::login_shown("root", "node://lab"), "node://root@lab");
        assert_eq!(super::login_shown("root", "node://lab/web"), "node://root@lab/web");
        assert_eq!(super::login_shown("u", "127.0.0.1"), "u@127.0.0.1");
        assert_eq!(super::login_shown("u", "iroh:abc"), "u@iroh:abc");
    }
}

/// The cold connects when asked, then log in: the echo and the throughput,
/// or the keys under load in their place.
async fn destination(resolved: &resolve::Resolved, plan: feel::Plan, size: u64, count: usize, log: &Arc<Log>) -> Far {
    let opts = &resolved.options;
    let mut far = Far { destination: login_shown(&opts.user, &opts.destination.host), ..Far::default() };
    if let Some(runs) = plan.connect_runs {
        match cold::runs(resolved, runs, log).await {
            Ok(cold) => far.connect = Some(cold),
            Err(failed) => {
                far.unreached = Some(failed.code);
                far.failed = Some(failed.why);
                return far;
            }
        }
    }
    let started = Instant::now();
    let reached = match feel::reach_as(resolved, plan.lane(), log).await {
        Ok(reached) => reached,
        Err(not) => {
            let (code, why) = unreached(&not);
            far.unreached = Some(code);
            far.failed = Some(why);
            return far;
        }
    };
    let opts = feel::options(resolved, &reached);
    let handles = match podssh_ssh::run::connect_hops(reached.stream, &opts, log).await {
        Ok(handles) => handles,
        Err(e) => {
            far.failed = Some(podssh_ws::text::said(&e));
            return far;
        }
    };
    far.login = Some(started.elapsed());
    let handle = handles.last().expect("the destination");
    if plan.under_load {
        match apart::under_load(handle, resolved, plan, log).await {
            Ok(under) => far.under = Some(under),
            Err(why) => {
                far.status = why.status();
                far.failed = Some(format!("under load: {why}"));
            }
        }
    } else {
        plain(handle, size, count, &mut far).await;
    }
    podssh_ssh::run::disconnect_all(&handles).await;
    drop(handles);
    crate::ssh::transport::settle(reached.layer).await;
    far
}

/// The login as a user writes it: `node://root@lab`, `cf://root@HOST` with a
/// scheme of `://`; `root@host` and `root@iroh:TICKET` else (T-1124).
fn login_shown(user: &str, host: &str) -> String {
    match host.split_once("://") {
        Some((scheme, rest)) => format!("{scheme}://{user}@{rest}"),
        None => format!("{user}@{host}"),
    }
}

/// The plain measures (T-053): the echo, then the throughput down and up.
async fn plain(
    handle: &podssh_ssh::russh::client::Handle<podssh_ssh::handler::Client>,
    size: u64,
    count: usize,
    far: &mut Far,
) {
    match far::echo(handle, count).await {
        Ok(samples) => {
            far.echoes = samples.len();
            far.echo = Summary::of(&samples);
            far.echo_samples = samples;
        }
        Err(why) => {
            far.status = why.status();
            far.failed = Some(format!("echo: {why}"));
        }
    }
    if far.failed.is_none() {
        let (command, result) = far::down(handle, size).await;
        far.status = far.status.or(result.as_ref().err().and_then(far::Failed::status));
        far.down = Some((command, result.map_err(|e| podssh_ws::text::said(&e))));
        let (command, result) = far::up(handle, size).await;
        far.status = far.status.or(result.as_ref().err().and_then(far::Failed::status));
        far.up = Some((command, result.map_err(|e| podssh_ws::text::said(&e))));
    }
}

fn say_leg(leg: &relay::Leg, json: bool, out: &mut dyn Write) {
    if !json {
        let _ = writeln!(out, "{}", leg.line());
    }
}

fn say_far(far: &Far, size: u64, json: bool, out: &mut dyn Write) {
    if json {
        return;
    }
    let mut lines = Vec::new();
    match (&far.login, &far.failed) {
        (Some(login), _) => {
            lines.push(format!("ssh {}: login {:.0} ms", far.destination, login.as_secs_f64() * 1000.0))
        }
        // One line: a cause can carry its hint on a line of its own.
        // The verb is the command's: the failure may be of any step (T-1234).
        (None, Some(why)) => lines.push(format!("ping {}: {}", far.destination, one_line(why))),
        (None, None) => {}
    }
    lines.extend(far.connect.as_ref().and_then(cold::Cold::line));
    if let Some(under) = &far.under {
        lines.extend(under.lines());
    }
    if let Some(echo) = &far.echo {
        lines.push(format!("echo (cat), {} bytes: {}", far.echoes, echo.shown()));
    }
    for (way, measure) in [("down", &far.down), ("up", &far.up)] {
        if let Some((command, result)) = measure {
            lines.push(match result {
                Ok(took) => format!(
                    "{way} ({command}): {} in {:.2} s, {:.1} MiB/s",
                    stats::mib(size),
                    took.as_secs_f64(),
                    size as f64 / 1_048_576.0 / took.as_secs_f64().max(1e-6)
                ),
                Err(why) => format!("{way} ({command}): {why}"),
            });
        }
    }
    if let (Some(_), Some(why)) = (&far.login, &far.failed) {
        lines.push(one_line(why));
    }
    for line in lines {
        let _ = writeln!(out, "{line}");
    }
}

/// One JSON document, in the shape of `doctor --json` (T-049).
fn json(report: &Report, size: u64, count: usize) -> serde_json::Value {
    let ms = |d: &Duration| (d.as_secs_f64() * 1_000_000.0).round() / 1000.0;
    let far = report.far.as_ref().map(|f| {
        let measure = |m: &Option<(String, Result<Duration, String>)>| match m {
            Some((command, Ok(took))) => {
                serde_json::json!({ "command": command, "seconds": took.as_secs_f64(), "bytes": size })
            }
            Some((command, Err(why))) => serde_json::json!({ "command": command, "error": why }),
            None => serde_json::Value::Null,
        };
        serde_json::json!({
            "destination": f.destination,
            "login_ms": f.login.as_ref().map(ms),
            "echo": f.echo.map(|e| e.json_of(&f.echo_samples)),
            "connect": f.connect.as_ref().map(cold::Cold::json),
            "under_load": f.under.as_ref().map(load::UnderLoad::json),
            "down": measure(&f.down),
            "up": measure(&f.up),
            "error": f.failed,
        })
    });
    serde_json::json!({
        "schema": 1,
        "podssh": crate::help::version(),
        "count": count,
        "size": size,
        "relays": report.relays.iter().map(relay::Leg::json).collect::<Vec<_>>(),
        "destination": far,
        "exit": report.code,
    })
}

// A node's roads, each with its time, and the one that answered first
// (T-435); dispatch enters `ping` there.
pub(crate) mod node;
// The roads of each node of a list, as one object.
mod nodes;

// What a user feels (T-660): cold connects, and keys on a beat, idle and
// beside a download on the same connection.
// `verify-access` runs `true` as a cold connect does (T-1077).
pub(crate) mod cold;
mod feel;
mod keys;
mod load;
// `--load-apart`: the download on a second connection, beside the keys' (T-666).
mod apart;

impl PingArgs {
    /// The values of `ping`'s matches. Each id here is a row of
    /// `crate::flags::PING_FLAGS`, so no read panics on a missing id.
    pub fn from_matches(matches: &clap::ArgMatches, refused: Vec<(String, &'static str, &'static str)>) -> PingArgs {
        let one = |id: &str| matches.get_one::<String>(id).cloned();
        PingArgs {
            ssh: SshArgs::from_matches(matches),
            size: one("size"),
            count: one("count"),
            target: one("target"),
            json: matches.get_flag("json"),
            under_load: matches.get_flag("under-load"),
            connect_runs: one("connect-runs"),
            load_apart: matches.get_flag("load-apart"),
            nodes: one("nodes"),
            net: matches.get_flag("net"),
            parallel: one("parallel"),
            timeout: one("timeout"),
            refused,
        }
    }
}
