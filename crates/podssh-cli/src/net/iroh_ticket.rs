//! The text of an iroh ticket, read in each build (T-1116), so that `net
//! add --iroh-ticket` checks a ticket before the owner signs it also where
//! the build has no iroh road. iroh-tickets 1.0 writes `endpoint`, then the
//! base32 of its postcard bytes, in lower case with no padding: the variant
//! 0, the node's 32-byte key, the count of its addresses, and the
//! addresses. This reads up to the count; a build with the road parses the
//! whole ticket (`pod_iroh::ticket::parse`).

use podssh_relay::identity::PublicKey;

/// What iroh's ticket of an endpoint begins with.
const KIND: &str = "endpoint";
/// The form of a destination, `iroh:TICKET`, which the ticket may carry.
const SCHEME: &str = "iroh:";
/// The longest ticket read: a ticket names a relay and some addresses, and
/// the document holds a thousand members in 60 KiB.
pub const MAX: usize = 2048;
const ALPHABET: &[u8; 32] = b"abcdefghijklmnopqrstuvwxyz234567";

/// The node's key that the ticket `text` names; why not, when it is no
/// ticket of iroh's, or names no road to the node.
pub fn node_of(text: &str) -> Result<PublicKey, String> {
    let ticket = text.strip_prefix(SCHEME).unwrap_or(text);
    if ticket.len() > MAX {
        return Err(format!("a ticket of {} characters, {MAX} at most", ticket.len()));
    }
    let Some(rest) = ticket.strip_prefix(KIND) else {
        return Err(format!("not an iroh ticket: one begins with {KIND}, as iroh's tools and podssh node print it"));
    };
    let bytes = base32(rest).ok_or("not an iroh ticket: the text after endpoint is not base32")?;
    match bytes.split_first() {
        // The count of the addresses, a varint, is 0 only as one byte 0.
        Some((0, body)) if body.len() > 32 && body[32] != 0 => {
            let mut key = [0u8; 32];
            key.copy_from_slice(&body[..32]);
            Ok(PublicKey(key))
        }
        Some((0, body)) if body.len() > 32 => Err("the ticket names no relay and no address of the node".into()),
        _ => Err("not an iroh ticket of the form that this podssh reads (iroh-tickets 1)".into()),
    }
}

/// RFC 4648's base32 with no padding, in either case; `None` for a symbol
/// out of it, a length that no bytes give, or bits left over that are not 0.
fn base32(text: &str) -> Option<Vec<u8>> {
    if text.is_empty() || matches!(text.len() % 8, 1 | 3 | 6) {
        return None;
    }
    let (mut out, mut acc, mut bits) = (Vec::with_capacity(text.len() * 5 / 8), 0u32, 0u32);
    for c in text.bytes() {
        let value = ALPHABET.iter().position(|a| *a == c.to_ascii_lowercase())? as u32;
        acc = (acc << 5) | value;
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    (acc == 0).then_some(out)
}

/// base32 of `bytes`, as iroh writes it, for the tests.
#[cfg(test)]
fn encode(bytes: &[u8]) -> String {
    let (mut out, mut acc, mut bits) = (String::new(), 0u32, 0u32);
    for byte in bytes {
        acc = (acc << 8) | u32::from(*byte);
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            out.push(ALPHABET[((acc >> bits) & 31) as usize] as char);
        }
        acc &= (1 << bits) - 1;
    }
    if bits > 0 {
        out.push(ALPHABET[((acc << (5 - bits)) & 31) as usize] as char);
    }
    out
}

/// A ticket of `key` at the relay `http://derp.me./`, as iroh-tickets 1.0
/// writes one, for the tests: each build reads it, the road's whole.
#[cfg(test)]
pub(super) fn ticket_of(key: &PublicKey) -> String {
    let relay = b"http://derp.me./";
    let bytes = [[0u8].as_slice(), &key.0, &[1, 0, relay.len() as u8], relay].concat();
    format!("{KIND}{}", encode(&bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The vector of iroh-tickets 1.0's own test (`test_ticket_base32`):
    /// the key ae58ff…, a relay http://derp.me./ and 127.0.0.1:1024.
    #[rustfmt::skip]
    const IROH_VECTOR: &str = "endpointacxfr74igmsbvsbnn73wcecg5vt3kbzncqwfrdiampuufwnhkublmaqacbuhi5dqhixs6zdfojyc43lffyxqcad7aaaadaai";
    /// The same key with no address: a ticket that reaches nothing.
    const NO_ROAD: &str = "endpointacxfr74igmsbvsbnn73wcecg5vt3kbzncqwfrdiampuufwnhkublmaa";
    const KEY: &str = "ae58ff8833241ac82d6ff7611046ed67b5072d142c588d0063e942d9a75502b6";

    #[test]
    fn an_iroh_ticket_names_its_node_and_a_bogus_one_is_refused() {
        let key = PublicKey::parse(KEY).unwrap();
        for text in [
            IROH_VECTOR.to_string(),
            format!("iroh:{IROH_VECTOR}"),
            IROH_VECTOR.to_uppercase().replacen("ENDPOINT", "endpoint", 1),
        ] {
            assert_eq!(node_of(&text).as_ref(), Ok(&key), "{text}");
        }
        let one = format!("endpoint{}", encode(&[[0u8].as_slice(), &[7; 32], &[1, 0, 3, b'a', b'.', b'b']].concat()));
        assert_eq!(node_of(&one).unwrap(), PublicKey([7; 32]), "a ticket that this test wrote reads back");
        let long = format!("endpoint{}", "a".repeat(MAX));
        for (text, says) in [
            ("bogus-ticket", "begins with endpoint"),
            ("", "begins with endpoint"),
            ("nodeacxfr74igmsbvsbnn73wcecg5vt3kbzncqwfrdiampuufwnhkublmaa", "begins with endpoint"),
            ("endpoint", "not base32"),
            ("endpoint-bogus", "not base32"),
            ("endpointa", "not base32"),
            ("endpointab", "not base32"),
            (&IROH_VECTOR[..IROH_VECTOR.len() - 2], "not base32"),
            (NO_ROAD, "names no relay and no address"),
            ("endpointaaaa", "the form that this podssh reads"),
            (long.as_str(), "at most"),
        ] {
            match node_of(text) {
                Err(why) => assert!(why.contains(says), "{text}: {why}"),
                Ok(key) => panic!("{text}: taken as {key}"),
            }
        }
        let other = format!("endpoint{}", encode(&[[1u8].as_slice(), &[7; 32], &[1]].concat()));
        assert!(node_of(&other).unwrap_err().contains("the form that this podssh reads"));
    }

    /// A ticket that iroh writes reads here as iroh reads it.
    #[cfg(feature = "iroh")]
    #[test]
    fn a_ticket_that_iroh_writes_names_the_same_node_here() {
        let addr = pod_iroh::ticket::parse(IROH_VECTOR).unwrap();
        let written = pod_iroh::ticket::format(&addr);
        assert_eq!(node_of(&written).unwrap(), pod_iroh::keys::identity_key(&addr.id));
        // And the ticket of the tests, which the tests of `net add` give.
        let key = podssh_relay::identity::Identity::from_seed(&[0x21; 32]).public();
        let addr = pod_iroh::ticket::parse(&ticket_of(&key)).unwrap();
        assert_eq!(pod_iroh::keys::identity_key(&addr.id), key);
    }
}
