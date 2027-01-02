//! One read for all that ask at the same moment. Each gets what a read gave
//! that began after it asked: who asks while one goes on shares the next.

use std::future::Future;
use std::sync::{Arc, Mutex, PoisonError};

use tokio::sync::OnceCell;

pub(super) struct Rounds<T> {
    /// The round that has not begun.
    next: Mutex<Arc<OnceCell<T>>>,
    /// One read goes on at a time.
    turn: tokio::sync::Mutex<()>,
}

impl<T> Default for Rounds<T> {
    fn default() -> Rounds<T> {
        Rounds { next: Mutex::default(), turn: tokio::sync::Mutex::default() }
    }
}

impl<T: Clone> Rounds<T> {
    /// The answer of a `read` that begins after this call. Where who reads
    /// gives up, another one of its round reads anew.
    pub(super) async fn ask<F: Future<Output = T>>(&self, read: impl FnOnce() -> F) -> T {
        let round = self.next.lock().unwrap_or_else(PoisonError::into_inner).clone();
        let answer = round.get_or_init(|| async {
            let _turn = self.turn.lock().await;
            {
                let mut next = self.next.lock().unwrap_or_else(PoisonError::into_inner);
                // A retry of an older round must leave the waiting round together.
                if Arc::ptr_eq(&next, &round) {
                    *next = Arc::default();
                }
            }
            read().await
        });
        answer.await.clone()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::time::Duration;

    use super::*;

    /// Many that ask at once and a few that ask while the read goes on: two
    /// reads, and nobody has an answer of a read that began before its question.
    #[tokio::test(start_paused = true)]
    async fn a_burst_shares_a_read_that_began_after_it_asked() {
        let (rounds, begun) = (Rounds::default(), AtomicU32::new(0));
        let ask = |after: u64| {
            let (rounds, begun) = (&rounds, &begun);
            async move {
                tokio::time::sleep(Duration::from_millis(after)).await;
                let before = begun.load(Ordering::SeqCst);
                let answer = rounds.ask(|| async {
                    let this = begun.fetch_add(1, Ordering::SeqCst) + 1;
                    tokio::time::sleep(Duration::from_millis(100)).await;
                    this
                });
                let answer = answer.await;
                assert!(answer > before, "read {answer} began before the question, {before} had begun");
            }
        };
        let all = (0..300).map(|n| ask(if n < 200 { 0 } else { 50 }));
        futures_util::future::join_all(all).await;
        assert_eq!(begun.load(Ordering::SeqCst), 2);
    }

    /// Who reads gives up in the middle: another one of its round reads.
    #[tokio::test(start_paused = true)]
    async fn the_round_goes_on_without_who_gave_up() {
        let (rounds, begun) = (Rounds::default(), AtomicU32::new(0));
        let ask = || {
            rounds.ask(|| async {
                begun.fetch_add(1, Ordering::SeqCst);
                tokio::time::sleep(Duration::from_millis(100)).await;
                7
            })
        };
        let first = tokio::time::timeout(Duration::from_millis(30), ask());
        let (gone, answer) = tokio::join!(biased; first, ask());
        assert_eq!((gone.is_err(), answer, begun.load(Ordering::SeqCst)), (true, 7, 2));
    }

    #[tokio::test]
    async fn retrying_a_cancelled_read_keeps_the_next_round() {
        use futures_util::{future::pending, poll};

        let rounds = Rounds::default();
        let never = || pending::<u32>();
        let mut first = Box::pin(rounds.ask(never));
        assert!(poll!(&mut first).is_pending());

        let mut cancelled = Box::pin(rounds.ask(never));
        let mut retry = Box::pin(rounds.ask(never));
        assert!(poll!(&mut cancelled).is_pending());
        assert!(poll!(&mut retry).is_pending());
        drop(first);
        assert!(poll!(&mut cancelled).is_pending());

        let mut intervening = Box::pin(rounds.ask(never));
        assert!(poll!(&mut intervening).is_pending());
        drop(cancelled);
        assert!(poll!(&mut retry).is_pending());
        assert!(poll!(&mut intervening).is_pending());

        let reads = AtomicU32::new(0);
        let read = || async { reads.fetch_add(1, Ordering::SeqCst) };
        let mut next = Box::pin(rounds.ask(read));
        assert!(poll!(&mut next).is_pending());
        drop(intervening);
        assert!(poll!(&mut retry).is_pending());
        let mut later = Box::pin(rounds.ask(read));
        assert!(poll!(&mut later).is_pending());
        drop(retry);
        assert_eq!(tokio::join!(next, later), (0, 0));
    }

    /// A process that gives its machines away while 400 commands wait, on a
    /// host where each look at the registry takes 50 ms: one by one, eight at
    /// a time, the last ones would wait past their limit.
    #[tokio::test]
    async fn each_waiting_command_of_a_retiring_process_is_answered_in_time() {
        let looks = Arc::new(AtomicU32::new(0));
        let count = looks.clone();
        let retired = move || {
            count.fetch_add(1, Ordering::SeqCst);
            std::thread::sleep(Duration::from_millis(50));
            Ok((None, None, None))
        };
        let gate = super::super::Gate::for_owner(tokio::sync::watch::channel(true).0, Some(Arc::new(retired)));
        let got = futures_util::future::join_all((0..400).map(|_| gate.permission())).await;
        assert!(got.iter().all(Result::is_ok), "{} were refused", got.iter().filter(|got| got.is_err()).count());
        assert!(looks.load(Ordering::SeqCst) <= 2, "{looks:?}");
    }
}
