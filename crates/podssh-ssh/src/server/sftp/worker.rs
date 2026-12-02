//! The threads on which the file-system calls of one SFTP session run, each
//! within a time limit.
//!
//! A session has [`THREADS`] threads, made when a call needs them, that take
//! its calls from one queue: so reads and writes run side by side (T-1083).
//! The limit of a call counts from its start on a thread, not from its place
//! in the queue.
//!
//! A FIFO with no writer, or a dead mount, holds a call in the kernel, and
//! nothing can stop that thread: so a call past its limit is left on it, the
//! session answers with the failure, and a new thread takes the stuck one's
//! place. A session that left [`MAX_STUCK`] calls ends, so a client cannot
//! make threads without bound: [`THREADS`] and [`MAX_STUCK`] at most. The
//! threads are the session's own, never tokio's blocking pool: a call that
//! never returns would hold the runtime's end.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;

use tokio::sync::oneshot;

/// The most calls that a session may leave stuck before it ends.
pub const MAX_STUCK: usize = 8;

/// The threads of a session that run its calls: a disk's queue gets reads
/// and writes side by side, and a stuck call holds one of them alone.
pub const THREADS: usize = 4;

/// A call waits this many limits at most for a thread to start it: a
/// guard, not a pace. The queue's calls ([`super::MAX_QUEUE`]) on
/// [`THREADS`] threads wait behind 16 calls at most, each within its limit.
const START_WAIT: u32 = 16;

type Job = Box<dyn FnOnce() + Send>;

/// Why a call gave no result.
#[derive(Debug)]
pub(super) enum Failed {
    /// No answer within the limit: the call was left on its thread.
    Stuck(Duration),
    /// The call panicked, no thread could run it, or none started it.
    Lost(String),
}

/// What the session's calls share.
struct Shared {
    /// The queue of the threads, made at the first call.
    jobs: Mutex<Option<Queue>>,
    limit: Duration,
    /// The calls left stuck so far.
    stuck: AtomicUsize,
}

struct Queue {
    send: mpsc::Sender<Job>,
    take: Arc<Mutex<mpsc::Receiver<Job>>>,
    /// The threads that take from it and are not stuck.
    free: usize,
}

/// One session's threads; a clone is the same threads, so that a call in
/// flight holds them without the session.
#[derive(Clone)]
pub(super) struct Worker {
    shared: Arc<Shared>,
}

impl Worker {
    pub(super) fn new(limit: Duration) -> Worker {
        Worker { shared: Arc::new(Shared { jobs: Mutex::new(None), limit, stuck: AtomicUsize::new(0) }) }
    }

    /// The limit of each call that names no other.
    pub(super) fn limit(&self) -> Duration {
        self.shared.limit
    }

    /// The calls left stuck so far.
    pub(super) fn stuck(&self) -> usize {
        self.shared.stuck.load(Ordering::Acquire)
    }

    /// Run `call` on one of the session's threads, and wait for it within
    /// the limit. The session calls [`Worker::call_within`] with its own.
    #[cfg(test)]
    pub(super) async fn call<T: Send + 'static>(&self, call: impl FnOnce() -> T + Send + 'static) -> Result<T, Failed> {
        self.call_within(self.shared.limit, call).await
    }

    /// [`Worker::call`] within `limit`: a digest of a long range reads at
    /// the speed of the disk (T-150).
    pub(super) async fn call_within<T: Send + 'static>(
        &self,
        limit: Duration,
        call: impl FnOnce() -> T + Send + 'static,
    ) -> Result<T, Failed> {
        let (started_tx, started) = oneshot::channel::<()>();
        let (done_tx, done) = oneshot::channel();
        let job: Job = Box::new(move || {
            // A call whose waiter gave up does not start.
            if started_tx.send(()).is_ok() {
                let _ = done_tx.send(call());
            }
        });
        if let Some(job) = self.queue(job) {
            // No thread of its own (a cage that limits threads): tokio's
            // pool runs it, which is better than no answer.
            tokio::task::spawn_blocking(job);
        }
        let wait = limit.saturating_mul(START_WAIT);
        match tokio::time::timeout(wait, started).await {
            Ok(Ok(())) => {}
            Ok(Err(_)) => return Err(Failed::Lost("the call failed on its thread".into())),
            Err(_) => return Err(Failed::Lost(format!("no thread took the call within {wait:?}"))),
        }
        match tokio::time::timeout(limit, done).await {
            Ok(Ok(value)) => Ok(value),
            Ok(Err(_)) => Err(Failed::Lost("the call failed on its thread".into())),
            Err(_) => {
                // The stuck thread goes back to the queue if its call ever
                // returns, or ends with the session's queue.
                self.shared.stuck.fetch_add(1, Ordering::AcqRel);
                self.left_one();
                Err(Failed::Stuck(limit))
            }
        }
    }

    /// Put `job` on the queue, with threads up to [`THREADS`]; the job back
    /// when no thread exists to take it.
    fn queue(&self, job: Job) -> Option<Job> {
        let Ok(mut jobs) = self.shared.jobs.lock() else { return Some(job) };
        let queue = jobs.get_or_insert_with(|| {
            let (send, take) = mpsc::channel::<Job>();
            Queue { send, take: Arc::new(Mutex::new(take)), free: 0 }
        });
        while queue.free < THREADS && spawn(&queue.take).is_ok() {
            queue.free += 1;
        }
        if queue.free == 0 {
            return Some(job);
        }
        queue.send.send(job).err().map(|mpsc::SendError(job)| job)
    }

    /// A thread is stuck: another takes its place.
    fn left_one(&self) {
        if let Ok(mut jobs) = self.shared.jobs.lock() {
            if let Some(queue) = jobs.as_mut() {
                queue.free = queue.free.saturating_sub(1);
                // At once, so that the calls already queued go on.
                if spawn(&queue.take).is_ok() {
                    queue.free += 1;
                }
            }
        }
    }
}

/// A thread that takes the queue's calls until the session ends.
fn spawn(take: &Arc<Mutex<mpsc::Receiver<Job>>>) -> std::io::Result<()> {
    let take = take.clone();
    std::thread::Builder::new().name("podssh-sftp".into()).spawn(move || loop {
        // The lock is held while waiting, never while a call runs.
        let job = match take.lock() {
            Ok(queue) => queue.recv(),
            Err(poisoned) => poisoned.into_inner().recv(),
        };
        let Ok(job) = job else { return };
        // A call that panics fails alone; the thread serves the next.
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(job));
    })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_call_past_its_limit_is_left_and_the_next_runs_on_a_new_thread() {
        let worker = Worker::new(Duration::from_millis(200));
        assert_eq!(worker.call(|| 7).await.unwrap(), 7);
        let (release, held) = std::sync::mpsc::channel::<()>();
        let stuck = worker.call(move || held.recv().is_ok()).await;
        assert!(matches!(stuck, Err(Failed::Stuck(_))), "{stuck:?}");
        assert_eq!(worker.stuck(), 1);
        // The session goes on while the first thread still waits.
        assert_eq!(worker.call(|| "next").await.unwrap(), "next");
        drop(release);
    }

    #[tokio::test]
    async fn a_call_that_panics_fails_alone() {
        let worker = Worker::new(Duration::from_secs(5));
        let lost = worker.call(|| -> u8 { panic!("planted") }).await;
        assert!(matches!(lost, Err(Failed::Lost(_))), "{lost:?}");
        assert_eq!(worker.call(|| 1).await.unwrap(), 1);
    }

    /// Calls side by side run side by side: four calls that each wait for
    /// all four to start end together, where one thread would never end.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn the_threads_run_calls_side_by_side() {
        let worker = Worker::new(Duration::from_secs(5));
        let barrier = Arc::new(std::sync::Barrier::new(THREADS));
        let calls = (0..THREADS).map(|n| {
            let (worker, barrier) = (worker.clone(), barrier.clone());
            tokio::spawn(async move {
                worker
                    .call(move || {
                        barrier.wait();
                        n
                    })
                    .await
            })
        });
        for call in calls.collect::<Vec<_>>() {
            assert!(call.await.unwrap().is_ok());
        }
        assert_eq!(worker.stuck(), 0);
    }

    /// The limit counts from a call's start: calls queued behind slow ones
    /// are not counted stuck while they wait.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_call_that_waits_for_a_thread_is_not_stuck() {
        let worker = Worker::new(Duration::from_millis(400));
        let calls: Vec<_> = (0..THREADS * 3)
            .map(|_| {
                let worker = worker.clone();
                tokio::spawn(async move { worker.call(|| std::thread::sleep(Duration::from_millis(150))).await })
            })
            .collect();
        for call in calls {
            assert!(call.await.unwrap().is_ok());
        }
        assert_eq!(worker.stuck(), 0);
    }
}
