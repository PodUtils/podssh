//! A machine that a test plays: what its dials do, and what its connections
//! answer. It keeps the counts that each test and the random run check.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, SystemTime};

use tokio::sync::{watch, Semaphore};
use tokio::time::Instant;

use super::{
    Away, BoxFuture, Conn, DialFailed, Dialer, Hurry, Kind, Link, Place, Refused, Say, Settings, Slots, State, Ticket,
    Toward,
};

pub(super) const fn secs(n: u64) -> Duration {
    Duration::from_secs(n)
}

pub(super) const fn millis(n: u64) -> Duration {
    Duration::from_millis(n)
}

/// How long the layer takes to find that a link is lost.
pub(super) const FOUND: Duration = secs(30);

/// What one dial does after its time.
#[derive(Debug, Clone)]
pub(super) enum Plan {
    Up(Duration),
    Fails(Duration, Kind, &'static str),
    Hangs,
}

#[derive(Default)]
pub(super) struct Facts {
    /// The plans of the next dials of each way; with none left, `usual`.
    pub next: VecDeque<Plan>,
    pub usual: Vec<Plan>,
    /// When each dial began, its way and its settings' name.
    pub dials: Vec<(Instant, usize, &'static str)>,
    pub conns: Vec<Arc<Wire>>,
}

/// The machine, shared by its dialers: a change of settings is a dialer with
/// another `tag` of the same machine.
#[derive(Default)]
pub(super) struct Machine {
    pub facts: Mutex<Facts>,
    pub dialing: AtomicUsize,
    pub dialing_most: AtomicUsize,
    /// What stands for the key files.
    pub keys: AtomicU64,
}

impl Machine {
    pub(super) fn new(usual: Vec<Plan>) -> Arc<Machine> {
        let machine = Arc::new(Machine::default());
        machine.lock().usual = usual;
        machine
    }

    pub(super) fn lock(&self) -> MutexGuard<'_, Facts> {
        self.facts.lock().unwrap()
    }

    pub(super) fn then(&self, plans: impl IntoIterator<Item = Plan>) {
        self.lock().next.extend(plans);
    }

    pub(super) fn dialer(self: &Arc<Self>, tag: &'static str) -> Script {
        Script { machine: self.clone(), tag }
    }

    pub(super) fn wire(&self, at: usize) -> Arc<Wire> {
        self.lock().conns[at].clone()
    }

    /// The ways of the dials so far.
    pub(super) fn ways(&self) -> Vec<usize> {
        self.lock().dials.iter().map(|d| d.1).collect()
    }

    pub(super) fn dials(&self) -> usize {
        self.lock().dials.len()
    }

    /// The connections that have not ended.
    pub(super) fn open(&self) -> usize {
        self.lock().conns.iter().filter(|w| w.ended().is_none()).count()
    }
}

/// A count that a dropped future gives back too.
struct Counted<'a>(&'a AtomicUsize);

impl Drop for Counted<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, SeqCst);
    }
}

pub(super) struct Script {
    machine: Arc<Machine>,
    tag: &'static str,
}

impl Dialer for Script {
    type Conn = Wired;

    fn dial(&self, way: usize, answer: Option<Duration>) -> BoxFuture<'_, Result<Wired, DialFailed>> {
        Box::pin(async move {
            let machine = &*self.machine;
            let now = machine.dialing.fetch_add(1, SeqCst) + 1;
            let _counted = Counted(&machine.dialing);
            machine.dialing_most.fetch_max(now, SeqCst);
            let plan = {
                let mut facts = machine.lock();
                facts.dials.push((Instant::now(), way, self.tag));
                facts.next.pop_front().unwrap_or_else(|| facts.usual[way].clone())
            };
            match plan {
                Plan::Hangs => {
                    let Some(limit) = answer else { return std::future::pending().await };
                    tokio::time::sleep(limit).await;
                    let text = format!("no SSH server answered within {} s", limit.as_secs());
                    Err(DialFailed { code: super::NO_ANSWER, kind: Kind::Retry, text, exit_code: None })
                }
                Plan::Fails(after, kind, code) => {
                    tokio::time::sleep(after).await;
                    let exit_code = Some(if kind == Kind::Retry { 75 } else { 77 });
                    Err(DialFailed { code, kind, text: format!("{code} over way {way}"), exit_code })
                }
                Plan::Up(after) => {
                    tokio::time::sleep(after).await;
                    let wire = Arc::new(Wire::new(way, self.tag));
                    machine.lock().conns.push(wire.clone());
                    Ok(Wired(wire))
                }
            }
        })
    }

    fn keys(&self) -> u64 {
        self.machine.keys.load(SeqCst)
    }

    fn ways(&self) -> usize {
        self.machine.lock().usual.len()
    }
}

/// How a connection of the machine ended: by the link, or by the test.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum End {
    /// The link ended it: with so much work, and this long after its last
    /// byte.
    Link {
        work: usize,
        quiet: Duration,
    },
    Cut,
    /// The layer under it gave its session up, and why.
    GaveUp(&'static str),
}

pub(super) struct Wire {
    pub way: usize,
    pub tag: &'static str,
    /// Whether the machine answers now.
    answers: watch::Sender<bool>,
    end: watch::Sender<Option<End>>,
    heard: Mutex<Instant>,
    work: AtomicUsize,
    pub probes: AtomicUsize,
    /// How often the link read the time of the last byte.
    pub looks: AtomicUsize,
    /// The far side listens for somebody on it.
    pub listens: AtomicBool,
    pub resumes: AtomicBool,
    /// Its way ends by itself where it broke: how long to wait for it.
    pub patience: Mutex<Duration>,
    /// Its road is away.
    away: Mutex<Option<Away>>,
}

impl Wire {
    fn new(way: usize, tag: &'static str) -> Wire {
        Wire {
            way,
            tag,
            answers: watch::channel(true).0,
            end: watch::channel(None).0,
            heard: Mutex::new(Instant::now()),
            work: AtomicUsize::new(0),
            probes: AtomicUsize::new(0),
            looks: AtomicUsize::new(0),
            listens: AtomicBool::new(false),
            resumes: AtomicBool::default(),
            patience: Mutex::default(),
            away: Mutex::default(),
        }
    }

    pub(super) fn answer(&self, on: bool) {
        self.answers.send_replace(on);
    }

    pub(super) fn cut(&self) {
        self.close(End::Cut);
    }

    /// Its road goes: the layer under it finds that after 30 s, and gives it
    /// up `keeps` later, as a node does that keeps a session so long.
    pub(super) fn leave(self: &Arc<Self>, keeps: Duration) {
        self.answer(false);
        self.resumes.store(true, SeqCst);
        let wire = self.clone();
        tokio::spawn(async move {
            tokio::time::sleep(FOUND).await;
            let lost = Instant::now();
            {
                let mut away = wire.away.lock().unwrap();
                if wire.answering() {
                    return;
                }
                *away = Some(Away { lost, until: lost + keeps });
            }
            tokio::time::sleep(keeps).await;
            if wire.away.lock().unwrap().is_some_and(|away| away.lost == lost) {
                wire.close(End::GaveUp("no new link in time"));
            }
        });
    }

    pub(super) fn is_away(&self) -> bool {
        self.away.lock().unwrap().is_some()
    }

    pub(super) fn has_road(&self) {
        *self.away.lock().unwrap() = None;
    }

    /// Its road is back, and so are its answers a moment later.
    pub(super) async fn comes_back(&self) {
        self.has_road();
        tokio::time::sleep(millis(1500)).await;
        self.answer(true);
    }

    /// The far side does not know the session any more.
    pub(super) fn forgotten(&self) {
        self.close(End::GaveUp("the far end does not know the session"));
    }

    fn close(&self, end: End) {
        self.end.send_if_modified(|e| e.is_none() && e.replace(end).is_none());
    }

    pub(super) fn ended(&self) -> Option<End> {
        *self.end.borrow()
    }

    /// A byte of output came.
    pub(super) fn hear(&self) {
        *self.heard.lock().unwrap() = Instant::now();
    }

    pub(super) fn last_heard(&self) -> Instant {
        *self.heard.lock().unwrap()
    }

    pub(super) fn begin(&self) {
        self.work.fetch_add(1, SeqCst);
    }

    pub(super) fn finish(&self) {
        self.work.fetch_sub(1, SeqCst);
    }

    pub(super) fn work(&self) -> usize {
        self.work.load(SeqCst)
    }

    pub(super) fn answering(&self) -> bool {
        *self.answers.borrow()
    }
}

pub(super) struct Wired(pub Arc<Wire>);

impl Conn for Wired {
    fn closed(&self) -> BoxFuture<'_, String> {
        Box::pin(async {
            let end = self.0.end.subscribe().wait_for(Option::is_some).await.map(|end| *end);
            match end {
                Ok(Some(End::GaveUp(why))) => why.to_string(),
                _ => "the test cut it".to_string(),
            }
        })
    }

    fn probe(&self) -> BoxFuture<'_, Result<Duration, ()>> {
        self.0.probes.fetch_add(1, SeqCst);
        Box::pin(async {
            let started = Instant::now();
            tokio::time::sleep(millis(40)).await;
            let _ = self.0.answers.subscribe().wait_for(|on| *on).await;
            self.0.hear();
            Ok(started.elapsed())
        })
    }

    fn last_heard(&self) -> Instant {
        self.0.looks.fetch_add(1, SeqCst);
        *self.0.heard.lock().unwrap()
    }

    fn busy(&self) -> usize {
        self.0.work()
    }

    fn awaited(&self) -> bool {
        self.busy() > 0 || self.0.listens.load(SeqCst)
    }

    fn resumes(&self) -> bool {
        self.0.resumes.load(SeqCst)
    }

    fn patience(&self) -> Duration {
        *self.0.patience.lock().unwrap()
    }

    fn away(&self) -> Option<Away> {
        *self.0.away.lock().unwrap()
    }

    fn end(&self) {
        self.0.close(End::Link { work: self.0.work(), quiet: self.last_heard().elapsed() });
    }
}

impl Place for tokio::sync::OwnedSemaphorePermit {}

/// The four places of a home, as a semaphore.
pub(super) struct Places(pub Arc<Semaphore>);

impl Slots for Places {
    fn take(&self, _: Toward, _: Hurry) -> BoxFuture<'_, Ticket> {
        Box::pin(async { Box::new(self.0.clone().acquire_owned().await.unwrap()) as Ticket })
    }
}

pub(super) fn places(n: usize) -> Arc<Places> {
    Arc::new(Places(Arc::new(Semaphore::new(n))))
}

/// A link to `machine`, with a wall clock that follows the paused one, and
/// what moves that clock ahead as a sleep of the PC does.
pub(super) struct Rig {
    pub link: Link<Script>,
    pub machine: Arc<Machine>,
    pub slept: Arc<Mutex<Duration>>,
    pub said: Arc<Mutex<Vec<String>>>,
}

pub(super) const WALL: SystemTime = SystemTime::UNIX_EPOCH;

impl Rig {
    pub(super) fn new(machine: Arc<Machine>) -> Rig {
        Rig::with(machine, places(4), |_| {})
    }

    pub(super) fn with(machine: Arc<Machine>, slots: Arc<dyn Slots>, set: impl FnOnce(&mut Settings)) -> Rig {
        let mut settings = Settings::new("box1");
        settings.seed = 1;
        let slept = Arc::new(Mutex::new(Duration::ZERO));
        let (zero, asleep) = (Instant::now(), slept.clone());
        settings.wall = Arc::new(move || WALL + zero.elapsed() + *asleep.lock().unwrap());
        set(&mut settings);
        let link = Link::start(machine.dialer("first"), settings, slots);
        Rig { link, machine, slept, said: Arc::default() }
    }

    pub(super) fn say(&self) -> Say {
        let said = self.said.clone();
        Arc::new(move |line| said.lock().unwrap().push(line.to_string()))
    }

    /// The connection for new work, waited for 1000 s at most.
    pub(super) async fn current(&self) -> Arc<Wire> {
        self.within(secs(1000)).await.expect("a connection").0.clone()
    }

    pub(super) async fn within(&self, wait: Duration) -> Result<Arc<Wired>, Refused> {
        self.link.current(Some(Instant::now() + wait), self.say()).await
    }

    pub(super) fn state(&self) -> State {
        self.link.watch().borrow().clone()
    }

    /// Wait until the state is so; how long it took.
    pub(super) async fn until(&self, what: &str, is: impl FnMut(&State) -> bool) -> Duration {
        let started = Instant::now();
        let mut watch = self.link.watch();
        let found = tokio::time::timeout(secs(4000), watch.wait_for(is)).await.map(|r| r.is_ok());
        assert_eq!(found, Ok(true), "never {what}: {:?}", self.state());
        started.elapsed()
    }
}
