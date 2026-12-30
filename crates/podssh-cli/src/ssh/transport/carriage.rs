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
    link: Arc<Link>,
}

/// The other end of a [`Carriage`], for the task that carries the session.
pub struct Carrying {
    ended: oneshot::Sender<()>,
    link: Arc<Link>,
}

impl Carrying {
    /// Run `work`, the whole of the task.
    pub async fn run<F: Future>(self, work: F) {
        HERE.scope(self.link, work).await;
        let _ = self.ended.send(());
    }
}

impl Carriage {
    /// One whose task the caller starts, on a thread of its choice.
    pub fn new() -> (Carriage, Carrying) {
        let (ended, done) = oneshot::channel();
        let link = Arc::new(Link::default());
        (Carriage { done, link: link.clone() }, Carrying { ended, link })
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
        Carriage { done, link: Arc::default() }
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
