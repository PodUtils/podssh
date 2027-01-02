//! The stream under a connection: when its last byte came, when it ended,
//! and a way to end it while the far side is silent.

use std::io::{Error, ErrorKind};
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::task::{Context, Poll, Waker};
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::sync::watch;
use tokio::time::Instant;

/// The bytes that go out are counted in pieces of this long, and those of the
/// last 5 s are kept: an upload can stand still for a moment, and a server
/// still works on it after its last byte went.
const SLOT: Duration = Duration::from_millis(250);
const SLOTS: u64 = 21;
/// From this much in one piece on, it is a large upload: 8 MiB/s.
pub(crate) const BULK: u64 = 2 << 20;

/// What went out in the last pieces of time, the piece `at` among them.
#[derive(Default)]
struct Out {
    at: u64,
    bytes: [u64; SLOTS as usize],
    peak: u64,
}

impl Out {
    /// `more` bytes went out in the piece `at`; the most in one piece.
    fn add(&mut self, at: u64, more: u64) -> u64 {
        if at > self.at {
            for empty in (self.at + 1..=at).rev().take(SLOTS as usize) {
                self.bytes[(empty % SLOTS) as usize] = 0;
            }
            self.at = at;
            self.peak = self.bytes.iter().copied().max().unwrap_or(0);
        }
        let slot = &mut self.bytes[(self.at % SLOTS) as usize];
        *slot = slot.saturating_add(more);
        self.peak = self.peak.max(*slot);
        self.peak
    }
}

pub(super) struct Wire {
    started: Instant,
    /// The last byte, in milliseconds from the start.
    heard: AtomicU64,
    /// A byte came.
    answered: AtomicBool,
    /// The reader and the writer that wait, or `None` once it is cut.
    waiting: Mutex<Option<[Option<Waker>; 2]>>,
    ended: watch::Sender<bool>,
    meter: OnceLock<Meter>,
}

struct Meter {
    sessions: Mutex<Out>,
    out: Mutex<Out>,
    bulk: watch::Sender<bool>,
}

impl Wire {
    pub(super) fn new() -> Arc<Wire> {
        Arc::new(Wire {
            started: Instant::now(),
            heard: AtomicU64::new(0),
            answered: AtomicBool::new(false),
            waiting: Mutex::new(Some([None, None])),
            ended: watch::channel(false).0,
            meter: OnceLock::new(),
        })
    }

    pub(super) fn watch<S>(self: &Arc<Self>, inner: S) -> Watched<S> {
        Watched { inner, wire: self.clone() }
    }

    pub(super) fn last_heard(&self) -> Instant {
        self.started + Duration::from_millis(self.heard.load(Ordering::Relaxed))
    }

    fn tick(&self) -> u64 {
        u64::try_from(self.started.elapsed().as_millis() / SLOT.as_millis()).unwrap_or(u64::MAX)
    }

    pub(super) fn measure_uploads(&self) {
        self.meter.get_or_init(|| Meter {
            sessions: Mutex::default(),
            out: Mutex::default(),
            bulk: watch::channel(false).0,
        });
    }

    fn went(&self, more: usize) -> u64 {
        let Some(meter) = self.meter.get() else { return 0 };
        let at = self.tick();
        let mut out = meter.out.lock().unwrap_or_else(PoisonError::into_inner);
        let most = out.add(at, more as u64);
        meter.bulk.send_if_modified(|bulk| std::mem::replace(bulk, most >= BULK) != (most >= BULK));
        most
    }

    /// The most bytes that went out in one [`SLOT`] of the last 5 s.
    pub(super) fn rate(&self) -> u64 {
        self.went(0)
    }

    /// Resolves once [`Wire::rate`] is [`BULK`] or more, or with `false` at
    /// the end of the stream.
    pub(super) async fn upload(&self) -> bool {
        let Some(meter) = self.meter.get() else { return false };
        let mut bulk = meter.bulk.subscribe();
        tokio::select! {
            biased;
            () = self.ended() => false,
            _ = bulk.wait_for(|bulk| *bulk) => true,
        }
    }

    /// Resolves with `limit` once no byte came for so long from the start on;
    /// never once one came, or with no limit.
    pub(super) async fn unanswered(&self, limit: Option<Duration>) -> Duration {
        if let Some(limit) = limit {
            tokio::time::sleep_until(self.started + limit).await;
            if !self.answered.load(Ordering::Relaxed) {
                return limit;
            }
        }
        std::future::pending().await
    }

    /// Resolves once nothing reads or writes the stream any more.
    pub(super) async fn ended(&self) {
        let _ = self.ended.subscribe().wait_for(|ended| *ended).await;
    }

    pub(super) fn has_ended(&self) -> bool {
        *self.ended.borrow()
    }

    /// Fail each read and write from now on, those that wait too.
    fn cut(&self) {
        let waiting = self.waiting.lock().unwrap_or_else(PoisonError::into_inner).take();
        waiting.into_iter().flatten().flatten().for_each(Waker::wake);
    }

    /// The error of a cut stream; else the caller waits for the cut too.
    fn check(&self, side: usize, cx: &Context<'_>) -> Result<(), Error> {
        match &mut *self.waiting.lock().unwrap_or_else(PoisonError::into_inner) {
            Some(waiting) => {
                if !waiting[side].as_ref().is_some_and(|w| w.will_wake(cx.waker())) {
                    waiting[side] = Some(cx.waker().clone());
                }
                Ok(())
            }
            None => Err(Error::new(ErrorKind::ConnectionAborted, "podssh ended the connection")),
        }
    }
}

impl super::SshConn {
    pub(crate) fn upload_meter(&self) -> Option<podssh_ssh::warm::upstream::Meter> {
        self.wire.meter.get()?;
        Some(self.wire.clone())
    }

    pub(crate) fn session_rate(&self) -> u64 {
        self.wire.session_bytes(0)
    }
}

impl podssh_ssh::warm::upstream::UploadMeter for Wire {
    fn sent(&self, bytes: usize) {
        self.session_bytes(bytes);
    }
}

impl Wire {
    fn session_bytes(&self, more: usize) -> u64 {
        let Some(meter) = self.meter.get() else { return 0 };
        meter.sessions.lock().unwrap_or_else(PoisonError::into_inner).add(self.tick(), more as u64)
    }
}

/// Cuts its stream when dropped.
pub(super) struct Cut(pub Arc<Wire>, pub Option<crate::ssh::transport::Carriage>);

impl Drop for Cut {
    fn drop(&mut self) {
        self.0.cut();
        if let Some(mut layer) = self.1.take() {
            layer.close();
        }
    }
}

pub(super) struct Watched<S> {
    inner: S,
    wire: Arc<Wire>,
}

impl<S> Drop for Watched<S> {
    fn drop(&mut self) {
        self.wire.ended.send_replace(true);
    }
}

impl<S: AsyncRead + Unpin> AsyncRead for Watched<S> {
    fn poll_read(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<std::io::Result<()>> {
        self.wire.check(0, cx)?;
        let before = buf.filled().len();
        let polled = Pin::new(&mut self.inner).poll_read(cx, buf);
        if buf.filled().len() > before {
            let now = u64::try_from(self.wire.started.elapsed().as_millis()).unwrap_or(u64::MAX);
            self.wire.heard.store(now, Ordering::Relaxed);
            self.wire.answered.store(true, Ordering::Relaxed);
        }
        polled
    }
}

impl<S: AsyncWrite + Unpin> AsyncWrite for Watched<S> {
    fn poll_write(mut self: Pin<&mut Self>, cx: &mut Context<'_>, data: &[u8]) -> Poll<std::io::Result<usize>> {
        self.wire.check(1, cx)?;
        let polled = Pin::new(&mut self.inner).poll_write(cx, data);
        if let Poll::Ready(Ok(n)) = polled {
            self.wire.went(n);
        }
        polled
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        self.wire.check(1, cx)?;
        Pin::new(&mut self.inner).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        self.wire.check(1, cx)?;
        Pin::new(&mut self.inner).poll_shutdown(cx)
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::ssh::transport::{Carriage, CARRIAGE_WAIT};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::UnixStream;

    #[tokio::test(start_paused = true)]
    async fn cutting_the_mux_road_releases_the_task_and_socket_after_the_goodbye_bound() {
        for answers in [false, true] {
            let (sock, mut peer) = UnixStream::pair().unwrap();
            let tasks = Arc::new(());
            let active = tasks.clone();
            let (near, mut far) = tokio::io::duplex(16);
            let road = Carriage::spawn(async move {
                let (_active, mut sock) = (active, sock);
                // SSH has let its stream go. The carriage tries its goodbye.
                assert_eq!(far.read(&mut [0]).await.unwrap(), 0);
                sock.write_u8(1).await.unwrap();
                let _ = sock.read_u8().await;
            });
            let cut = Cut(Wire::new(), Some(road));
            drop(near);
            drop(cut);
            assert_eq!(peer.read_u8().await.unwrap(), 1);
            if answers {
                peer.write_u8(2).await.unwrap();
            }
            tokio::time::advance(CARRIAGE_WAIT + Duration::from_secs(1)).await;
            tokio::task::yield_now().await;
            assert_eq!(Arc::strong_count(&tasks), 1, "the abandoned carriage still runs");
            assert_eq!(peer.read(&mut [0]).await.unwrap(), 0, "the road still holds its socket");
        }
    }

    /// Exercise the real layer on a live link. The node must see CLOSE
    /// before the carriage drops the link, even when the login failed.
    #[tokio::test(start_paused = true)]
    async fn the_mux_cut_sends_close_to_the_keeper() {
        use podssh_relay::session::{client, far, keep::Keeper, Ask, End, OsEntropy, Role, Settings};
        let settings = Settings::default();
        let (link, node) = tokio::io::duplex(4096);
        let (target, mut peer) = tokio::io::duplex(16);
        let serving = tokio::spawn(async move {
            let keeper = Keeper::new(settings.resume_deadline);
            let accepted = far::accept(node, Role::NODE, settings, &keeper.sessions, &mut OsEntropy).await.unwrap();
            let ended = keeper.run_new(accepted, target).await;
            assert!(matches!(ended.end, End::Closed(ref why) if why.is_empty()), "{ended:?}");
            assert_eq!(keeper.kept(), 0);
        });
        let client = client::start(link, Ask::New, settings, &mut OsEntropy).await.unwrap();
        let (near, app) = tokio::io::duplex(16);
        let road = Carriage::spawn(async move {
            crate::layered::roads::run(client, app, |_| std::future::pending(), |_| {}).await;
        });
        let wire = Wire::new();
        let mut login = wire.watch(near);
        let cut = Cut(wire, Some(road));
        login.write_u8(1).await.unwrap();
        assert_eq!(peer.read_u8().await.unwrap(), 1);
        drop(cut);
        assert!(login.read_u8().await.is_err());
        drop(login);
        tokio::time::timeout(CARRIAGE_WAIT, serving).await.unwrap().unwrap();
        assert_eq!(peer.read(&mut [0]).await.unwrap(), 0);
    }
}

#[cfg(test)]
mod rate_tests {
    use super::*;

    #[tokio::test]
    async fn ordinary_connections_do_not_meter_writes() {
        use tokio::io::AsyncWriteExt;
        let wire = Wire::new();
        wire.watch(tokio::io::sink()).write_all(b"abc").await.unwrap();
        assert_eq!(wire.rate(), 0);
    }

    #[test]
    fn a_full_bucket_stays_full_until_it_expires() {
        let mut out = Out::default();
        assert_eq!(out.add(0, u64::MAX), u64::MAX);
        assert_eq!(out.add(0, 1), u64::MAX);
        assert_eq!(out.add(SLOTS, 7), 7);
        assert_eq!(out.add(u64::MAX, 1), 1);
        assert_eq!(out.add(u64::MAX, 1), 2);
    }

    /// A large upload counts from its first megabytes on, and for 5 s after
    /// its last; a long quiet time leaves nothing of it.
    #[test]
    fn the_most_of_the_last_seconds_counts() {
        let mut out = Out::default();
        for (at, more, most) in [
            (0, 10, 10),
            (0, 30, 40),
            (1, 5, 40),
            (SLOTS - 1, 0, 40),
            (SLOTS, 0, 5),
            (SLOTS + 1, 0, 0),
            (SLOTS + 2, 9, 9),
            (4_000_000_000, 1, 1),
            // A clock that two readers ask at once can seem to go back.
            (3_999_999_999, 2, 3),
        ] {
            assert_eq!(out.add(at, more), most, "{at}");
        }
    }
}
