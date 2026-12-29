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
use podssh_relay::session::{Hearing, Settings};
use tokio::sync::oneshot;
use tokio::time::Instant;

/// A question of the layer that waits this long puts the link in doubt: the
/// layer finds within half a minute whether it is lost.
const DOUBT: Duration = Duration::from_secs(1);

/// A session's link that is away, or in doubt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Away {
    /// When the layer said that it is lost; `None` while it is only in doubt.
    pub lost: Option<Instant>,
    /// When the session ends at the latest with no new link, where the road
    /// knows it.
    pub until: Option<Instant>,
}

/// What a road's task knows of its session's link.
#[derive(Default)]
struct Link(Mutex<Facts>);

#[derive(Default)]
struct Facts {
    /// The layer carries the session, and makes a new link for a lost one.
    resumes: bool,
    hearing: Option<Arc<Hearing>>,
    /// How long the session waits for a new link.
    keeps: Option<Duration>,
    lost: Option<Instant>,
}

impl Link {
    fn facts(&self) -> MutexGuard<'_, Facts> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn away(&self, now: Instant) -> Option<Away> {
        let facts = self.facts();
        if !facts.resumes {
            return None;
        }
        if let Some(lost) = facts.lost {
            return Some(Away { lost: Some(lost), until: facts.keeps.map(|keeps| lost + keeps) });
        }
        let doubt = facts.hearing.as_ref().and_then(|hearing| hearing.silent(now, DOUBT));
        doubt.map(|_| Away { lost: None, until: None })
    }
}

tokio::task_local! {
    /// The link of the road whose task runs.
    static HERE: Arc<Link>;
}

fn here(tell: impl FnOnce(&mut Facts)) {
    let _ = HERE.try_with(|link| tell(&mut link.facts()));
}

/// The session's own `hearing` is `shared`: a client has one.
pub(crate) fn hears(shared: &Arc<Hearing>) {
    here(|facts| facts.hearing = Some(shared.clone()));
}

/// The layer carries the session of `client` from now on, in a road's task:
/// what it told of itself, and its hearing where no caller gave one.
pub(crate) fn begins<L>(client: Client<L>, settings: &Settings) -> Client<L>
where
    L: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send + 'static,
{
    let Some(established) = client.established().filter(|_| settings.resumes) else { return client };
    let keeps = client_wait(settings, established.peer_deadline);
    let mut own = None;
    here(|facts| {
        (facts.resumes, facts.keeps) = (true, Some(keeps));
        if facts.hearing.is_none() {
            own = Some(facts.hearing.get_or_insert_default().clone());
        }
    });
    match own {
        Some(hearing) => client.with_hearing(hearing),
        None => client,
    }
}

/// [`begins`], for a road whose driver shows no client, only its `hearing`:
/// how long the far end keeps the session is not known then.
#[cfg_attr(not(feature = "iroh"), allow(dead_code))]
pub(crate) fn begins_unseen(hearing: &Arc<Hearing>, settings: &Settings) {
    here(|facts| (facts.resumes, facts.hearing) = (settings.resumes, Some(hearing.clone())));
}

/// A step of the session across its links.
pub(crate) fn noted(note: &Note) {
    match note {
        Note::Lost { .. } => here(|facts| facts.lost = facts.lost.or_else(|| Some(Instant::now()))),
        Note::Resumed { .. } | Note::Moved { .. } => here(|facts| facts.lost = None),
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
    pub(crate) fn link(&self) -> impl Fn() -> Option<Away> + Send + Sync + use<> {
        let link = self.link.clone();
        move || link.away(Instant::now())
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
