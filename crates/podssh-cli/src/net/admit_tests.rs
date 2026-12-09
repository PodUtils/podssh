//! The node's words of a peer that its net does not name (T-1220).

use podssh_relay::identity::Identity;

use super::super::doc::Doc;
use super::*;

const OWNER: &str = include_str!("testdata/owner.pub");

/// One rule for each peer that the net refuses: one line that names the
/// net, its serial, the peer's own key and the owner's command for that
/// key, and says that the member is the podssh key, not the SSH key.
#[test]
fn a_peer_that_the_net_does_not_name_is_refused_with_its_key_and_the_command_that_adds_it() {
    let doc = Doc::new("home", OWNER.trim(), 1_793_577_600, 4_102_444_800).unwrap();
    for seed in [1u8, 0x41, 0xfe] {
        let peer = Identity::from_seed(&[seed; 32]).public();
        let line = not_member(&doc, &peer);
        assert!(!line.contains('\n'), "one line: {line}");
        // The node's tests of the net find the refusal by these words.
        assert!(line.starts_with("it is not a member of the net home (serial 1)"), "{line}");
        assert!(line.contains(&format!("podssh net add NAME {},", peer.fingerprint())), "{line}");
        assert!(line.contains("client.key") && line.contains("never its SSH key"), "{line}");
        assert!(line.contains("podssh net take"), "{line}");
    }
}
