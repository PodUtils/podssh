//! The rules of the open sessions, against a stand-in server with a limit,
//! an answer that takes a second, and a count of what it was asked. The
//! clock is paused, so each time here is exact.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};

use super::*;

const FLIGHT: Duration = Duration::from_secs(1);

#[derive(Default)]
struct Server {
    open: AtomicUsize,
    asked: AtomicUsize,
    limit: AtomicUsize,
    gone: AtomicBool,
    /// How long after its end a session still counts, in milliseconds.
    lag: AtomicUsize,
    /// What a session that opens now is like.
    kind: AtomicUsize,
}

/// A session at the stand-in: it counts until it is closed.
struct Session {
    server: Arc<Server>,
    closed: Arc<AtomicBool>,
}

impl Drop for Session {
    fn drop(&mut self) {
        let (server, lag) = (self.server.clone(), self.server.lag.load(SeqCst));
        if lag == 0 {
            server.open.fetch_sub(1, SeqCst);
        } else if let Ok(runtime) = tokio::runtime::Handle::try_current() {
            runtime.spawn(async move {
                tokio::time::sleep(Duration::from_millis(lag as u64)).await;
                server.open.fetch_sub(1, SeqCst);
            });
        }
    }
}

struct Opener(Arc<Server>);

impl Open for Opener {
    type Channel = Session;

    fn open(&self) -> BoxFuture<'_, Result<Session, NotOpened>> {
        let server = self.0.clone();
        server.asked.fetch_add(1, SeqCst);
        Box::pin(async move {
            tokio::time::sleep(FLIGHT / 2).await;
            let taken = server.open.load(SeqCst) < server.limit.load(SeqCst);
            if taken {
                server.open.fetch_add(1, SeqCst);
            }
            tokio::time::sleep(FLIGHT / 2).await;
            match (server.gone.load(SeqCst), taken) {
                (true, _) => Err(NotOpened::Ended("gone".into())),
                (_, true) => Ok(Session { server, closed: Default::default() }),
                (_, false) => Err(NotOpened::Refused("open failed".into())),
            }
        })
    }

    fn poll_closed(session: &mut Session, _: &mut Context<'_>) -> Poll<()> {
        match session.closed.load(SeqCst) {
            true => Poll::Ready(()),
            false => Poll::Pending,
        }
    }

    fn close(session: Session) {
        drop(session);
    }

    fn kind(&self) -> u32 {
        self.0.kind.load(SeqCst) as u32
    }

    fn ended(&self) -> bool {
        self.0.gone.load(SeqCst)
    }
}

fn pool(limit: usize, ahead: usize) -> (Arc<Sessions<Opener>>, Arc<Server>) {
    let server = Arc::new(Server { limit: AtomicUsize::new(limit), ..Server::default() });
    let (sessions, opener) = Sessions::new(Opener(server.clone()), ahead);
    tokio::spawn(opener);
    (Arc::new(sessions), server)
}

/// A client that runs for `work` and says how long it waited for its place.
fn client(sessions: &Arc<Sessions<Opener>>, work: Duration) -> tokio::task::JoinHandle<Result<Duration, NotOpened>> {
    let sessions = sessions.clone();
    tokio::spawn(async move {
        let asked = Instant::now();
        let (session, place) = sessions.get().await?;
        let waited = asked.elapsed();
        tokio::time::sleep(work).await;
        // The server closes the session, then the place is free.
        drop(session);
        drop(place);
        Ok(waited)
    })
}

/// Open ahead: a client pays nothing, and the open ones are made up again.
/// With none ahead each client pays the open.
#[tokio::test(start_paused = true)]
async fn an_open_session_costs_no_flight() {
    for (ahead, cost) in [(3, Duration::ZERO), (0, FLIGHT)] {
        let (sessions, server) = pool(10, ahead);
        tokio::time::sleep(FLIGHT * 2).await;
        assert_eq!(sessions.counts().spares, ahead);
        for _ in 0..5 {
            assert_eq!(client(&sessions, FLIGHT).await.unwrap(), Ok(cost), "{ahead} ahead");
        }
        tokio::time::sleep(FLIGHT * 2).await;
        assert_eq!(server.open.load(SeqCst), ahead, "what is open once each client went");
    }
}

/// A session that waits open is replaced when new ones are of another kind,
/// one that a client holds is not, and a client that comes meanwhile gets one.
#[tokio::test(start_paused = true)]
async fn open_sessions_of_an_old_kind_are_replaced() {
    let (sessions, server) = pool(4, 3);
    tokio::time::sleep(FLIGHT * 2).await;
    server.kind.store(1, SeqCst);
    let works = client(&sessions, FLIGHT * 20);
    tokio::time::sleep(FLIGHT / 4).await;
    assert_eq!(client(&sessions, FLIGHT).await.unwrap().map(|waited| waited <= FLIGHT * 2), Ok(true));
    tokio::time::sleep(FLIGHT * 4).await;
    let kinds: Vec<u32> = sessions.shared.lock().spares.iter().map(|(kind, _)| *kind).collect();
    assert_eq!(kinds, [1, 1, 1]);
    assert_eq!(server.open.load(SeqCst), 4, "the one that works, and three that wait");
    assert!(!works.is_finished());
}

/// More clients than the server takes sessions, with any number ahead: each
/// gets one, none is refused, and those open ahead keep no place from them.
#[tokio::test(start_paused = true)]
async fn at_the_limit_a_client_waits_for_a_session_that_ends() {
    for (limit, ahead, clients) in [(10usize, 3usize, 28usize), (10, 8, 12), (1, 3, 4), (2, 0, 5), (3, 3, 3)] {
        let (sessions, server) = pool(limit, ahead);
        let running: Vec<_> = (0..clients).map(|_| client(&sessions, FLIGHT * 5)).collect();
        let started = Instant::now();
        for one in running {
            let waited = one.await.unwrap();
            assert!(waited.is_ok(), "limit {limit}, {ahead} ahead, {clients} clients: {waited:?}");
        }
        // Rounds of `limit` clients, each with one flight of the open.
        let rounds = clients.div_ceil(limit) as u32;
        let most = (FLIGHT * 5 + FLIGHT + PROBE) * rounds;
        assert!(started.elapsed() <= most, "limit {limit}, {ahead} ahead: {:?}", started.elapsed());
        let asked = server.asked.load(SeqCst);
        assert!(asked <= clients + ahead + 12 + limit * 2, "limit {limit}: {asked} opens for {clients} clients");
    }
}

/// A server that frees a place some time after its session ended, as sshd
/// frees it after it read our next open: no client is refused for that, and
/// the limit is not read too low.
#[tokio::test(start_paused = true)]
async fn a_refusal_right_after_an_end_is_asked_again() {
    for (limit, ahead) in [(1usize, 0usize), (1, 3), (10, 3)] {
        let (sessions, server) = pool(limit, ahead);
        // Longer than half a flight: the next open comes before the place is
        // free.
        server.lag.store(700, SeqCst);
        for n in 0..5 {
            let round: Vec<_> = (0..limit).map(|_| client(&sessions, FLIGHT)).collect();
            for one in round {
                let got = one.await.unwrap();
                assert!(got.is_ok(), "limit {limit}, {ahead} ahead, client {n}: {got:?}");
            }
        }
        tokio::time::sleep(QUIET).await;
        assert!(sessions.counts().most.is_none_or(|most| most == limit), "{:?} of {limit}", sessions.counts());
    }
}

/// Sessions that ended at the server and are held here a moment longer, as
/// their last output is on its way to a client, do not raise the limit that
/// people read. A server that really takes more does.
#[tokio::test(start_paused = true)]
async fn the_limit_is_the_servers_and_not_what_is_still_held_here() {
    let (sessions, server) = pool(10, 0);
    let slow = |work: Duration| {
        let sessions = sessions.clone();
        tokio::spawn(async move {
            let (session, place) = sessions.get().await.unwrap();
            tokio::time::sleep(work).await;
            drop(session);
            tokio::time::sleep(SETTLE / 2).await;
            drop(place);
        })
    };
    let running: Vec<_> = (0..60).map(|n| slow(FLIGHT + Duration::from_millis(37 * n))).collect();
    let mut seen = 0;
    while !running.iter().all(|one| one.is_finished()) {
        tokio::time::sleep(Duration::from_millis(50)).await;
        if let Some(most) = sessions.counts().most {
            assert!(most <= 10, "{most} of 10");
            seen += 1;
        }
    }
    assert!(seen > 50, "the limit was reached");

    server.limit.store(14, SeqCst);
    let running: Vec<_> = (0..14).map(|_| client(&sessions, FLIGHT * 60)).collect();
    tokio::time::sleep(FLIGHT * 40).await;
    assert_eq!(sessions.counts().most, Some(14));
    drop(running);
}

/// A refusal with nothing of ours open is no limit: it is said at once, and
/// nothing is opened ahead for a while. The next client asks again.
#[tokio::test(start_paused = true)]
async fn a_refusal_with_none_open_is_said_at_once() {
    let (sessions, server) = pool(0, 3);
    tokio::time::sleep(FLIGHT * 2).await;
    assert_eq!(server.asked.load(SeqCst), 3);
    tokio::time::sleep(QUIET / 2).await;
    assert_eq!(server.asked.load(SeqCst), 3, "opened ahead again in the quiet time");
    let started = Instant::now();
    assert_eq!(client(&sessions, FLIGHT).await.unwrap(), Err(NotOpened::Refused("open failed".into())));
    assert_eq!(started.elapsed(), FLIGHT);
    assert_eq!(server.asked.load(SeqCst), 4);
    server.limit.store(10, SeqCst);
    assert_eq!(client(&sessions, FLIGHT).await.unwrap(), Ok(FLIGHT));
    tokio::time::sleep(QUIET * 2).await;
    assert_eq!(sessions.counts().spares, 3, "ahead again after the quiet time");
}

/// A client that takes a refusal for its answer: an open session at once,
/// the last one too, and at the limit the server's own words, in one flight.
/// Those open ahead make no refusal that would not have been.
#[tokio::test(start_paused = true)]
async fn a_client_may_take_the_refusal_at_the_limit() {
    for ahead in [0, 3] {
        let (sessions, _server) = pool(5, ahead);
        tokio::time::sleep(FLIGHT * 2).await;
        let asks: Vec<_> = (0..7)
            .map(|_| {
                let sessions = sessions.clone();
                tokio::spawn(async move {
                    let asked = Instant::now();
                    (sessions.get_or_refusal().await, asked.elapsed())
                })
            })
            .collect();
        let mut held = Vec::new();
        for ask in asks {
            let (got, took) = ask.await.unwrap();
            assert!(took <= FLIGHT * 2, "{ahead} ahead: {took:?}");
            held.push(got);
        }
        assert_eq!(held.iter().filter(|got| got.is_ok()).count(), 5, "{ahead} ahead");
    }
}

/// A client that gives up leaves its place, and a session that was on its
/// way to it serves the next.
#[tokio::test(start_paused = true)]
async fn a_client_that_gives_up_costs_nobody_a_session() {
    let (sessions, server) = pool(1, 0);
    let first = client(&sessions, FLIGHT * 10);
    tokio::time::sleep(FLIGHT * 2).await;
    let (second, third) = (client(&sessions, FLIGHT), client(&sessions, FLIGHT));
    tokio::time::sleep(FLIGHT).await;
    assert_eq!(sessions.counts().waiting, 2);
    second.abort();
    let _ = second.await;
    assert_eq!(sessions.counts().waiting, 1);
    assert!(first.await.unwrap().is_ok());
    assert!(third.await.unwrap().is_ok());
    assert_eq!((sessions.counts().held, server.open.load(SeqCst)), (0, sessions.counts().spares));
}

/// A session that the server closed while nobody used it is not given out.
#[tokio::test(start_paused = true)]
async fn a_session_that_the_server_closed_is_not_given_out() {
    let (sessions, _server) = pool(10, 2);
    tokio::time::sleep(FLIGHT * 2).await;
    for spare in &sessions.shared.lock().spares {
        spare.1.closed.store(true, SeqCst);
    }
    assert_eq!(client(&sessions, FLIGHT).await.unwrap(), Ok(FLIGHT), "a new one was opened for it");
}

/// The end of the connection is heard through a session that waits open, with
/// nobody asking for one.
#[tokio::test(start_paused = true)]
async fn an_open_session_hears_the_end_of_the_connection() {
    let (sessions, server) = pool(10, 1);
    tokio::time::sleep(FLIGHT * 2).await;
    server.gone.store(true, SeqCst);
    for spare in &sessions.shared.lock().spares {
        spare.1.closed.store(true, SeqCst);
    }
    // The stand-in wakes nobody: a look does.
    sessions.shared.look.notify_one();
    tokio::time::timeout(FLIGHT, sessions.ended()).await.expect("the end was not heard");
}

/// The end of the connection: each client that waits hears it, and so does
/// each that comes after.
#[tokio::test(start_paused = true)]
async fn the_end_of_the_connection_is_said_to_each_client() {
    let (sessions, server) = pool(10, 0);
    server.gone.store(true, SeqCst);
    let waiting: Vec<_> = (0..3).map(|_| client(&sessions, FLIGHT)).collect();
    for one in waiting {
        assert_eq!(one.await.unwrap(), Err(NotOpened::Ended("gone".into())));
    }
    assert_eq!(client(&sessions, FLIGHT).await.unwrap(), Err(NotOpened::Ended("gone".into())));
}
