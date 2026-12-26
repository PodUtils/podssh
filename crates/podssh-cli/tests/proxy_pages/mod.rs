//! A proxy's answer in each command's lines (T-1274), one rule for it at
//! CONNECT and at the upgrade: no markup is echoed, a page of markup is
//! said as a page of the proxy's, a proxy's words in plain text stay on one
//! line, and the relay is never blamed. At CONNECT, a proxy of the test
//! (`refusing_proxy`) answers 403 or 405 with a page of HTML or with plain
//! text: `ssh`, `proxy`, `pipe` and `doctor`, each with its code as the
//! manual gives it (`proxy` and `pipe` 77 for a proxy's 403, 69 for its
//! 405). At the upgrade, the bench's proxy ends TLS for the relay's name
//! and refuses the upgrade with a page of HTML: `ping` and `relay rank`
//! say the way's line, as every other command does (T-1258). Where the
//! CONNECT names the target, not the relay, the same rule holds
//! (T-1286): `ssh --direct` and `ssh --forwarder`.

use crate::http_road_cli_support::{echo_target, run, Bench};
use crate::refusing_proxy::refusing_proxy_with;
use crate::throughput_harness::{command_in, Session};

/// A page of a company's proxy on one line, as the tester's was.
const PAGE: &str = "<!DOCTYPE html><html><head><title>Blocked</title><script>track()</script></head>\
                    <body><h1>Access denied by corporate proxy</h1></body></html>";
/// A proxy's own words in plain text.
const PLAIN: &str = "not on the egress allowlist";
/// The relay's name, which no proxy of the test lets through.
const HOST: &str = "relay-a.test:443";
/// A throwaway token of the test, which no relay ever reads: with it the
/// run fails at the session's CONNECT, whose code the manual gives.
const TOKEN: &str = "proxy-pages-test-token-0123456789";

/// No word of a page in `said`, and no line that blames the relay.
fn no_page_and_no_relay_blamed(row: &str, said: &str) {
    for mark in ["<!DOCTYPE", "<script", "<html", "<body", "track()"] {
        assert!(!said.contains(mark), "{row}: {mark} echoed: {said}");
    }
    for blame in ["the relay refused the session", "the relay's policy does not allow"] {
        assert!(!said.contains(blame), "{row}: the relay blamed: {said}");
    }
}

#[test]
fn a_proxy_s_refusal_of_connect_is_said_with_no_markup_in_each_command() {
    let s = Session::start("proxy-pages-connect");
    // (status, reason, type, body, what the line keeps after the status)
    let page = format!("({})", podssh_ws::text::PROXY_PAGE);
    let answers: [(u16, &str, &str, &str, String); 4] = [
        (403, "Forbidden", "text/html", PAGE, format!("403 Forbidden {page}")),
        (405, "Method Not Allowed", "text/html", PAGE, format!("405 Method Not Allowed {page}")),
        (403, "Forbidden", "text/plain", PLAIN, format!("403 Forbidden: {PLAIN}")),
        (405, "Method Not Allowed", "text/plain", PLAIN, format!("405 Method Not Allowed: {PLAIN}")),
    ];
    // (command, its words, its code for a 403 and for a 405, whether it
    // runs with a page alone: doctor's run is long, and its lines take the
    // same rule as each other command's)
    let commands: [(&str, Vec<&str>, i32, i32, bool); 4] = [
        ("ssh", vec!["ssh", "--relay-host", HOST, "-o", "BatchMode=yes", "git@127.0.0.1", "true"], 255, 255, false),
        ("proxy", vec!["proxy", "--relay-host", HOST, "127.0.0.1", "22"], 77, 69, false),
        ("pipe", vec!["pipe", "--relay-host", HOST, "stdio", "relay:127.0.0.1:22"], 77, 69, false),
        ("doctor", vec!["doctor", "--relay-host", HOST, "--jobs", "1"], 1, 1, true),
    ];
    for (name, args, on_403, on_405, pages_only) in &commands {
        for (status, reason, kind, body, kept) in &answers {
            if *pages_only && *body != PAGE {
                continue;
            }
            let row = format!("{name}, {status} {kind}");
            let (proxy, seen) = refusing_proxy_with(*status, reason, kind, body);
            let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
            let mut cmd = command_in(&s.home, &args);
            for var in crate::throughput_harness::PROXY_VARS {
                cmd.env_remove(var);
            }
            for var in ["PODSSH_RELAY", "PODSSH_RELAY_ADDR", "PODSSH_LEASE_FILE", "SSL_CERT_FILE"] {
                cmd.env_remove(var);
            }
            let url = format!("http://127.0.0.1:{proxy}");
            cmd.env("HTTPS_PROXY", &url).env("https_proxy", &url).env("PODSSH_RELAY_TOKEN", TOKEN);
            // The relay's roads alone: none that a refused CONNECT would
            // leave for another party's.
            for var in ["PODSSH_CLEARTEXT", "PODSSH_DIRECT", "PODSSH_LAST_RESORT", "PODSSH_FORWARDER_FALLBACK"] {
                cmd.env(var, "no");
            }
            cmd.env("PODSSH_QUIC", "no").env("PODSSH_RELAY_LAYER", "no").env("PODSSH_HTTP_ROAD", "no");
            let ran = run(cmd, Vec::new());
            let said = format!("{}{}", String::from_utf8_lossy(&ran.out), ran.err);
            let code = if *status == 403 { *on_403 } else { *on_405 };
            assert_eq!(ran.code, Some(code), "{row}: {said}");
            no_page_and_no_relay_blamed(&row, &said);
            assert!(said.contains(kept.as_str()), "{row}: the proxy's answer as the rule says: {said}");
            assert!(!said.contains(TOKEN), "{row}: no token in a line: {said}");
            let seen = seen.lock().unwrap().clone();
            assert!(seen.iter().any(|line| line.contains(HOST)), "{row}: the CONNECT went to the proxy: {seen:?}");
        }
    }
}

#[test]
fn a_proxy_s_page_at_the_upgrade_is_the_way_s_in_ping_and_relay_rank() {
    let bench = Bench::start_paged("proxy-pages-upgrade", PAGE);
    let target = format!("127.0.0.1:{}", echo_target());
    let page = podssh_ws::text::PROXY_PAGE;
    let way = format!("the way refused the WebSocket upgrade with {page} (HTTP 403), not the relay's");
    let commands: [(&str, Vec<&str>, Vec<&str>); 2] = [
        ("ping", vec!["ping"], vec!["--count", "1", "--target", &target]),
        ("relay rank", vec!["relay", "rank"], vec!["--rounds", "1", "--count", "1", "--target", &target]),
    ];
    for (name, head, tail) in commands {
        let mut args: Vec<String> = head.iter().map(|a| a.to_string()).collect();
        args.extend(bench.relay_flags());
        args.extend(tail.iter().map(|a| a.to_string()));
        let ran = run(bench.podssh(&args, None), Vec::new());
        let said = format!("{}{}", String::from_utf8_lossy(&ran.out), ran.err);
        // No relay host opened a session: 69, as before.
        assert_eq!(ran.code, Some(69), "{name}: {said}");
        no_page_and_no_relay_blamed(name, &said);
        assert!(said.contains(&way), "{name}: the way's line: {said}");
    }
    assert!(bench.seen.upgrades.load(std::sync::atomic::Ordering::SeqCst) > 0, "the proxy refused an upgrade");
}

#[test]
fn a_proxy_s_page_where_the_connect_names_the_target_is_said_as_a_page() {
    let s = Session::start("proxy-pages-target");
    let page = format!("403 Forbidden ({})", podssh_ws::text::PROXY_PAGE);
    // (row, the words after `ssh`, the line that names the road)
    let rows: [(&str, Vec<&str>, &str); 2] = [
        ("direct", vec!["--direct"], "target.test:22"),
        ("forwarder", vec!["--forwarder", "wss://f.test/?host={host}&port={port}"], "the forwarder"),
    ];
    for (row, words, road) in rows {
        let (proxy, seen) = refusing_proxy_with(403, "Forbidden", "text/html", PAGE);
        let mut args: Vec<String> = vec!["ssh".into()];
        args.extend(words.iter().map(|w| w.to_string()));
        // A name, which the proxy is given: an address of the loopback goes round it.
        args.extend(["-o", "BatchMode=yes", "git@target.test", "true"].map(String::from));
        let mut cmd = command_in(&s.home, &args);
        for var in crate::throughput_harness::PROXY_VARS {
            cmd.env_remove(var);
        }
        let url = format!("http://127.0.0.1:{proxy}");
        cmd.env("HTTPS_PROXY", &url).env("https_proxy", &url);
        for var in ["PODSSH_CLEARTEXT", "PODSSH_LAST_RESORT", "PODSSH_FORWARDER_FALLBACK"] {
            cmd.env(var, "no");
        }
        let ran = run(cmd, Vec::new());
        let said = format!("{}{}", String::from_utf8_lossy(&ran.out), ran.err);
        no_page_and_no_relay_blamed(row, &said);
        assert!(said.contains(road) && said.contains(&page), "{row}: the road's line with a page said: {said}");
        assert!(!seen.lock().unwrap().is_empty(), "{row}: the CONNECT went to the proxy");
    }
}

/// T-1287: through a proxy that refuses each CONNECT, a run of the default
/// relay that no road carried ends on its failure, not on the announcement of
/// the last road tried; and `doctor` says of ECH that nothing was measured, as
/// no hello went. The proxy lets nothing out.
#[test]
fn a_run_that_nothing_carried_ends_on_its_failure_and_doctor_measured_no_ech() {
    let s = Session::start("proxy-pages-end");
    let (proxy, seen) = refusing_proxy_with(403, "Forbidden", "text/html", PAGE);
    let url = format!("http://127.0.0.1:{proxy}");
    let ran = |words: &[&str]| {
        let args: Vec<String> = words.iter().map(|w| w.to_string()).collect();
        let mut cmd = command_in(&s.home, &args);
        for var in crate::throughput_harness::PROXY_VARS {
            cmd.env_remove(var);
        }
        for var in ["PODSSH_LAST_RESORT", "PODSSH_ECH", "PODSSH_RELAY", "PODSSH_SETTINGS"] {
            cmd.env_remove(var);
        }
        cmd.env("HTTPS_PROXY", &url).env("https_proxy", &url);
        run(cmd, Vec::new())
    };
    let ssh = ran(&["ssh", "-o", "BatchMode=yes", "git@target.test", "true"]);
    let last = ssh.err.lines().rfind(|l| !l.trim().is_empty()).unwrap_or_default();
    assert!(last.contains("the session to target.test:22 was not carried: "), "the last line: {last}\n{}", ssh.err);
    assert!(ssh.err.contains("public VLESS or Trojan node"), "the round of the nodes ran: {}", ssh.err);
    let doctor = ran(&["doctor", "--quick"]);
    let said = String::from_utf8_lossy(&doctor.out).into_owned();
    let ech = said.lines().find(|l| l.contains("not measured: no connection to"));
    assert!(ech.is_some_and(|l| l.contains("????") && l.contains("ech")), "{said}");
    assert!(!seen.lock().unwrap().is_empty(), "the CONNECTs went to the proxy");
}
