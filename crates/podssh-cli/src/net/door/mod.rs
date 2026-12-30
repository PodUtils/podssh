//! The door of this process's nodes while their sessions are open (T-1319).
//! A new session asks the lists as they are now, and a list that cannot be
//! read lets nobody new in. An open session asks again once a list changed,
//! and reads the last good one (`lists`): a file that is gone, damaged or
//! locked for a moment ends no session. One rule serves both
//! (`crate::net::admit`, `crate::grants`); only what it reads differs, and
//! [`reads`] says which.
//!
//! The channel asks one function of a node for a new session and for an open
//! one, so each session gets a node of its own ([`seated`], [`moved`]), whose
//! first question is the one of a new session.

mod each;
pub(crate) mod end;
mod lists;
pub(crate) mod older;
pub(crate) mod token;
pub(crate) mod until;
mod watch;

use std::cell::Cell;
use std::sync::{Arc, OnceLock};

use podssh_relay::e2e::ends::{Admit, Node, Vouch, Vouched};
use podssh_relay::e2e::Ask;
use podssh_relay::identity::PublicKey;
use podssh_relay::session::{handover, SessionId};

pub use each::E2e;
pub(crate) use lists::lists_key;
#[cfg(all(test, feature = "iroh"))]
pub(crate) use lists::tests_changed;
pub(crate) use lists::{allows, look_now, net_was, saw_allow, saw_net, serial, watch_allow, watch_net, watch_revoked};
#[cfg(feature = "iroh")]
pub(crate) use lists::{changed_at, keys};

/// Which lists the question asked now reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Reads {
    /// The files as they are now: a new session's.
    Now,
    /// The last good ones: an open session's. `by_token`: the pair's token
    /// alone let it in, as no list was the node's door then.
    LastGood { by_token: bool },
}

thread_local! {
    static READS: Cell<Reads> = const { Cell::new(Reads::Now) };
    /// The question asked now was answered by no list.
    static BY_TOKEN: Cell<bool> = const { Cell::new(false) };
}

/// Which lists the question that this thread answers now reads.
pub(crate) fn reads() -> Reads {
    READS.get()
}

/// The rule says that no list answered: the pair's token is the door.
pub(crate) fn by_token() {
    BY_TOKEN.set(true);
}

/// `ask`, which reads as `reads` says, and whether no list answered it.
fn asked<T>(reads: Reads, ask: impl FnOnce() -> T) -> (T, bool) {
    /// Also after a panic: the channel takes one for a no, and the thread
    /// goes on to the questions of other sessions.
    struct Back(Reads);
    impl Drop for Back {
        fn drop(&mut self) {
            READS.set(self.0);
        }
    }
    let _back = Back(READS.replace(reads));
    BY_TOKEN.set(false);
    let answer = ask();
    (answer, BY_TOKEN.replace(false))
}

/// `ask` for something open: it reads the last good lists.
pub(crate) fn of_open<T>(ask: impl FnOnce() -> T) -> T {
    asked(Reads::LastGood { by_token: false }, ask).0
}

/// `node` for one session that comes in now: call it while the layer opens the
/// session's target.
pub(crate) fn seated(node: &Node) -> Node {
    one(node, false, handover::current())
}

/// `node` for the session `id` that the binary before this one had open: its
/// first question is one of an open session already.
pub(crate) fn moved(node: &Node, id: SessionId) -> Node {
    one(node, true, Some(id))
}

fn one(node: &Node, open: bool, id: Option<SessionId>) -> Node {
    let admit = admits(node.admit.clone(), open, id);
    let vouched = node.vouched.clone().map(|vouched| vouches(vouched, open));
    Node { admit, vouched, ..node.clone() }
}

/// Whether the token alone let a session in, and its mark for the next binary.
struct Token(bool, #[allow(dead_code)] Option<Arc<()>>);

fn admits(inner: Arc<Admit>, open: bool, id: Option<SessionId>) -> Arc<Admit> {
    let token = move |by: bool| Token(by, id.filter(|_| by).map(token::mark));
    // Set once the session is in.
    let came = OnceLock::new();
    if let Some(id) = id.filter(|id| open && token::was(id)) {
        let _ = came.set(Token(true, Some(token::mark(id))));
    }
    Arc::new(move |peer: &PublicKey, ask: &Ask| {
        let reads = match came.get() {
            Some(Token(by_token, _)) => Reads::LastGood { by_token: *by_token },
            None if open => Reads::LastGood { by_token: false },
            None => Reads::Now,
        };
        let (answer, by) = asked(reads, || inner(peer, ask));
        // The first yes says by what the session is in.
        if answer.is_ok() {
            came.get_or_init(|| token(by));
        }
        answer
    })
}

fn vouches(inner: Arc<Vouched>, open: bool) -> Arc<Vouched> {
    // The check of the credential judged its issuer and its serial just now,
    // by the files; the last good lists can be older than that.
    let judged = OnceLock::new();
    if open {
        let _ = judged.set(());
    }
    Arc::new(move |vouch: &Vouch| match judged.set(()) {
        Ok(()) => Ok(()),
        Err(()) => of_open(|| inner(vouch)),
    })
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
