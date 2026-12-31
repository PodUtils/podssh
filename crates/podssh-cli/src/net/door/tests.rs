//! Which lists a session's question reads.

use std::sync::atomic::{AtomicUsize, Ordering};

use podssh_relay::identity::Identity;

use super::*;

fn key() -> PublicKey {
    Identity::from_seed(&[1; 32]).public()
}

/// A node whose admission notes what each question reads.
fn node(seen: Arc<std::sync::Mutex<Vec<Reads>>>, token: bool) -> Node {
    let admit = move |_: &PublicKey, _: &Ask| {
        seen.lock().unwrap().push(reads());
        if token {
            by_token();
        }
        Ok(())
    };
    let identity = Arc::new(Identity::from_seed(&[2; 32]));
    podssh_relay::e2e::node(identity, Arc::new(admit), Arc::new(|_| {}), None, None)
}

/// The first question of a session is a new one's, each later one an open
/// one's, and each session counts for itself; a moved one is open at once.
#[test]
fn a_session_s_first_question_reads_the_files_and_the_later_ones_the_last_good_lists() {
    for token in [false, true] {
        let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
        let node = node(seen.clone(), token);
        let (one, other, moved) = (seated(&node), seated(&node), moved(&node, SessionId([0xe0; 16])));
        for session in [&one, &one, &one, &other, &moved, &moved] {
            assert_eq!((session.admit)(&key(), &Ask::Target), Ok(()));
        }
        let open = |by_token| Reads::LastGood { by_token };
        let want = [Reads::Now, open(token), open(token), Reads::Now, open(false), open(token)];
        assert_eq!(*seen.lock().unwrap(), want);
        assert_eq!(reads(), Reads::Now, "nothing stays on the thread");
    }
}

/// A refused session stays one that comes in, and a panic of the admission
/// leaves no mark on the thread.
#[test]
fn a_no_and_a_panic_leave_the_next_question_as_it_was() {
    let calls = Arc::new(AtomicUsize::new(0));
    let counted = calls.clone();
    let admit = move |_: &PublicKey, _: &Ask| match counted.fetch_add(1, Ordering::SeqCst) {
        0 => Err("not now".to_string()),
        1 => {
            assert_eq!(reads(), Reads::Now, "it never came in");
            Ok(())
        }
        _ => panic!("of the admission"),
    };
    let identity = Arc::new(Identity::from_seed(&[2; 32]));
    let node = podssh_relay::e2e::node(identity, Arc::new(admit), Arc::new(|_| {}), None, None);
    let session = seated(&node);
    assert!((session.admit)(&key(), &Ask::Target).is_err());
    assert_eq!((session.admit)(&key(), &Ask::Target), Ok(()));
    let asked = std::panic::AssertUnwindSafe(|| (session.admit)(&key(), &Ask::Target));
    assert!(std::panic::catch_unwind(asked).is_err());
    assert_eq!(reads(), Reads::Now);
}

/// What the token let in is carried over each hand-over by the session's id,
/// through the parts of the run; a session of another kind is not.
#[tokio::test]
async fn a_session_of_the_token_stays_one_in_the_binary_after_and_the_next() {
    let id = |n: u8| SessionId([n; 16]);
    let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
    let (by_token, by_list) = (node(seen.clone(), true), node(seen.clone(), false));
    let come = |node: Node, n: u8| handover::scope(id(n), async move { seated(&node) });
    let (one, other) = (come(by_token, 0xd1).await, come(by_list.clone(), 0xd2).await);
    for session in [&one, &other] {
        assert_eq!((session.admit)(&key(), &Ask::Target), Ok(()));
    }
    drop((one, other));
    for _ in 0..2 {
        token::hand([id(0xd1), id(0xd2)].into_iter());
        // A net is the door in the next binary: its rule says no token.
        token::tests_forget();
        seen.lock().unwrap().clear();
        for n in [0xd1, 0xd2] {
            assert_eq!((moved(&by_list, id(n)).admit)(&key(), &Ask::Target), Ok(()));
        }
        let open = |by_token| Reads::LastGood { by_token };
        assert_eq!(*seen.lock().unwrap(), [open(true), open(false)]);
    }
    token::hand([id(0xd2)].into_iter());
    assert!(crate::node_upgrade::parts::part("door-token").is_none(), "no session of the token, no part");
}
