//! What `podssh relay rank --cached` and `podssh status` read of the rank
//! kept, with no connection. The file keeps a rank for each target (pod-relay's
//! `rank::Entry`); each of them shows one: that of `--target`, else that of
//! `github.com:22`, the target of a run with no `--target`, else the newest.

use std::io::Write;

use pod_core::files::read_trusted;
use podssh_relay::rank::{self, Entry, Rank};
use podssh_relay::relay::Relay;
use serde_json::json;

use super::{ago, egress_of, now_ms, rank_json, rank_lines, reference_target, source};

/// A rank that the file holds: its entries with hosts and a time they were
/// made; none when no entry remains. A file of the samples alone, or of
/// another form whose fields all fell to their defaults, holds none (T-1017).
pub(crate) fn kept(rank: Option<Rank>) -> Option<Rank> {
    let mut rank = rank?;
    rank.by_target.retain(|_, e| !e.hosts.is_empty() && e.made_ms > 0);
    (!rank.by_target.is_empty()).then_some(rank)
}

/// The word for a rank file that the cache holds and podssh passes over: a
/// link, another user's, or readable by others (mode 0644), as each other
/// file of the cache is said (T-1290). `None` when no such file is there.
pub(crate) fn passed_over() -> Option<String> {
    let dirs = crate::context::cache().read_dirs();
    let passed = |p: &std::path::PathBuf| std::fs::symlink_metadata(p).is_ok() && read_trusted(p).is_none();
    let path = dirs.iter().map(|d| d.join(rank::FILE)).find(passed)?;
    Some(format!(
        "{} is passed over: it is a link, another user's, or readable by others; fix its mode to 0600, or remove it",
        path.display()
    ))
}

/// The entry shown of `kept`, with its target: that of `target`, else with
/// none named that of [`reference_target`], else the newest.
fn shown<'a>(kept: &'a Rank, target: Option<&str>) -> Option<(&'a str, &'a Entry)> {
    let of = |t: &str| kept.by_target.iter().find(|(k, _)| k.eq_ignore_ascii_case(t)).map(|(k, e)| (k.as_str(), e));
    match target {
        Some(t) => of(t),
        None => of(&reference_target())
            .or_else(|| kept.by_target.iter().max_by_key(|(_, e)| e.made_ms).map(|(k, e)| (k.as_str(), e))),
    }
}

/// The targets of the ranks kept, the newest first.
fn targets(kept: &Rank) -> Vec<&str> {
    let mut all: Vec<(&String, &Entry)> = kept.by_target.iter().collect();
    all.sort_by_key(|(_, e)| std::cmp::Reverse(e.made_ms));
    all.into_iter().map(|(t, _)| t.as_str()).collect()
}

/// The egress of this host now, as a run of the default list goes out.
fn here() -> String {
    egress_of(&Relay { host: podssh_relay::relay::default_relay_host().to_string(), port: 443 })
}

/// Whether `entry` of `kept` holds here now: of this form and egress, and
/// younger than pod-relay's `rank::HOLDS`.
fn holds(kept: &Rank, entry: &Entry, here: &str, now: i64) -> bool {
    kept.is_for(here) && entry.holds(now)
}

/// `--cached`: the rank kept of one target, its age and whether it holds for
/// this egress, with no connection.
pub(super) fn cached(target: Option<&str>, json: bool, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let kept = kept(rank::load());
    let found = kept.as_ref().and_then(|k| shown(k, target).map(|one| (k, one)));
    let Some((kept, (ranked, entry))) = found else {
        // Nothing was asked of a host, so 69 is not its word; as `--forget` does, 0 (T-1219).
        let none = match target {
            Some(t) => format!("no rank of {t} is kept; `podssh relay rank --target {t}` measures and keeps one"),
            None => "no rank is kept; `podssh relay rank` measures and keeps one".to_string(),
        };
        let _ = writeln!(err, "podssh relay rank: {none}");
        if let Some(note) = passed_over() {
            let _ = writeln!(err, "podssh relay rank: {note}");
        }
        if json {
            let _ = writeln!(out, "null");
        }
        return 0;
    };
    let (now, here) = (now_ms(), here());
    let holds = holds(kept, entry, &here, now);
    if json {
        let mut doc = rank_json(entry, ranked, &kept.egress, now);
        doc["this_egress"] = json!(kept.egress == here);
        doc["holds"] = json!(holds);
        doc["targets"] = json!(targets(kept));
        let _ = writeln!(out, "{doc}");
        return 0;
    }
    let age = entry.age(now).map_or_else(|| "later than this host's clock says it is now".into(), ago);
    let whose = if kept.egress == here { "this egress" } else { "another egress" };
    let state = if holds { "it holds" } else { "it no longer holds; `podssh relay rank` measures again" };
    let by = match (entry.background(), entry.partial) {
        (true, true) => " in a session's background, of part of its hosts so far",
        (true, false) => " in a session's background",
        _ => "",
    };
    let (n, basis) = (entry.hosts.len(), crate::relay_rank_legs::basis_word(entry));
    let _ = writeln!(out, "rank of {n} hosts to {ranked} by the {basis}, made {age}{by}, for {whose}: {state}");
    for line in rank_lines(entry) {
        let _ = writeln!(out, "{line}");
    }
    let others: Vec<&str> = targets(kept).into_iter().filter(|t| *t != ranked).collect();
    if !others.is_empty() {
        let _ = writeln!(err, "podssh relay rank: also kept, the ranks to {}; --target names one", others.join(", "));
    }
    0
}

/// The rank kept, for `podssh status` (T-606), with no connection: that of
/// [`reference_target`], else the newest; its age, whether it is of this
/// egress and still holds, its first host that opened, how many it ranks,
/// and how many targets have a rank; null with none.
pub(crate) fn status_value() -> serde_json::Value {
    let Some(kept) = kept(rank::load()) else { return serde_json::Value::Null };
    let Some((ranked, entry)) = shown(&kept, None) else { return serde_json::Value::Null };
    let (now, here) = (now_ms(), here());
    json!({
        "age_s": entry.age(now).map(|a| a.as_secs()),
        "this_egress": kept.egress == here,
        "holds": holds(&kept, entry, &here, now),
        // A rank of hosts that the user named orders no run of the default
        // list, which `doctor` says as "none holds" (T-1281).
        "orders_runs": holds(&kept, entry, &here, now) && !entry.named,
        "named": entry.named,
        "target": ranked,
        "source": source(entry),
        "partial": entry.partial,
        "first": entry.first().map(|h| h.host.clone()),
        "hosts": entry.hosts.len(),
        "targets": kept.by_target.len(),
    })
}
