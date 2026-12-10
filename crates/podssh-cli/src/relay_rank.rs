//! `podssh relay rank` (T-606): each relay host measured on demand from this
//! host, one at a time, and the rank kept in the cache beside the record of
//! failures. The relay's own order (`relay info`) is the edge's estimate and
//! changes from call to call (GitHub #125); this one is measured here. Each
//! probe is a session of `ping`'s relay leg to GitHub's SSH port, never a
//! session's destination (`ping`'s rule), timed from the dial to the
//! upgrade, the token's time left out. Rounds in a new random order each, so
//! that a cold start or the proxy's state falls on no one host each time.
//! Beside each, a probe that dials no target gives the relay's own time to
//! upgrade, so that a line says how much of the time is the target's (T-1176).
//! The rank is kept for each target, beside the ranks of the others (pod-relay's
//! `rank::Entry`), and ordered by pod-relay's `rank::order`.

use std::io::Write;
use std::time::{Duration, Instant};

use podssh_relay::rank::{self, Entry, Figures, Order, Probe, Rank};
use podssh_relay::relay::Relay;
use serde_json::json;

use crate::exitmap::sysexits::EX_UNAVAILABLE;
use crate::relay_cmd::RelayArgs;
use crate::relay_rank_legs as legs;
use crate::relay_settings::Refusal;

// What `--cached` and `podssh status` read of the rank kept.
#[path = "relay_rank_cached.rs"]
mod kept_rank;
pub(crate) use kept_rank::{kept, status_value};

/// The default and the largest `--rounds`.
const ROUNDS: u32 = 3;
const MAX_ROUNDS: u32 = 20;
/// The default and the largest `--count`, the pings of each probe.
const COUNT: u32 = 5;
const MAX_COUNT: u32 = 20;
/// Between two probes: one connection at a time, and no burst.
const PAUSE: Duration = Duration::from_millis(250);
/// The whole run; a host not probed by then is named.
const RUN_LIMIT: Duration = Duration::from_secs(600);
/// The read of `/relays.json` when no pool is cached.
const POOL_STEP: Duration = Duration::from_secs(20);

/// Run `relay rank`; the exit code.
pub fn run(args: &RelayArgs, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    if args.forget && args.cached {
        return Refusal::usage("rank: --cached reads the rank kept and --forget removes it; give one")
            .report("relay", err);
    }
    if args.forget {
        // --forget removes each rank, so a flag that picks or measures one
        // would be taken and ignored (T-1281).
        for (given, flag) in [
            (args.target.is_some(), "--target"),
            // The rank is kept for the default list, so hosts named here
            // would be taken and ignored too (T-1290).
            (args.relay_host.is_some(), "--relay-host"),
            (args.relay_addr.is_some(), "--relay-addr"),
            (args.rounds.is_some(), "--rounds"),
            (args.count.is_some(), "--count"),
        ] {
            if given {
                let why =
                    format!("rank: {flag} names what a probe reaches or measures; --forget removes the rank of each target");
                return Refusal::usage(why).report("relay", err);
            }
        }
        // What was there, said before it goes (T-1017): a second --forget
        // has nothing to forget.
        let had = kept(rank::load()).is_some();
        rank::forget();
        let said = match had {
            true => "the rank kept of each target is forgotten",
            false => "no rank is kept; nothing is forgotten",
        };
        let _ = writeln!(err, "podssh relay rank: {said}");
        if let Some(note) = kept_rank::passed_over() {
            let _ = writeln!(err, "podssh relay rank: {note}; --forget leaves it");
        }
        if args.json {
            let _ = writeln!(out, "{}", json!({ "schema": 1, "podssh": crate::help::version(), "forgotten": had }));
        }
        return 0;
    }
    if args.cached {
        // The rank of the target named, else the default target's, else the newest.
        let named = match &args.target {
            Some(_) => match target_of(args) {
                Ok((host, port)) => Some(podssh_ws::dial::authority(&host, port)),
                Err(refusal) => return refusal.report("relay", err),
            },
            None => None,
        };
        return kept_rank::cached(named.as_deref(), args.json, out, err);
    }
    match plan(args, err) {
        Ok(plan) => measure(&plan, args.json, out, err),
        Err(refusal) => refusal.report("relay", err),
    }
}

/// What a run of `rank` measures, with what.
struct Plan {
    hosts: Vec<Relay>,
    named: bool,
    trust: podssh_ws::Trust,
    target: (String, u16),
    rounds: u32,
    count: u32,
}

/// `--NAME N`, from 1 to `max`, else `default`.
fn number(value: Option<&str>, name: &str, default: u32, max: u32) -> Result<u32, Refusal> {
    let Some(value) = value else { return Ok(default) };
    match value.trim().parse::<u32>() {
        Ok(n) if (1..=max).contains(&n) => Ok(n),
        _ => Err(Refusal::usage(format!("rank: {name} {value:?}: a number from 1 to {max}"))),
    }
}

/// The flags read and checked, before anything connects; the hosts: those
/// named, else the default host and each host of its pool, the pool read
/// once first when none is cached.
fn plan(args: &RelayArgs, err: &mut dyn Write) -> Result<Plan, Refusal> {
    let rounds = number(args.rounds.as_deref(), "--rounds", ROUNDS, MAX_ROUNDS)?;
    let count = number(args.count.as_deref(), "--count", COUNT, MAX_COUNT)?;
    let target = target_of(args)?;
    let (relays, trust) = crate::relay_diag::settings(args)?;
    if relays.explicit {
        return Ok(Plan { hosts: relays.hosts, named: true, trust, target, rounds, count });
    }
    let primary = relays.primary().clone();
    if podssh_relay::pool::cached(&primary.host).is_none() {
        let refreshed = crate::relay_cmd::block_on(podssh_relay::pool::refresh(
            &primary,
            &primary.host,
            &trust,
            &podssh_ws::ProxyChoice::FromEnvironment,
            POOL_STEP,
        ))?;
        if let Err(why) = refreshed {
            // The hosts of the default list still rank: the seed's.
            let _ = writeln!(
                err,
                "podssh relay rank: the pool of {} was not read ({why}); its known hosts rank",
                primary.host
            );
        }
    }
    let mut hosts = vec![primary.clone()];
    for host in podssh_relay::pool::alternates(&primary.host) {
        if let Ok(relay) = podssh_relay::relay::parse_relay(&host) {
            if !hosts.contains(&relay) {
                hosts.push(relay);
            }
        }
    }
    Ok(Plan { hosts, named: false, trust, target, rounds, count })
}

/// `--target HOST:PORT`, else `ping`'s reference, GitHub's SSH port.
fn target_of(args: &RelayArgs) -> Result<(String, u16), Refusal> {
    match &args.target {
        Some(t) => crate::proxy::parse_target(Some(t), None)
            .map_err(|why| Refusal::usage(format!("rank: --target {t}: {why}"))),
        None => Ok((crate::ping::relay::REFERENCE.0.to_string(), crate::ping::relay::REFERENCE.1)),
    }
}

/// The target of a rank with no `--target`, `github.com:22`: the one whose
/// entry `status`, `doctor` and `relay info` read, as they have no target.
pub(crate) fn reference_target() -> String {
    podssh_ws::dial::authority(crate::ping::relay::REFERENCE.0, crate::ping::relay::REFERENCE.1)
}

/// The entry that orders a run of the default list to `target`, with whose
/// target it is: its own, else the newest that holds (pod-relay's
/// `Rank::for_target`), never one of hosts that the user named.
pub(crate) fn ordering<'a>(kept: &'a Rank, target: &str, egress: &str, now: i64) -> Option<(Order, String, &'a Entry)> {
    let (which, entry) = kept.for_target(target, now, egress).filter(|(_, e)| !e.named)?;
    let ranked = kept.by_target.iter().find(|(_, e)| std::ptr::eq(*e, entry)).map(|(t, _)| t.clone())?;
    Some((which, ranked, entry))
}

/// The indexes `0..n` in a random order (Fisher and Yates).
fn shuffled(n: usize) -> Vec<usize> {
    let mut order: Vec<usize> = (0..n).collect();
    for i in (1..n).rev() {
        let j = (rand::random::<u64>() % (i as u64 + 1)) as usize;
        order.swap(i, j);
    }
    order
}

/// The probe of one leg of `ping`: opened once the relay answered the
/// upgrade, which it does once it reached the target, as a session's race
/// decides; a ping that failed after it leaves the ping's figure out, not
/// the open. A background probe (T-608) is one too.
pub(crate) fn probe_of(leg: &crate::ping::relay::Leg) -> Probe {
    let ms = |d: &Duration| d.as_secs_f64() * 1000.0;
    let open = match (&leg.connect, &leg.tls, &leg.upgrade) {
        (Some((_, c)), Some(t), Some(u)) => Some(ms(c) + ms(t) + ms(u)),
        _ => None,
    };
    let ping = crate::ping::stats::Summary::of(&leg.pings).map(|s| s.p50);
    match open {
        Some(open) => Probe { open_ms: Some(open), ping_ms: ping, ..Probe::default() },
        None => Probe { why: Some(leg.failed.clone().unwrap_or_else(|| "no session".into())), ..Probe::default() },
    }
}

/// The egress of this run, as the rank keeps it: the proxy that the first
/// host goes through, by its digest, or direct.
fn egress_of(host: &Relay) -> String {
    match podssh_ws::dial::proxy_from_env(&host.host) {
        Ok(Some(proxy)) => rank::egress(Some((&proxy.host, proxy.port))),
        _ => rank::egress(None),
    }
}

fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

/// The rounds of probes, the rank, its file and its lines.
fn measure(plan: &Plan, json: bool, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let target = (plan.target.0.as_str(), plan.target.1);
    let shown_target = podssh_ws::dial::authority(target.0, target.1);
    // Each host's probes, each with its round of the legs where both
    // sessions opened and the target spoke.
    let mut probes: Vec<Vec<Probe>> = vec![Vec::new(); plan.hosts.len()];
    let mut not_probed = 0usize;
    let work = async {
        let deadline = Instant::now() + RUN_LIMIT;
        for round in 1..=plan.rounds {
            for i in shuffled(plan.hosts.len()) {
                let host = &plan.hosts[i];
                let left = deadline.saturating_duration_since(Instant::now());
                if left.is_zero() {
                    not_probed += 1;
                    continue;
                }
                // A session that the relay answers with no dial of the target
                // (`?dial=lazy`): its upgrade is the relay's alone.
                let lazy = podssh_relay::rank_auto::LAZY;
                let leg = crate::ping::relay::leg_with(host, &plan.trust, target, lazy, legs::CLIENT_PINGS);
                let none = match tokio::time::timeout(left, leg).await {
                    Ok(leg) => upgrade_of(&leg),
                    Err(_) => Err("the run's 10 minutes passed".into()),
                };
                tokio::time::sleep(PAUSE).await;
                let left = deadline.saturating_duration_since(Instant::now());
                let leg = crate::ping::relay::leg_to_first_byte(host, &plan.trust, target, plan.count as usize);
                let (mut probe, up) = match tokio::time::timeout(left, leg).await {
                    Ok(leg) => (probe_of(&leg), first_of(&leg)),
                    Err(_) => (Probe { why: Some("the run's 10 minutes passed".into()), ..Probe::default() }, None),
                };
                let _ = writeln!(err, "{}", probe_line(round, plan.rounds, host, &probe, up, &none));
                if let (Ok(lazy), Some((pre, first, full))) = (&none, up) {
                    probe.round = Some(legs::round_of(pre, first, *lazy, full));
                }
                probes[i].push(probe);
                tokio::time::sleep(PAUSE).await;
            }
        }
    };
    if let Err(refusal) = crate::relay_cmd::block_on(work) {
        return refusal.report("relay", err);
    }
    let figures: Vec<Figures> = plan
        .hosts
        .iter()
        .zip(&probes)
        .map(|(host, p)| rank::figures(&podssh_ws::dial::authority(&host.host, host.port), p))
        .collect();
    let now = now_ms();
    let made = Entry {
        made_ms: now,
        rounds: plan.rounds,
        named: plan.named,
        hosts: rank::order(figures),
        source: rank::ON_DEMAND.to_string(),
        partial: false,
    };
    let egress = egress_of(&plan.hosts[0]);
    let opened = made.first().is_some();
    // A run in which no host opened says nothing of the hosts that the rank
    // kept: it stays (T-1217), where this run took its place.
    let kept = match opened {
        true => rank::save(&with_entry(rank::load(), &egress, &shown_target, made.clone(), now)).map(|_| true),
        false => Ok(false),
    };
    if json {
        let mut doc = rank_json(&made, &shown_target, &egress, now);
        doc["not_probed"] = json!(not_probed);
        doc["kept"] = json!(matches!(kept, Ok(true)));
        let _ = writeln!(out, "{doc}");
    } else {
        for line in rank_lines(&made) {
            let _ = writeln!(out, "{line}");
        }
    }
    if not_probed > 0 {
        let _ = writeln!(err, "podssh relay rank: {not_probed} probes not made: the run's 10 minutes passed");
    }
    match &kept {
        Ok(true) => {
            let hours = rank::HOLDS.as_secs() / 3600;
            let said = format!("kept in the cache; it holds {hours} h for this egress, to {shown_target}");
            let _ = writeln!(err, "podssh relay rank: {said}");
        }
        Ok(false) => {
            let _ = writeln!(err, "podssh relay rank: not kept, as no host opened; the rank kept before stays");
        }
        Err(why) => {
            let _ = writeln!(err, "podssh relay rank: not kept: {why}");
        }
    }
    if opened {
        0
    } else {
        let _ = writeln!(err, "podssh relay rank: no relay host opened a session");
        EX_UNAVAILABLE
    }
}

/// The rank of the file with `entry` for `target`: the file's other targets
/// stay where it is of this egress; the samples of the races (T-607) and when
/// the last background rank was made (T-608) stay in any case.
fn with_entry(old: Option<Rank>, egress: &str, target: &str, entry: Entry, now: i64) -> Rank {
    let mut made = match old {
        Some(old) if old.is_for(egress) => old,
        old => {
            let (samples, background_ms) = old.map(|o| (o.samples, o.background_ms)).unwrap_or_default();
            Rank { schema: rank::SCHEMA, egress: egress.to_string(), samples, background_ms, ..Rank::default() }
        }
    };
    made.put(target, entry, now);
    made
}

/// The upgrade of a leg that opened, in ms, or why it did not open.
fn upgrade_of(leg: &crate::ping::relay::Leg) -> Result<f64, String> {
    match (&leg.upgrade, &leg.failed) {
        (Some(up), _) => Ok(up.as_secs_f64() * 1000.0),
        (None, why) => Err(why.clone().unwrap_or_else(|| "no session".into())),
    }
}

/// Of a leg whose target spoke first: its connect and TLS, its time from the
/// connect to the target's first byte, and its upgrade, in ms.
fn first_of(leg: &crate::ping::relay::Leg) -> Option<(f64, f64, f64)> {
    let ms = |d: &Duration| d.as_secs_f64() * 1000.0;
    match (&leg.connect, &leg.tls, &leg.first_byte, &leg.upgrade) {
        (Some((_, c)), Some(t), Some(f), Some(u)) => Some((ms(c) + ms(t), ms(f), ms(u))),
        _ => None,
    }
}

/// `rank 2/3 HOST: open 312 ms (first byte 520 ms, upgrade with no target
/// 40 ms), ping p50 41 ms`, or why it failed; the failure of the session
/// with no target is said in the brackets.
fn probe_line(
    round: u32,
    rounds: u32,
    host: &Relay,
    probe: &Probe,
    first: Option<(f64, f64, f64)>,
    none: &Result<f64, String>,
) -> String {
    let name = podssh_ws::dial::authority(&host.host, host.port);
    let first = first.map(|(_, f, _)| format!("first byte {f:.0} ms, ")).unwrap_or_default();
    let near = match none {
        Ok(n) => format!(" ({first}upgrade with no target {n:.0} ms)"),
        Err(why) => format!(" ({first}with no target: {why})"),
    };
    match (probe.open_ms, &probe.why) {
        (Some(open), None) => {
            let ping = probe.ping_ms.map(|p| format!(", ping p50 {p:.0} ms")).unwrap_or_default();
            format!("rank {round}/{rounds} {name}: open {open:.0} ms{near}{ping}")
        }
        (_, why) => format!("rank {round}/{rounds} {name}: {}{near}", why.as_deref().unwrap_or("no session")),
    }
}

fn ms(value: Option<f64>) -> String {
    value.map_or_else(|| "-".into(), |v| format!("{v:.0}"))
}

/// The lines of a rank, best first, each with its legs where they were
/// measured.
pub(crate) fn rank_lines(made: &Entry) -> Vec<String> {
    let mut lines = Vec::new();
    for (i, h) in made.hosts.iter().enumerate() {
        let why = h.why.as_deref().map(|w| format!("; {w}")).unwrap_or_default();
        lines.push(format!(
            "{:>2} {}: opened {} of {}, open p50 {} ms, p95 {} ms{}, ping p50 {} ms{why}",
            i + 1,
            h.host,
            h.opened,
            h.tries,
            ms(h.open_p50_ms),
            ms(h.open_p95_ms),
            legs::words(h),
            ms(h.ping_p50_ms)
        ));
    }
    lines
}

/// The rank of `target` as one JSON object; `egress` is the file's.
pub(crate) fn rank_json(made: &Entry, target: &str, egress: &str, now: i64) -> serde_json::Value {
    let mut doc = json!({
        "schema": 1,
        "podssh": crate::help::version(),
        "made_ms": made.made_ms,
        "age_s": made.age(now).map(|a| a.as_secs()),
        "egress": egress,
        "target": target,
        "rounds": made.rounds,
        "named": made.named,
        "source": source(made),
        "partial": made.partial,
        "basis": legs::basis_word(made),
        "hosts": made.hosts,
    });
    legs::null_legs(&mut doc);
    doc
}

/// Who made a rank: `relay rank`, or `background` (T-608).
fn source(made: &Entry) -> &'static str {
    if made.background() {
        rank::BACKGROUND
    } else {
        rank::ON_DEMAND
    }
}

/// `12 min ago`, `3 h ago`.
pub(crate) fn ago(age: Duration) -> String {
    let s = age.as_secs();
    match s {
        0..=119 => format!("{s} s ago"),
        120..=7199 => format!("{} min ago", s / 60),
        _ => format!("{} h ago", s / 3600),
    }
}

#[cfg(test)]
#[path = "relay_rank_tests.rs"]
mod tests;
