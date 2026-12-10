//! Each TLS opener of the tree outside the sealed road (T-1285).
//!
//! The sealed road is pod-tls's `ech::open`, which every road takes through
//! pod-ws's `Way::open_tls` (`podssh_ws::client::open_tls_offering`,
//! `open_tls_timed`, `podssh_relay::https_dial`): it seals a hello where the
//! process's ECH asks for it, and under strict it sends no plain hello to a
//! name that was to be sealed. A TLS that a road starts another way sends
//! the name in the clear under each mode, so strict holds only where that
//! road holds it itself. The smee.io road and `doctor`'s TLS reference and
//! Piping Server lines were found sending plain hellos under strict this way
//! (T-1285). This test reads the source of each crate of the tree and lists
//! each call that opens TLS outside that road, with why it may stay; a new
//! one, or one that went, fails it until the table says why.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The calls that open TLS outside the sealed road: a connector of rustls,
/// a TLS over a stream that is open already (pod-tls's `connect_over`,
/// podssh's `tls_over`), and a road's own dial of TLS (`dial::tls`, of
/// pod-piping, pod-derp and pod-opentunnel). A `ClientConfig` alone opens
/// nothing; the connector that takes it does.
const CALLS: [&str; 5] = ["TlsConnector", "connect_over(", "tls_over(", "dial::tls(", "ClientConnection::new"];

/// Each file that holds such a call, the call, how many lines hold it, and
/// why it may stay.
#[rustfmt::skip]
const STAY: &[(&str, &str, usize, &str)] = &[
    ("podssh-cli/src/chat/irc.rs", "connect_over(", 1, "held under strict before any stream by ech::stream_held (T-1282)"),
    ("podssh-cli/src/doctor/address.rs", "connect_over(", 1, "a TLS to an address, which no hello can seal and strict does not hold"),
    ("podssh-cli/src/doctor/diagnosis.rs", "tls_over(", 1, "held under strict by ech::over_held, the line ????; and tls_over holds it too"),
    ("podssh-cli/src/doctor/hop.rs", "tls_over(", 1, "tls_over holds a plain hello under strict (T-1285)"),
    ("podssh-cli/src/doctor/opentunnel.rs", "dial::tls(", 1, "pod-opentunnel's dial: Way::open_tls, the sealed road"),
    ("podssh-cli/src/funnel_opentunnel.rs", "dial::tls(", 1, "pod-opentunnel's dial: Way::open_tls, the sealed road"),
    ("podssh-cli/src/node_derp.rs", "dial::tls(", 1, "podssh_relay::derp::dial::tls: pod-derp's Way::open_tls, the sealed road"),
    ("podssh-cli/src/node_opentunnel.rs", "dial::tls(", 1, "pod-opentunnel's dial: Way::open_tls, the sealed road"),
    ("podssh-cli/src/pinggy_leg.rs", "tls_over(", 1, "tls_over holds a plain hello under strict (T-1285)"),
    ("podssh-cli/src/ssh/derp.rs", "dial::tls(", 1, "podssh_relay::derp::dial::tls: pod-derp's Way::open_tls, the sealed road"),
    ("podssh-relay/src/derp.rs", "dial::tls(", 1, "pod_derp::dial::tls over podssh's way: Way::open_tls, the sealed road"),
    ("podssh-relay/src/pinggy/client.rs", "tls_over(", 1, "a pinned key, a caller's own configuration, which strict lets go plain as on each road"),
    ("podssh-relay/src/quick/edge.rs", "connect_over(", 1, "the quick tunnel's edge with cloudflared's own roots, said once under strict (T-1262)"),
    ("podssh-relay/src/quick/edge_relay.rs", "connect_over(", 1, "the quick tunnel's edge with cloudflared's own roots, said once under strict (T-1262)"),
    ("podssh-relay/src/quick/edge_warp.rs", "connect_over(", 1, "the quick tunnel's edge with cloudflared's own roots, said once under strict (T-1262)"),
    ("podssh-relay/src/strelay/pair.rs", "TlsConnector", 1, "a TLS to a relay's address, which no hello can seal and strict does not hold"),
    ("podssh-ssh/src/run.rs", "tls_over(", 1, "an ssh+tls:// hop: tls_over holds a plain hello under strict (T-1285)"),
    ("podssh-ws/src/frp/dial.rs", "tls_over(", 1, "frp's TLS server: tls_over holds a plain hello under strict (T-1285)"),
    ("podssh-ws/src/tls.rs", "connect_over(", 1, "the opener of a stream that is open; each caller holds strict itself (this table)"),
    ("podssh-ws/src/tls_wrap.rs", "tls_over(", 1, "the hold itself: ech::over_held before pod-tls's tls_over"),
    ("podssh-ws/src/vless_early.rs", "TlsConnector", 1, "early data gives way to the sealed road wherever ECH was asked: ech::asked_for"),
];

/// Whether `call` starts at `at` of `line` as a name of its own: not the end
/// of a longer name (`https_dial::tls(` is the sealed road's).
fn starts_a_name(line: &str, at: usize) -> bool {
    line[..at].chars().next_back().is_none_or(|c| !(c.is_alphanumeric() || c == '_'))
}

/// How many lines of `text` hold `call`, comments aside.
fn lines_with(text: &str, call: &str) -> usize {
    let code = text.lines().filter(|line| !line.trim_start().starts_with("//"));
    code.filter(|line| line.match_indices(call).any(|(at, _)| starts_a_name(line, at))).count()
}

/// The source files of the crates, less their tests, examples and benches,
/// whose calls open TLS for a test's stand-in.
fn sources(dir: &Path, found: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if path.is_dir() {
            if !matches!(name.as_str(), "tests" | "examples" | "benches" | "target") {
                sources(&path, found);
            }
        } else if name.ends_with(".rs") && name != "tests.rs" && !name.ends_with("_tests.rs") {
            found.push(path);
        }
    }
}

#[test]
fn each_tls_opener_outside_the_sealed_road_says_why_it_may_stay() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut files = Vec::new();
    sources(&crates, &mut files);
    assert!(files.len() > 100, "the crates' sources were not found at {}", crates.display());
    let mut seen: BTreeMap<(String, &str), usize> = BTreeMap::new();
    for file in &files {
        let Ok(text) = std::fs::read_to_string(file) else { continue };
        let shown = file.strip_prefix(&crates).unwrap_or(file).to_string_lossy().replace('\\', "/");
        for call in CALLS {
            let n = lines_with(&text, call);
            if n > 0 {
                seen.insert((shown.clone(), call), n);
            }
        }
    }
    let table: BTreeMap<(String, &str), usize> =
        STAY.iter().map(|(file, call, n, _)| (((*file).to_string(), *call), *n)).collect();
    let new: Vec<String> = seen
        .iter()
        .filter(|(key, n)| table.get(*key) != Some(*n))
        .map(|((file, call), n)| format!("{file}: {n} line(s) with {call}"))
        .collect();
    let gone: Vec<String> = table
        .iter()
        .filter(|(key, n)| seen.get(*key) != Some(*n))
        .map(|((file, call), n)| format!("{file}: {n} line(s) with {call}"))
        .collect();
    assert!(
        new.is_empty() && gone.is_empty(),
        "a TLS opener outside the sealed road (podssh_ws::client::open_tls_offering) is new or moved: {new:?}; \
         the table holds what the tree no longer has: {gone:?}. Take the sealed road, or hold a plain hello \
         under strict (podssh_ws::ech::over_held) and say why in STAY"
    );
}

#[test]
fn a_call_is_found_by_its_own_name_and_not_in_a_comment() {
    assert_eq!(lines_with("let d = dial::tls(t, p);\n", "dial::tls("), 1);
    assert_eq!(lines_with("let d = crate::https_dial::tls(t, p, o);\n", "dial::tls("), 0);
    assert_eq!(lines_with("// connect_over(stream)\n    /// tls_over(x)\n", "connect_over("), 0);
    assert_eq!(lines_with("x.tls_over(s)\ny.tls_over(s)\n", "tls_over("), 2);
}
