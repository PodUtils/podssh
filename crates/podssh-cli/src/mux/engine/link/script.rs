//! A machine that a test plays: what its dials do, and what its connections
//! answer. It keeps the counts that each test and the random run check.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, SystemTime};

use tokio::sync::{watch, Semaphore};
use tokio::time::Instant;

use super::{BoxFuture, Conn, DialFailed, Dialer, Kind, Link, Refused, Say, Settings, Slots, State, Ticket};

pub(super) const fn secs(n: u64) -> Duration {
    Duration::from_secs(n)
}

pub(super) const fn millis(n: u64) -> Duration {
    Duration::from_millis(n)
}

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

    fn dial(&self, way: usize) -> BoxFuture<'_, Result<Wired, DialFailed>> {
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
                Plan::Hangs => std::future::pending().await,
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
        }
    }

    pub(super) fn answer(&self, on: bool) {
        self.answers.send_replace(on);
    }

    pub(super) fn cut(&self) {
        self.close(End::Cut);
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
            let _ = self.0.end.subscribe().wait_for(Option::is_some).await;
            "the test cut it".to_string()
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

    fn end(&self) {
        self.0.close(End::Link { work: self.0.work(), quiet: self.last_heard().elapsed() });
    }
}

/// The four places of a home, as a semaphore.
pub(super) struct Places(pub Arc<Semaphore>);

impl Slots for Places {
    fn take(&self) -> BoxFuture<'_, Ticket> {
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
