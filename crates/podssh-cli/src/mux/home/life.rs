//! The life of a machine's process, `podssh mux run --home DIR NAME`: the
//! lock of the name, the local stream, the engine, and the end. The lock is
//! the name: who holds it answers for the machine, and the system frees it
//! with its holder. The process also looks for the guard, and starts one
//! where there is none, so the guard is no single point.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use pod_core::lock::FileLock;
use serde_json::{json, Value};
use tokio::sync::{mpsc, oneshot};

use super::answer::{Done, Fail};
use super::engine::{Engine, Plan};
use super::listen::Door;
use super::log::Log;
use super::place::{self, Home, Who, PATIENCE};
use super::registry::{same, Registry};
use super::slots::Slots;
use super::wire::{self, Talk};
use crate::mux::frame::Kind;

/// How long a client may take for its first request.
const FIRST: Duration = Duration::from_secs(5);
/// How often the process looks after its name and the guard.
const LOOK: Duration = Duration::from_secs(3);
/// How long a process that left its name still takes clients that came to
/// the old address.
const LAST_CLIENTS: Duration = Duration::from_millis(300);

/// What a client's task asks of the loop, which owns the listener.
pub(super) enum Ctl {
    /// Give the name's address to this process again.
    Publish(oneshot::Sender<std::io::Result<()>>),
    /// Another process has the name: take no more clients, then end when
    /// nothing runs.
    Leave,
    Stop,
}

/// The state that the tasks of the process share.
pub(super) struct Life {
    pub home: Home,
    pub name: String,
    pub log: Log,
    pub engine: Box<dyn Engine>,
    /// The lock of the name, while this process has it.
    pub lock: Mutex<Option<FileLock>>,
    pub ctl: mpsc::Sender<Ctl>,
    /// When this process got the name first; one that takes it back is no
    /// new one.
    pub taken: u64,
    /// This process was asked to retire.
    pub retiring: AtomicBool,
    /// The process before this one still ends its commands.
    pub before_ends: AtomicBool,
    /// Clients whose request is not answered yet.
    pub clients: AtomicUsize,
    /// The stream to the new process, open until this one ends, so that the
    /// new one sees the end.
    pub to_new: Mutex<Option<Talk>>,
}

impl Life {
    pub fn set_lock(&self, lock: Option<FileLock>) {
        *self.lock.lock().unwrap_or_else(|e| e.into_inner()) = lock;
    }

    pub fn has_name(&self) -> bool {
        self.lock.lock().unwrap_or_else(|e| e.into_inner()).is_some()
    }

    fn status(&self) -> Value {
        let mut status = self.engine.status();
        status.name.clone_from(&self.name);
        status.pid = Some(std::process::id());
        status.version = Some(super::version());
        status.retiring = self.before_ends.load(Ordering::SeqCst);
        status.taking_over = self.retiring.load(Ordering::SeqCst);
        json!({"ok": true, "pid": status.pid, "status": status})
    }

    /// Read the registry again, for this machine alone.
    fn reload(&self) -> Value {
        let registry = match Registry::load(&self.home) {
            Ok(registry) => registry,
            Err(fail) => return wire::no(fail.code, &fail.text),
        };
        match registry.machines.iter().find(|m| same(&m.name, &self.name)) {
            Some(machine) => {
                self.engine.change(machine.clone(), registry.tunnels_of(&machine.name));
                json!({"ok": true})
            }
            None => wire::no("no_such_machine", "the machine was removed"),
        }
    }
}

/// Counts a client while its task lives.
struct Client(Arc<Life>);

impl Client {
    fn of(life: &Arc<Life>) -> Client {
        life.clients.fetch_add(1, Ordering::SeqCst);
        Client(life.clone())
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        self.0.clients.fetch_sub(1, Ordering::SeqCst);
    }
}

/// One client, from its first request on.
async fn client(life: Arc<Life>, mut talk: Talk) {
    let counted = Client::of(&life);
    let Ok(Ok(Some(first))) = tokio::time::timeout(FIRST, talk.next(Kind::Request)).await else { return };
    let answer = match first.get("op").and_then(Value::as_str) {
        Some("status") => life.status(),
        Some("check") => json!({"ok": true, "pid": std::process::id(), "host": life.name}),
        Some("tunnels") => json!({"ok": true, "tunnels": life.engine.tunnels()}),
        Some("reload") => life.reload(),
        Some("retire") => {
            // The process that asks is no client that this one waits for.
            drop(counted);
            super::takeover::retire(life, talk, &first).await;
            return;
        }
        Some("stop") => {
            talk.reply(&json!({"ok": true})).await;
            let _ = life.ctl.send(Ctl::Stop).await;
            return;
        }
        _ => {
            life.engine.client(talk, first).await;
            return;
        }
    };
    talk.reply(&answer).await;
}

/// Run the machine `name` of `home` on the engine `E`; the exit code.
pub async fn run<E: Engine>(home: Home, name: &str, take_over: bool) -> i32 {
    let log = Log::of(&home, name);
    match start::<E>(home, name, take_over, &log).await {
        Ok(code) => code,
        Err(fail) => {
            log.say(&fail.text);
            fail.exit
        }
    }
}

async fn start<E: Engine>(home: Home, name: &str, take_over: bool, log: &Log) -> Done<i32> {
    let registry = Registry::load(&home)?;
    let machine = registry.find(name).ok_or_else(|| Fail::no_machine(name))?.clone();
    let name = machine.name.clone();
    let who = Who::Machine(&name);
    let slots = Slots::of(&home);
    let plan = Plan { home: home.clone(), tunnels: registry.tunnels_of(&name), machine, slots, log: log.clone() };
    let address = home.address(who);
    let door = || Door::make(&address).map_err(|e| Fail::config(format!("no local stream: {}", place::said(&e))));

    let (ctl, asked) = mpsc::channel(8);
    let life = |engine: Box<dyn Engine>, lock: FileLock, taken: u64| {
        Arc::new(Life {
            home: home.clone(),
            name: name.clone(),
            log: log.clone(),
            engine,
            lock: Mutex::new(Some(lock)),
            ctl,
            taken,
            retiring: AtomicBool::new(false),
            before_ends: AtomicBool::new(false),
            clients: AtomicUsize::new(0),
            to_new: Mutex::new(None),
        })
    };
    let publish = |door: &mut Door| {
        door.publish(&address).map_err(|e| Fail::config(format!("no local stream: {}", place::said(&e))))
    };
    if !take_over {
        let busy = || Fail::busy(format!("the process of {name} runs already"));
        let lock = place::take(&home.lock(who), PATIENCE).await?.ok_or_else(busy)?;
        // The address first: a client that comes now waits here, not nowhere.
        let mut door = door()?;
        publish(&mut door)?;
        let taken = place::now_ms();
        let _ = home.write_record(who, taken);
        log.say(&format!("starts, podssh {}", super::version()));
        let engine = Box::new(E::start(plan));
        engine.serve_tunnels();
        return Ok(serve(life(engine, lock, taken), door, asked, &address).await);
    }
    let busy = || Fail::busy(format!("another process takes over {name} already"));
    let taking = place::take(&home.take_lock(&name), PATIENCE).await?.ok_or_else(busy)?;
    super::takeover::crash_at("new:start");
    place::remove(&home.why(&name));
    log.say(&format!("takes over, podssh {}", super::version()));
    let bound = plan.machine.settings.dial_limit_s;
    let engine: Box<dyn Engine> = Box::new(E::start(plan));
    let mut door = door()?;
    let new = super::takeover::New { home: &home, name: &name, log, dial_limit_s: bound };
    let (lock, before, taken) = match new.take_name(&*engine, &mut door, &address).await {
        Ok(taken) => taken,
        Err(fail) => {
            engine.end().await;
            let _ = place::replace(&home.why(&name), fail.text.as_bytes());
            return Err(fail);
        }
    };
    engine.serve_tunnels();
    let life = life(engine, lock, taken);
    if let Some(before) = before {
        super::takeover::watch_before(life.clone(), before);
    }
    drop(taking);
    Ok(serve(life, door, asked, &address).await)
}

/// The loop of the process, until it is stopped or has left its name.
async fn serve(life: Arc<Life>, mut door: Door, mut asked: mpsc::Receiver<Ctl>, address: &std::path::Path) -> i32 {
    let mut look = tokio::time::interval(LOOK);
    look.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut guard = GuardLook::default();
    let mut signals = crate::agent::serve::Stop::new();
    loop {
        tokio::select! {
            got = door.accept() => match got {
                Ok(stream) => {
                    tokio::spawn(client(life.clone(), Talk::new(stream)));
                }
                Err(e) => {
                    life.log.say(&format!("the local stream: {}", place::said(&e)));
                    tokio::time::sleep(Duration::from_millis(100)).await;
                }
            },
            Some(ctl) = asked.recv() => match ctl {
                Ctl::Publish(reply) => {
                    let _ = reply.send(republish(&mut door, address));
                }
                Ctl::Leave => {
                    leave(&life, door).await;
                    return 0;
                }
                Ctl::Stop => break,
            },
            _ = look.tick() => {
                if life.has_name() {
                    if !door.intact() {
                        life.log.say("the local stream was gone; it is made again");
                        let _ = republish(&mut door, address);
                    }
                    guard.look(&life.home, &life.log);
                }
            }
            _ = signals.next() => break,
        }
    }
    life.log.say("stops");
    life.engine.hold_tunnels().await;
    life.engine.end().await;
    // The address goes before the lock: who sees the lock free finds no
    // address that leads to a process that ends.
    drop(door);
    life.set_lock(None);
    0
}

fn republish(door: &mut Door, address: &std::path::Path) -> std::io::Result<()> {
    if door.intact() {
        return Ok(());
    }
    let mut new = Door::make(address)?;
    new.publish(address)?;
    *door = new;
    Ok(())
}

/// The end after a take-over: first the clients that came to the old
/// address at the last moment, then what runs, however long it takes.
async fn leave(life: &Arc<Life>, mut door: Door) {
    while let Ok(Ok(stream)) = tokio::time::timeout(LAST_CLIENTS, door.accept()).await {
        tokio::spawn(client(life.clone(), Talk::new(stream)));
    }
    drop(door);
    let runs = || life.engine.busy() + life.clients.load(Ordering::SeqCst);
    life.log.say(&format!("left its name; {} commands and streams go on here", runs()));
    super::takeover::crash_at("old:draining");
    while runs() > 0 {
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    life.engine.end().await;
    life.log.say("ends, as nothing runs here any more");
}

/// The look for the guard: two looks in a row that find none start one.
#[derive(Default)]
struct GuardLook {
    missing: bool,
    /// A guard that this process started is its child, which it must reap.
    children: Vec<std::process::Child>,
    next: Option<Instant>,
    /// The start of one, on a thread of its own: it waits, and the commands
    /// of the machine do not.
    starts: Option<std::thread::JoinHandle<Started>>,
}

type Started = std::io::Result<Option<Option<std::process::Child>>>;

impl GuardLook {
    #[allow(clippy::option_option)]
    fn look(&mut self, home: &Home, log: &Log) {
        self.children.retain_mut(|child| matches!(child.try_wait(), Ok(None)));
        match self.starts.take_if(|s| s.is_finished()).map(std::thread::JoinHandle::join) {
            Some(Ok(Ok(Some(child)))) => {
                log.say("no guard ran; this process started one");
                self.children.extend(child);
            }
            Some(Ok(Err(e))) => log.say(&format!("no guard runs, and none could be started: {}", place::said(&e))),
            _ => {}
        }
        let none = !home.held(Who::Guard) && !home.stopped().exists();
        if !(none && self.missing) {
            self.missing = none;
            // Many machines see it at the same time: they do not start
            // their guards at the same moment.
            self.next = None;
            return;
        }
        let at = *self.next.get_or_insert_with(|| Instant::now() + Duration::from_millis(rand::random_range(0..3000)));
        if Instant::now() < at || self.starts.is_some() {
            return;
        }
        self.next = None;
        let home = home.clone();
        self.starts = Some(std::thread::spawn(move || super::spawn::guard_once(&home)));
    }
}
