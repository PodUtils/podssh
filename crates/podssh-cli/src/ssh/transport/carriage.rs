//! The task of a road that carries a session in the resumable layer, and what
//! it tells of the session's link. The layer brings a lost link back by
//! itself, until its own deadline; who holds the connection above it hears
//! nothing meanwhile, and cannot tell that from a machine that is gone. So
//! the task says it here: a mux keeps such a connection with its commands,
//! where it gives up one whose transport ends with its link
//! (`crate::mux::engine::link`).

use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::task::{Context, Poll};
use std::time::Duration;

use podssh_relay::session::client::Client;
use podssh_relay::session::deadline::client_wait;
use podssh_relay::session::resume::Note;
use podssh_relay::session::Settings;
use tokio::sync::oneshot;
use tokio::time::Instant;

/// A session's link that is away.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Away {
    /// When the layer said that it is lost.
    pub lost: Instant,
    /// When the session ends at the latest with no new link.
    pub until: Instant,
}

/// What a road's task knows of its session's link.
#[derive(Default)]
pub(crate) struct Link(Mutex<Facts>);

#[derive(Default)]
struct Facts {
    /// How long the session waits for a new link.
    keeps: Option<Duration>,
    lost: Option<Instant>,
    /// A spare that takes over tries its handshake before the resume loop.
    spare: bool,
    window: Option<Instant>,
    // A relay leg can keep its socket after the pipe to the layer closes.
    legs: Vec<tokio::task::AbortHandle>,
    closing: bool,
    finished: bool,
}

impl Facts {
    fn release_legs(&mut self) {
        if self.closing && self.finished {
            self.legs.drain(..).for_each(|leg| leg.abort());
        }
    }
}

/// Remember even a losing leg whose JoinHandle the race already let go.
pub(crate) fn leg<T>(task: &tokio::task::JoinHandle<T>) {
    here(|facts| {
        facts.legs.retain(|leg| !leg.is_finished());
        facts.legs.push(task.abort_handle());
    });
}

impl Link {
    fn facts(&self) -> MutexGuard<'_, Facts> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Only a completed handshake with resumes enabled gives this promise.
    pub(crate) fn resumes(&self) -> bool {
        self.facts().keeps.is_some()
    }

    pub(crate) fn away(&self) -> Option<Away> {
        let facts = self.facts();
        let lost = facts.lost?;
        Some(Away { lost, until: facts.window.unwrap_or(lost) + facts.keeps? })
    }
}

tokio::task_local! {
    /// The link of the road whose task runs.
    static HERE: Arc<Link>;
}

fn here(tell: impl FnOnce(&mut Facts)) {
    let _ = HERE.try_with(|link| tell(&mut link.facts()));
}

/// The layer carries the session of `client` from now on, in a road's task:
/// keep the same deadline as the resume loop.
pub(crate) fn begins<L>(client: Client<L>, settings: &Settings) -> Client<L>
where
    L: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send + 'static,
{
    let Some(established) = client.established().filter(|_| settings.resumes) else { return client };
    let keeps = client_wait(settings, established.peer_deadline);
    here(|facts| facts.keeps = Some(keeps));
    client
}

/// A step of the session across its links.
pub(crate) fn noted(note: &Note) {
    match note {
        Note::Spare { .. } => here(|facts| facts.spare = true),
        Note::SpareClosed { .. } => here(|facts| facts.spare = false),
        Note::Lost { .. } => here(|facts| {
            let now = Instant::now();
            facts.lost = Some(now);
            facts.window = facts.spare.then(|| now + podssh_relay::session::client::HANDSHAKE_LIMIT);
        }),
        // In resume::run the failed takeover goes straight to the resume
        // loop. Its deadline starts here, not at the start of the handshake.
        Note::Retry { wait, .. } if wait.is_zero() => here(|facts| {
            if facts.spare {
                facts.window = Some(Instant::now());
                facts.spare = false;
            }
        }),
        Note::Resumed { .. } | Note::Moved { .. } => here(|facts| {
            facts.lost = None;
            facts.spare = false;
        }),
        _ => {}
    }
}

/// The task that carries a session in the layer. It is ready once the task
/// ended: its `CLOSE` went out, and its last line was said.
pub struct Carriage {
    done: oneshot::Receiver<()>,
    stop: Option<oneshot::Sender<()>>,
    link: Arc<Link>,
}

/// The other end of a [`Carriage`], for the task that carries the session.
pub struct Carrying {
    ended: oneshot::Sender<()>,
    stop: oneshot::Receiver<()>,
    link: Arc<Link>,
}

impl Carrying {
    /// Run `work`, the whole of the task.
    pub async fn run<F: Future>(self, work: F) {
        let running = async {
            tokio::pin!(work);
            let closing = tokio::select! {
                _ = &mut work => false,
                Ok(()) = self.stop => true,
            };
            if closing {
                let _ = tokio::time::timeout(super::CARRIAGE_WAIT, work).await;
            }
        };
        HERE.scope(self.link.clone(), running).await;
        let mut facts = self.link.facts();
        facts.finished = true;
        facts.release_legs();
        let _ = self.ended.send(());
    }
}

impl Carriage {
    /// One whose task the caller starts, on a thread of its choice.
    pub fn new() -> (Carriage, Carrying) {
        let (ended, done) = oneshot::channel();
        let link = Arc::new(Link::default());
        let (stop, stopping) = oneshot::channel();
        (Carriage { done, stop: Some(stop), link: link.clone() }, Carrying { ended, stop: stopping, link })
    }

    /// `work` on a task of its own.
    pub fn spawn<F>(work: F) -> Carriage
    where
        F: Future + Send + 'static,
    {
        let (carriage, carrying) = Carriage::new();
        tokio::spawn(carrying.run(work));
        carriage
    }

    /// Keep the road owned while its caller waits for the first stream.
    pub(crate) async fn opening<T>(&mut self, ready: impl Future<Output = T>) -> T {
        struct Opening<'a>(Option<&'a mut Carriage>);
        impl Drop for Opening<'_> {
            fn drop(&mut self) {
                if let Some(road) = self.0.take() {
                    road.close();
                }
            }
        }

        let mut opening = Opening(Some(self));
        let answer = ready.await;
        opening.0 = None;
        answer
    }

    /// The stream was cut. Give the layer time to send CLOSE on its own runtime.
    pub(crate) fn close(&mut self) {
        let mut facts = self.link.facts();
        facts.closing = true;
        facts.release_legs();
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
    }

    pub(super) fn runs(&mut self) -> bool {
        matches!(self.done.try_recv(), Err(oneshot::error::TryRecvError::Empty))
    }

    /// What tells of the session's link, for as long as anybody asks.
    pub(crate) fn link(&self) -> Arc<Link> {
        self.link.clone()
    }
}

#[cfg(test)]
impl From<oneshot::Receiver<()>> for Carriage {
    fn from(done: oneshot::Receiver<()>) -> Carriage {
        Carriage { done, stop: None, link: Arc::default() }
    }
}

impl Future for Carriage {
    type Output = <oneshot::Receiver<()> as Future>::Output;

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        Pin::new(&mut self.done).poll(cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(start_paused = true)]
    async fn a_cancelled_open_leaves_no_carriage_or_relay_leg() {
        use tokio::io::AsyncReadExt;
        let (sock, mut peer) = tokio::io::duplex(16);
        let (started, ready) = oneshot::channel();
        let mut road = Carriage::spawn(async move {
            let child = tokio::spawn(async move {
                let _sock = sock;
                std::future::pending::<()>().await;
            });
            leg(&child);
            let _ = started.send(());
            std::future::pending::<()>().await;
        });
        let (polled, waiting) = oneshot::channel();
        let wait = tokio::spawn(async move {
            road.opening(async {
                let _ = polled.send(());
                std::future::pending::<()>().await;
            })
            .await;
        });
        ready.await.unwrap();
        waiting.await.unwrap();
        wait.abort();
        let _ = wait.await;
        let eof = tokio::time::timeout(super::super::CARRIAGE_WAIT + Duration::from_secs(1), peer.read_u8()).await;
        assert_eq!(eof.expect("the child socket closed").unwrap_err().kind(), std::io::ErrorKind::UnexpectedEof);
    }

    /// A spare has its own handshake timeout. A failure starts the usual
    /// window, with the original time of loss still visible to the user.
    #[tokio::test(start_paused = true)]
    async fn a_failed_spare_starts_the_resume_window() {
        let (task, carrying) = Carriage::new();
        let link = task.link();
        let keeps = Duration::from_secs(600);
        link.facts().keeps = Some(keeps);
        carrying
            .run(async {
                noted(&Note::Spare { quiet: Duration::from_secs(10) });
                assert_eq!(link.away(), None);
                let lost = Instant::now();
                noted(&Note::Lost { why: String::new() });
                let bound = podssh_relay::session::client::HANDSHAKE_LIMIT;
                assert_eq!(link.away().unwrap().until, lost + bound + keeps);
                tokio::time::sleep(Duration::from_secs(12)).await;
                noted(&Note::Retry { why: String::new(), wait: Duration::ZERO });
                let until = Instant::now() + keeps;
                tokio::time::sleep(Duration::from_secs(1)).await;
                noted(&Note::Retry { why: String::new(), wait: Duration::from_secs(2) });
                assert_eq!(link.away(), Some(Away { lost, until }));
            })
            .await;
    }
}
