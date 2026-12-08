//! iroh's relay protocol at podssh's relay role (T-720), against clients of
//! n0's own code (iroh-relay's `ClientBuilder`, the client that each iroh
//! endpoint runs), on the loopback over plain TCP, as the role serves each
//! request behind its TLS: two clients meet and carry 1 MiB each way; of
//! three, a datagram reaches the key that it names alone; the probes answer
//! as iroh-relay's server answers; and a role that mints for a list admits
//! its keys alone. Its own binary: the road is turned on for the process.
#![cfg(feature = "iroh-serve")]

mod meet_support;

use iroh_base::{EndpointId, RelayUrl};
use iroh_relay::client::Client;
use iroh_relay::protos::relay::RelayToClientMsg;
use meet_support::{client, id, meet, role, send, HELLO, LIMIT};
use n0_future::StreamExt;
use podssh_relay::identity::Identity;
use podssh_relay::serve::keys::List;
use podssh_relay::serve::Mint;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

/// The next datagram of `client` past the hellos: its sender and its bytes.
async fn datagram(client: &mut Client) -> (EndpointId, Vec<u8>) {
    loop {
        match tokio::time::timeout(LIMIT, client.next()).await.expect("a datagram in time") {
            Some(Ok(RelayToClientMsg::Datagrams { remote_endpoint_id, datagrams })) => {
                if datagrams.contents.as_ref() != HELLO {
                    return (remote_endpoint_id, datagrams.contents.to_vec());
                }
            }
            Some(Ok(_)) => {}
            other => panic!("the relay ended the client: {other:?}"),
        }
    }
}

/// 18 datagrams of 60000 bytes from `from` to `to`: past 1 MiB, each under
/// iroh's 64 KiB, each whole, in order and naming its sender.
async fn carry(from: &mut Client, to: &mut Client, to_id: EndpointId, from_id: EndpointId) {
    let mut carried = 0;
    for n in 0..18u8 {
        send(from, to_id, &vec![n; 60_000]).await;
        let (sender, bytes) = datagram(to).await;
        assert_eq!(sender, from_id, "the datagram names its sender");
        assert!(bytes.len() == 60_000 && bytes.iter().all(|b| *b == n), "datagram {n} came whole");
        carried += bytes.len();
    }
    assert!(carried >= 1 << 20, "{carried} bytes");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn two_clients_of_iroh_relay_meet_through_the_role_and_carry_1_mib_each_way() {
    let (url, events) = role(Mint::Anyone).await;
    let (mut a, mut b) = (client(&url, 1).await.expect("a"), client(&url, 2).await.expect("b"));
    meet(&mut a, &mut b, id(2)).await;
    meet(&mut b, &mut a, id(1)).await;
    carry(&mut a, &mut b, id(2), id(1)).await;
    carry(&mut b, &mut a, id(1), id(2)).await;
    let said = events.lock().unwrap().clone();
    assert_eq!(said.iter().filter(|l| l.starts_with("iroh: the endpoint ") && l.ends_with(" is up")).count(), 2);
    // T-1143: `/health` counts what the relay carried and what it dropped.
    let health = head_of(&url, "GET /health HTTP/1.1\r\nHost: r\r\nConnection: close\r\n\r\n").await;
    let body: serde_json::Value = serde_json::from_str(health.split_once("\r\n\r\n").map_or("", |(_, b)| b)).unwrap();
    let iroh = &body["iroh"];
    assert!(iroh["datagrams_received"].as_u64().is_some_and(|n| n > 0), "{iroh}");
    assert!(iroh["datagrams_dropped"].is_u64() && iroh["datagrams_sent"].as_u64().is_some_and(|n| n > 0), "{iroh}");
}

// Each test its own keys: the role's registry of iroh's clients is the
// process's, and a key that comes again takes the place of the first.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn of_three_clients_a_datagram_reaches_the_key_that_it_names_alone() {
    let (url, _) = role(Mint::Anyone).await;
    let mut a = client(&url, 11).await.expect("a");
    let mut b = client(&url, 12).await.expect("b");
    let mut c = client(&url, 13).await.expect("c");
    meet(&mut a, &mut b, id(12)).await;
    meet(&mut a, &mut c, id(13)).await;
    send(&mut a, id(13), b"for c").await;
    send(&mut a, id(12), b"for b").await;
    assert_eq!(datagram(&mut b).await, (id(11), b"for b".to_vec()), "B got a datagram that named another key");
    assert_eq!(datagram(&mut c).await, (id(11), b"for c".to_vec()), "C got a datagram that named another key");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_role_that_mints_for_a_list_admits_its_keys_alone_with_iroh_s_denial() {
    let dir = std::env::temp_dir().join(format!("podssh-relay-meet-{}", std::process::id()));
    podssh_relay::cache::private_dir(&dir).unwrap();
    let path = dir.join("allow");
    let listed = Identity::from_seed(&[21; 32]).public().fingerprint();
    std::fs::write(&path, format!("{listed} the listed endpoint\n")).unwrap();
    let (url, events) = role(Mint::Keys(List::File(path))).await;
    client(&url, 21).await.expect("a listed key");
    let why = client(&url, 22).await.expect_err("a key off the list is refused");
    assert!(why.contains("not authorized"), "{why}");
    let refused = Identity::from_seed(&[22; 32]).public().fingerprint();
    let said = events.lock().unwrap().clone();
    assert!(said.iter().any(|l| l.starts_with(&format!("iroh: refused the endpoint {refused}"))), "{said:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// One request's head of the answer, on the loopback.
async fn head_of(url: &RelayUrl, request: &str) -> String {
    let port = url.port().expect("a port");
    let mut tcp = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    tcp.write_all(request.as_bytes()).await.unwrap();
    let mut answer = Vec::new();
    tokio::time::timeout(LIMIT, tcp.read_to_end(&mut answer)).await.expect("an answer in time").unwrap();
    String::from_utf8_lossy(&answer).into_owned()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_probes_and_a_bad_upgrade_answer_as_iroh_relay_s_server() {
    let (url, _) = role(Mint::Anyone).await;
    let ping = head_of(&url, "GET /ping HTTP/1.1\r\nHost: r\r\nConnection: close\r\n\r\n").await;
    assert!(ping.starts_with("HTTP/1.1 200 ") && ping.contains("Access-Control-Allow-Origin: *"), "{ping}");
    let asked = "GET /generate_204 HTTP/1.1\r\nHost: r\r\nX-Iroh-Challenge: abc\r\nConnection: close\r\n\r\n";
    let no_content = head_of(&url, asked).await;
    let answered = no_content.contains("X-Iroh-Response: response abc");
    assert!(no_content.starts_with("HTTP/1.1 204 ") && answered, "{no_content}");
    // An upgrade with no version of the protocol: 400, as iroh-relay says.
    let upgrade = "GET /relay HTTP/1.1\r\nHost: r\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
                   Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n";
    let refused = head_of(&url, upgrade).await;
    assert!(refused.starts_with("HTTP/1.1 400 ") && refused.contains("iroh-relay-v2"), "{refused}");
    // `/relays.json` names the road, so that a member lists this host first.
    let doc = head_of(&url, "GET /relays.json HTTP/1.1\r\nHost: relay.test:8443\r\n\r\n").await;
    assert!(doc.contains(r#""iroh":"https://relay.test:8443/""#), "{doc}");
}

/// T-1147: a probe keeps its connection, as derper's does: three probes,
/// the last in the absolute form, then a document, on one connection, each
/// answered with no close; the client's close ends it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_probes_keep_their_connection_for_the_next_request() {
    let (url, _) = role(Mint::Anyone).await;
    let mut tcp = TcpStream::connect(("127.0.0.1", url.port().expect("a port"))).await.unwrap();
    let asked = [
        ("GET /generate_204 HTTP/1.1\r\nHost: r\r\n\r\n", "HTTP/1.1 204 "),
        ("GET /ping HTTP/1.1\r\nHost: r\r\n\r\n", "HTTP/1.1 200 "),
        ("GET http://r/generate_204 HTTP/1.1\r\nHost: r\r\n\r\n", "HTTP/1.1 204 "),
    ];
    for (request, status) in asked {
        tcp.write_all(request.as_bytes()).await.unwrap();
        let mut head = Vec::new();
        while !head.ends_with(b"\r\n\r\n") {
            let mut byte = [0u8; 1];
            let n = tokio::time::timeout(LIMIT, tcp.read(&mut byte)).await.expect("an answer in time").unwrap();
            assert_eq!(n, 1, "the role closed after {head:?}");
            head.push(byte[0]);
        }
        let head = String::from_utf8_lossy(&head).into_owned();
        assert!(head.starts_with(status) && !head.contains("Connection: close"), "{head}");
    }
    tcp.write_all(b"GET /health HTTP/1.1\r\nHost: r\r\nConnection: close\r\n\r\n").await.unwrap();
    let mut rest = Vec::new();
    tokio::time::timeout(LIMIT, tcp.read_to_end(&mut rest)).await.expect("an answer in time").unwrap();
    assert!(String::from_utf8_lossy(&rest).starts_with("HTTP/1.1 200 "), "{rest:?}");
}
