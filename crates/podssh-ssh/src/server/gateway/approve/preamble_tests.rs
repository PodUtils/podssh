use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;
use tokio::io::AsyncReadExt;

use super::*;

/// The via key as the service holds it: 64 hex characters, used as they
/// are, never decoded.
const KEY: &[u8] = b"0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
const NOW: u64 = 1_764_710_000;

/// A preamble of `body` (the line up to its mac), signed with `key`.
fn signed(body: &str, key: &[u8]) -> String {
    let mut mac = Hmac::<Sha256>::new_from_slice(key).unwrap();
    mac.update(body.as_bytes());
    let tag: String = mac.finalize().into_bytes().iter().map(|b| format!("{b:02x}")).collect();
    format!("{body} {tag}")
}

fn body(target: &str, ip: &str, at: u64) -> String {
    format!("PODSSH-VIA v1 {target} {ip} {at} 0123456789abcdef")
}

/// A good preamble gives its target and client, IPv6 too; each fault is
/// refused with its own words: another key, a changed byte, a time out of
/// the window, a bad target, nonce, version or shape, a line too long.
#[test]
fn a_preamble_holds_only_with_its_key_its_time_and_its_shape() {
    let good = signed(&body("eph-12021017-ab12", "203.0.113.7", NOW - 100), KEY);
    let via = verify(&good, KEY, NOW).expect("a good preamble");
    let want = Via {
        target: "eph-12021017-ab12".into(),
        client: "203.0.113.7".parse().unwrap(),
        nonce: "0123456789abcdef".into(),
    };
    assert_eq!(via, want);
    let six = signed(&body("eph-a", "2001:db8::7", NOW + 120), KEY);
    assert_eq!(verify(&six, KEY, NOW).unwrap().client, "2001:db8::7".parse::<IpAddr>().unwrap());

    let upper = good.clone()[..good.len() - 64].to_string() + &good[good.len() - 64..].to_ascii_uppercase();
    let cases: Vec<(String, &str)> = vec![
        (signed(&body("eph-a", "203.0.113.7", NOW), b"another key"), "mac does not hold"),
        (good.replace("203.0.113.7", "203.0.113.8"), "mac does not hold"),
        (upper, "64 lower-case hex"),
        (signed(&body("eph-a", "203.0.113.7", NOW - 121), KEY), "121 s from this host's clock"),
        (signed(&body("eph-a", "203.0.113.7", NOW + 500), KEY), "500 s from"),
        (signed(&body("root", "203.0.113.7", NOW), KEY), "not a machine's name"),
        (signed(&body("eph-a", "not-an-ip", NOW), KEY), "client is not an IP"),
        (signed("PODSSH-VIA v1 eph-a 203.0.113.7 1764710000 0123", KEY), "nonce"),
        (signed("PODSSH-VIA v2 eph-a 203.0.113.7 1764710000 0123456789abcdef", KEY), "version"),
        (signed("PODSSH-VIA v1 eph-a 203.0.113.7 0123456789abcdef", KEY), "is not PODSSH-VIA v1"),
        (signed("PODSSH-VIA v1 eph-a 203.0.113.7 +1764710000 0123456789abcdef", KEY), "time"),
        (signed(&format!("PODSSH-VIA v1 eph-a {} 1764710000 0123456789abcdef", "1".repeat(200)), KEY), "longer than"),
    ];
    for (line, words) in cases {
        let why = verify(&line, KEY, NOW).expect_err(&line);
        assert!(why.contains(words), "{line}: {why}");
    }
}

/// A case of [`arrive`]: the bytes, the via key, and words of the refusal.
type Case<'a> = (Vec<u8>, Option<&'a [u8]>, &'a str);

/// Run [`arrive`] on `bytes`, its nonces new, then read all that russh
/// would read.
fn arrived(bytes: &[u8], key: Option<&[u8]>) -> Result<(Arrival, Vec<u8>), String> {
    arrived_in(bytes, key, &Nonces::default())
}

/// [`arrived`] with the nonces taken before.
fn arrived_in(bytes: &[u8], key: Option<&[u8]>, nonces: &Nonces) -> Result<(Arrival, Vec<u8>), String> {
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    rt.block_on(async {
        let peer = Some("198.51.100.9".parse().unwrap());
        let (mut stream, arrival) = arrive(bytes, key.map(|key| (key, nonces)), peer, NOW).await?;
        let mut rest = Vec::new();
        stream.read_to_end(&mut rest).await.unwrap();
        Ok((arrival, rest))
    })
}

/// The direct lane passes each byte to russh, its version line too; the
/// WebSocket lane's preamble is taken off and the bytes after it pass; a
/// first line of anything else, a preamble with no via key, a bad
/// preamble, and a preamble with no version line after it close.
#[test]
fn the_first_line_picks_the_lane_and_russh_reads_the_rest() {
    let ssh = b"SSH-2.0-OpenSSH_10.3\r\n\x00\x00\x01\x0ckexinit...";
    let (arrival, rest) = arrived(ssh, None).expect("the direct lane");
    assert_eq!(rest, ssh, "each byte for russh");
    let peer: IpAddr = "198.51.100.9".parse().unwrap();
    let direct =
        Arrival { lane: Lane::Direct, target: None, client: Some(peer), version: Some("SSH-2.0-OpenSSH_10.3".into()) };
    assert_eq!(arrival, direct);
    assert_eq!(arrival.target("eph-x1"), Some("eph-x1"));
    assert_eq!(arrival.target("root"), None);

    let preamble = signed(&body("eph-12021017-ab12", "203.0.113.7", NOW), KEY) + "\r\n";
    let ws = [preamble.as_bytes(), ssh].concat();
    let (arrival, rest) = arrived(&ws, Some(KEY)).expect("the WebSocket lane");
    assert_eq!(rest, ssh, "the preamble taken off, the rest whole");
    assert_eq!(arrival.lane, Lane::Ws);
    assert_eq!(arrival.client, Some("203.0.113.7".parse().unwrap()));
    assert_eq!(arrival.target("root"), Some("eph-12021017-ab12"), "the preamble's machine, whatever the login name");
    assert_eq!(arrival.version.as_deref(), Some("SSH-2.0-OpenSSH_10.3"));

    let bad = signed(&body("eph-a", "203.0.113.7", NOW), b"wrong") + "\r\n";
    let cases: Vec<Case> = vec![
        (b"GET / HTTP/1.1\r\n\r\n".to_vec(), Some(KEY), "neither SSH- nor PODSSH-VIA"),
        (ws.clone(), None, "no --gateway-via-key"),
        ([bad.as_bytes(), ssh].concat(), Some(KEY), "mac does not hold"),
        ([preamble.as_bytes(), b"GET /\r\n"].concat(), Some(KEY), "no SSH version line"),
        (vec![b'S'; 400], Some(KEY), "neither SSH- nor"),
        ([b"SSH-2.0-".as_slice(), &[b'x'; 300]].concat(), Some(KEY), "longer than 256"),
        (b"SSH-2.0-cut".to_vec(), Some(KEY), "closed the connection before"),
    ];
    for (bytes, key, words) in cases {
        let why = arrived(&bytes, key).expect_err(&String::from_utf8_lossy(&bytes));
        assert!(why.contains(words), "{why}");
    }
}

/// A gateway of `--listen` takes a preamble once: the same line again is
/// refused, another nonce passes, and a nonce is taken again once twice the
/// window has passed. A full window refuses each new nonce.
#[test]
fn a_nonce_is_taken_once_within_its_window() {
    let ssh: &[u8] = b"SSH-2.0-OpenSSH_10.3\r\n";
    let line = |nonce: &str| {
        let body = format!("PODSSH-VIA v1 eph-a 203.0.113.7 {NOW} {nonce}");
        [(signed(&body, KEY) + "\r\n").as_bytes(), ssh].concat()
    };
    let nonces = Nonces::default();
    arrived_in(&line("0123456789abcdef"), Some(KEY), &nonces).expect("the first time");
    let why = arrived_in(&line("0123456789abcdef"), Some(KEY), &nonces).expect_err("a copy");
    assert!(why.contains("a preamble whose nonce was taken already: closed"), "{why}");
    arrived_in(&line("fedcba9876543210"), Some(KEY), &nonces).expect("another nonce");

    let held = Nonces::default();
    assert!(held.take("0123456789abcdef", NOW));
    assert!(!held.take("0123456789abcdef", NOW + 2 * SKEW), "within the window");
    assert!(held.take("0123456789abcdef", NOW + 2 * SKEW + 1), "past the window");
    let full = Nonces::default();
    for n in 0..MOST_NONCES {
        assert!(full.take(&format!("{n:016x}"), NOW));
    }
    assert!(!full.take("ffffffffffffffff", NOW), "a full window refuses");
    assert!(full.take("ffffffffffffffff", NOW + 2 * SKEW + 1), "and empties as time passes");
}
