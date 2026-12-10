//! The notes of an opener that wants a `Send` sink (`pod-relay`'s `open`,
//! its last road over cleartext, a layer's link), said by a caller whose own
//! sink is not `Send` (a `&mut dyn Write`, a closure that holds one). Each
//! note crosses a channel and is said while the opener runs, in its order,
//! so that a user sees each failover as it happens, not at the end.

use std::future::Future;

use podssh_relay::open::Heard;
use tokio::sync::mpsc::{self, UnboundedSender};

/// The `Send` end that an opener's notes go to.
pub type Notes = UnboundedSender<String>;

/// Run `open` with a [`Notes`] end, and say each note it sends through `say`
/// as it comes; the result once the opener ended and each note was said.
pub async fn said<T, F, Fut>(open: F, say: &mut dyn FnMut(&str)) -> T
where
    F: FnOnce(Notes) -> Fut,
    Fut: Future<Output = T>,
{
    let (tx, mut rx) = mpsc::unbounded_channel::<String>();
    // The opener owns the only sender: its end closes the channel, which
    // ends the loop below once the last note was said.
    let opening = open(tx);
    let saying = async {
        while let Some(note) = rx.recv().await {
            if podssh_says_it(&note) {
                continue;
            }
            // An opener's note can carry an I/O error's words (the mint over
            // cleartext, T-1009): said once, without Rust's suffix.
            say(&podssh_ws::text::plain(&note));
        }
    };
    let (out, ()) = tokio::join!(opening, saying);
    out
}

/// Whether `note` is pod-relay's word that the order of the relay hosts is a
/// rank of another target: podssh says it in its own words, at `-v` of `ssh`
/// alone (`relay_rank_legs::target_note`), as a line at each run of `proxy`
/// would be noise in each session that it carries.
fn podssh_says_it(note: &str) -> bool {
    note == podssh_relay::rank::Order::Other.word()
}

/// A note sent to `notes`; a closed channel loses nothing that a user asked
/// for, as the caller's loop ended with its run.
pub fn send(notes: &Notes, note: &str) {
    let _ = notes.send(note.to_string());
}

/// The sink of an opener's notes on an SSH run's log: each note at INFO, in
/// `heard`'s words, kept there only where INFO shows it, so that the lines of
/// the failure say no relay host twice and `-o LogLevel=ERROR` loses none
/// (T-1126).
pub fn logged<'a>(log: &'a podssh_ssh::Log, heard: &'a Heard) -> impl FnMut(&str) + Send + 'a {
    move |note: &str| {
        if !podssh_says_it(note) {
            log.info(&heard.say(note, log.level() >= podssh_ssh::LogLevel::Info));
        }
    }
}

/// [`said`] with each note kept in `heard` as said, for an opener whose
/// failure the caller says next with [`Heard::words`] (T-1126).
pub fn say_heard<'a>(heard: &'a Heard, say: &'a mut dyn FnMut(&str)) -> impl FnMut(&str) + 'a {
    move |note: &str| say(&heard.say(note, true))
}

#[cfg(test)]
mod tests {
    use podssh_relay::token::Origin;

    use super::*;

    #[tokio::test]
    async fn each_note_is_said_in_its_order_and_the_result_comes_back() {
        let mut heard = Vec::new();
        let out = said(
            |notes| async move {
                send(&notes, "first");
                tokio::task::yield_now().await;
                send(&notes, "second");
                7
            },
            &mut |n: &str| heard.push(n.to_string()),
        )
        .await;
        assert_eq!(out, 7);
        assert_eq!(heard, ["first", "second"]);
    }

    /// pod-relay's note of a rank of another target is not a line of each
    /// run: podssh says it in its own words at `-v` of `ssh`.
    #[tokio::test]
    async fn the_note_of_another_target_s_rank_is_not_said() {
        let other = podssh_relay::rank::Order::Other.word();
        let mut heard = Vec::new();
        let sent = |notes: Notes| async move {
            send(&notes, other);
            send(&notes, "next");
        };
        said(sent, &mut |n: &str| heard.push(n.to_string())).await;
        assert_eq!(heard, ["next"]);
    }

    /// A note that ends with Rust's `(os error N)` is said without it: the
    /// line of a mint that a hop reset (T-1009).
    #[tokio::test]
    async fn a_note_is_said_without_the_suffix_of_an_io_error() {
        let mut heard = Vec::new();
        let note = "the mint gave no answer (reset: Connection reset by peer (os error 104)): a hop may cut cleartext";
        said(|notes| async move { send(&notes, note) }, &mut |n: &str| heard.push(n.to_string())).await;
        assert_eq!(heard, ["the mint gave no answer (reset: Connection reset by peer): a hop may cut cleartext"]);
    }

    /// Each sink keeps what it said, so that the end says it no more; the
    /// log's sink keeps nothing that its level hides (T-1126).
    #[test]
    fn each_sink_keeps_what_it_said_and_no_more() {
        let note = "a.example: could not connect to 127.0.0.1:1: Connection refused (os error 111)";
        let plain = "a.example: could not connect to 127.0.0.1:1: Connection refused";
        let (kept, lines) = (Heard::default(), std::cell::RefCell::new(Vec::new()));
        let mut push = |n: &str| lines.borrow_mut().push(n.to_string());
        say_heard(&kept, &mut push)(note);
        assert_eq!(lines.borrow().as_slice(), [plain]);
        for (level, keeps) in [(podssh_ssh::LogLevel::Info, true), (podssh_ssh::LogLevel::Error, false)] {
            let heard = Heard::default();
            let log = podssh_ssh::Log::new(level);
            logged(&log, &heard)(note);
            let failure = podssh_relay::open::Failure {
                attempts: ["a.example", "b.example"]
                    .iter()
                    .map(|h| {
                        let said = "could not connect to 127.0.0.1:1: Connection refused (os error 111)";
                        let error = podssh_ws::ConnectError::Config(said.into());
                        podssh_relay::open::Tried::unnoted(
                            *h,
                            podssh_relay::open::OpenError::Connect { error, origin: Origin::Minted },
                        )
                    })
                    .collect(),
            };
            let left = heard.words(&failure, "host:22");
            assert_eq!(left.len(), if keeps { 1 } else { 2 }, "{level:?}: {left:?}");
            assert_eq!(kept.words(&failure, "host:22"), left[left.len() - 1..], "the same rule for each sink");
        }
    }
}
