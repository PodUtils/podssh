//! How a node of the iroh road finds its home relay as it starts (T-1377): a
//! relay that answers `/ping` and refuses the upgrade is passed over, one
//! whose upgrade did not tell gets its dial, relays with no `/ping` are tried
//! together, and a proxy that no relay of the list goes with is a setting.

use std::process::Stdio;
use std::time::{Duration, Instant};

use crate::{command, lines_of, scratch, update_support, wait_for, Node};

/// A relay may serve the public ping and require authorization to upgrade.
#[test]
fn a_public_ping_does_not_hide_a_refused_upgrade() {
    let home = scratch("upgrade-choice");
    let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
    let front = runtime.block_on(update_support::Server::start(&home));
    front.body("/ping", Vec::new());
    front.route("/relay", update_support::Answer::Refuse(401, "authorization required".into()));
    let good = runtime.block_on(pod_iroh::test_relay::spawn(&home)).unwrap();
    let bundle = home.join("bundle.pem");
    let certs = [&front.ca_file, &good.cert].map(|p| std::fs::read_to_string(p).unwrap());
    std::fs::write(&bundle, certs.join("\n")).unwrap();
    let list = format!("{},{}", front.url(), good.url);
    let target = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = target.local_addr().unwrap().to_string();
    let mut child =
        command(&home, &["node", "lab", &addr, "--iroh", "--iroh-relay", &list, "--ca-file", bundle.to_str().unwrap()])
            .env("PODSSH_IROH_UDP", "off")
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
    let lines = lines_of(&mut child);
    let _node = Node(child);
    let at = Instant::now();
    let seen = wait_for(&lines, "online at the iroh relay");
    assert!(at.elapsed() < Duration::from_secs(20));
    assert!(front.was_asked("/relay"));
    assert!(seen.last().unwrap().contains(good.url.as_str()));
    let passed = |line: &&String| line.contains("an iroh relay was passed over: ") && line.contains("HTTP 401");
    assert_eq!(seen.iter().filter(passed).count(), 1, "{seen:#?}");
}

/// Only the upgrade question times out. The endpoint can register with the
/// same relay after the next candidate explicitly refuses the upgrade.
#[test]
fn an_inconclusive_upgrade_still_gets_an_endpoint_dial() {
    let home = scratch("unknown-upgrade");
    let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
    let good = rt.block_on(pod_iroh::test_relay::spawn(&home)).unwrap();
    let refused = rt.block_on(update_support::Server::start(&home));
    refused.body("/ping", Vec::new());
    refused.route("/relay", update_support::Answer::Status(401));
    let gate = rt.block_on(tokio::net::TcpListener::bind("127.0.0.1:0")).unwrap();
    let relays = format!("https://localhost:{},{}", gate.local_addr().unwrap().port(), refused.url());
    let port = good.url.port().unwrap();
    rt.spawn(async move {
        let mut connections = 0;
        while let Ok((mut socket, _)) = gate.accept().await {
            connections += 1;
            let stall = connections == 2;
            tokio::spawn(async move {
                if stall {
                    tokio::time::sleep(Duration::from_secs(8)).await;
                    return;
                }
                let mut backend = tokio::net::TcpStream::connect(("127.0.0.1", port)).await.unwrap();
                let _ = tokio::io::copy_bidirectional(&mut socket, &mut backend).await;
            });
        }
    });
    let ca = home.join("bundle.pem");
    let roots = [good.cert.clone(), refused.ca_file.clone()].map(|p| std::fs::read_to_string(p).unwrap());
    std::fs::write(&ca, roots.join("\n")).unwrap();
    let target = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = target.local_addr().unwrap().to_string();
    let args =
        ["node", "lab", &addr, "--ephemeral-key", "--iroh", "--iroh-relay", &relays, "--ca-file", ca.to_str().unwrap()];
    let mut node = Node(
        command(&home, &args)
            .env("PODSSH_IROH_PKARR", "off")
            .env("PODSSH_IROH_UDP", "off")
            .stderr(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    wait_for(&lines_of(&mut node.0), "online at the iroh relay");
    assert!(refused.was_asked("/relay"));
}

/// iroh's relay dial cannot go through an `https://` proxy: 78, as before
/// T-1377, also for a list of more than one relay, and before any dial.
#[test]
fn a_proxy_that_no_relay_of_the_list_goes_with_is_a_setting() {
    let home = scratch("proxy-setting");
    let target = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = target.local_addr().unwrap().to_string();
    let relays = "https://a.example.test,https://b.example.test";
    let out = command(&home, &["node", "lab", &addr, "--ephemeral-key", "--iroh", "--iroh-relay", relays])
        .env("HTTPS_PROXY", "https://proxy.example.test:3129")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(78), "{err}");
    assert!(err.contains("give an http:// or socks5h:// proxy"), "{err}");
}

/// No relay answers `/ping`: one endpoint takes them all, so a dead first one
/// does not cost the node the time of an endpoint of its own.
#[test]
fn relays_with_no_ping_are_tried_in_one_endpoint() {
    let home = scratch("no-ping");
    let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
    let good = rt.block_on(pod_iroh::test_relay::spawn(&home)).unwrap();
    // Neither says a word at first; the second one passes the later dials on.
    let dead = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let gate = rt.block_on(tokio::net::TcpListener::bind("127.0.0.1:0")).unwrap();
    let port = |at: std::net::SocketAddr| format!("https://localhost:{}", at.port());
    let relays = format!("{},{}", port(dead.local_addr().unwrap()), port(gate.local_addr().unwrap()));
    let to = good.url.port().unwrap();
    rt.spawn(async move {
        let mut held = None;
        while let Ok((mut socket, _)) = gate.accept().await {
            if held.is_none() {
                held = Some(socket);
                continue;
            }
            tokio::spawn(async move {
                let Ok(mut out) = tokio::net::TcpStream::connect(("127.0.0.1", to)).await else { return };
                let _ = tokio::io::copy_bidirectional(&mut socket, &mut out).await;
            });
        }
    });
    let target = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let (addr, ca) = (target.local_addr().unwrap().to_string(), good.cert.to_string_lossy().into_owned());
    let args = ["node", "lab", &addr, "--ephemeral-key", "--iroh", "--iroh-relay", &relays, "--ca-file", &ca];
    let mut child = command(&home, &args)
        .env("PODSSH_IROH_PKARR", "off")
        .env("PODSSH_IROH_UDP", "off")
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let (at, lines) = (Instant::now(), lines_of(&mut child));
    let _node = Node(child);
    let seen = wait_for(&lines, "online at the iroh relay");
    // Two pings of 5 s, then the endpoint; an endpoint for the dead one alone takes 30 s more.
    assert!(at.elapsed() < Duration::from_secs(32), "{:?}", at.elapsed());
    assert_eq!(seen.iter().filter(|line| line.contains("an iroh relay did not answer: ")).count(), 2, "{seen:#?}");
}

/// The proxy setting rules out one relay of the list, and `NO_PROXY` leaves
/// the next one direct: the node takes that one, and `-v` says the first.
#[test]
fn a_relay_that_the_proxy_rules_out_is_passed_over() {
    let home = scratch("proxy-one");
    let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
    let good = rt.block_on(pod_iroh::test_relay::spawn(&home)).unwrap();
    let target = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = target.local_addr().unwrap().to_string();
    let (relays, ca) =
        (format!("https://ruled-out.example.test,{}", good.url), good.cert.to_string_lossy().into_owned());
    let host = good.url.host_str().unwrap().to_string();
    for verbose in [true, false] {
        let args = ["node", "lab", &addr, "--ephemeral-key", "--iroh", "--iroh-relay", &relays, "--ca-file", &ca];
        let mut child = command(&home, &args)
            .args(verbose.then_some("-v"))
            .env("PODSSH_IROH_PKARR", "off")
            .env("PODSSH_IROH_UDP", "off")
            .env("NO_PROXY", &host)
            .env("HTTPS_PROXY", "http+unix:/unused.sock")
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let lines = lines_of(&mut child);
        let _node = Node(child);
        let seen = wait_for(&lines, "online at the iroh relay");
        let said = seen.iter().filter(|line| line.contains("iroh relay passed over: https://ruled-out.example.test"));
        assert_eq!(said.count(), usize::from(verbose), "{seen:#?}");
    }
}
