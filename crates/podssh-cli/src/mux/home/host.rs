//! The process that holds the machines of a home, `podssh mux run --home
//! DIR`: its lock, its local stream, the machines (`machines.rs`), and the
//! end. With a name after it, the process of that one machine, where each
//! has its own. The lock is the name: who holds it answers for the machines,
//! and the system frees it with its holder. The process also holds a stream
//! to the guard, and starts a new one where that ends, so the guard is no
//! single point.
//!
//! A client says first which machine it means (`machine`), then its request;
//! one that speaks SSH goes on with that.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use pod_core::lock::FileLock;
use serde_json::{json, Value};
use tokio::sync::{mpsc, oneshot, Notify};

use super::answer::{Done, Fail};
use super::deleted::Kept;
use super::listen::Door;
use super::log::Log;
use super::machines::Machines;
use super::place::{self, Home, Who, PATIENCE};
use super::registry::Registry;
use super::wire::{self, Talk};
use crate::exitmap::sysexits::EX_USAGE;
use crate::mux::binding;
use crate::mux::engine::host_watch;
use crate::mux::frame::{self, Kind, Op};

/// How long a client may take for its first request.
const FIRST: Duration = Duration::from_secs(5);
/// How often the process looks after its address, which a cleaner of /tmp
/// may have removed.
const LOOK: Duration = Duration::from_secs(60);
/// How long a process that left its name still takes clients that came to
/// the old address.
const LAST_CLIENTS: Duration = Duration::from_millis(300);
/// After the guard's stream ended, it may only become a newer program.
const GUARD_CHANGES: Duration = Duration::from_secs(1);

/// What a client's task asks of the loop, which owns the listener.
pub(super) enum Ctl {
    /// Give the address to this process again.
    Publish(oneshot::Sender<std::io::Result<()>>),
    /// Another process has the name: take no more clients, then end when
    /// nothing runs.
    Leave,
    Stop,
}

/// The state that the tasks of the process share.
pub(super) struct Host {
    pub home: Home,
    /// The one machine of this process, or none for all.
    pub only: Option<String>,
    pub log: Log,
    pub machines: Arc<Machines>,
    /// The lock of the name, while this process has it.
    pub lock: Mutex<Option<FileLock>>,
    pub ctl: mpsc::Sender<Ctl>,
    /// When this process got the name first; one that takes it back is no
    /// new one.
    pub taken: u64,
    /// This process was asked to retire.
    pub old: std::sync::Mutex<Option<FileLock>>,
    pub retiring: AtomicBool,
    /// Another process has the name, and answers for the home.
    pub gone: AtomicBool,
    /// The process before this one still ends its commands.
    pub before_ends: AtomicBool,
    /// Clients whose request is not answered yet.
    pub clients: AtomicUsize,
    /// This process left its name: whoever watches it looks for the new one.
    pub left: Notify,
    /// The stream to the process before this one, while it ends its commands.
    pub before: Mutex<Option<super::drain::Before>>,
    /// The stream to the new process, open until this one ends, so that the
    /// new one sees the end.
    pub to_new: Mutex<Option<super::drain::ToNew>>,
}

impl Host {
    pub fn who(&self) -> Who<'_> {
        Who::of(self.only.as_deref())
    }

    pub fn set_lock(&self, lock: Option<FileLock>) {
        *self.lock.lock().unwrap_or_else(PoisonError::into_inner) = lock;
    }

    pub fn has_name(&self) -> bool {
        self.lock.lock().unwrap_or_else(PoisonError::into_inner).is_some()
    }

    /// The commands, the streams and the clients that run here.
    pub fn runs(&self) -> usize {
        self.machines.busy().max(self.clients.load(Ordering::SeqCst))
    }

    fn status(&self) -> Value {
        let mut rows = self.machines.rows();
        for row in &mut rows {
            row.version = Some(super::version());
            row.retiring = self.before_ends.load(Ordering::SeqCst);
        }
        json!({"ok": true, "pid": std::process::id(), "version": super::version(), "rows": rows})
    }

    pub async fn reload(&self) -> Value {
        match Registry::load(&self.home) {
            Ok(registry) => {
                self.machines.set(&registry).await;
                json!({"ok": true})
            }
            Err(fail) => wire::no(fail.code, &fail.text),
        }
    }
}

/// Counts a client while its task lives.
pub(super) struct Client(Arc<Host>);

impl Client {
    pub fn of(host: &Arc<Host>) -> Client {
        host.clients.fetch_add(1, Ordering::SeqCst);
        Client(host.clone())
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        self.0.clients.fetch_sub(1, Ordering::SeqCst);
    }
}

/// One client: the machine that it means, then its request; with no machine
/// named, a request of the home itself.
async fn client(counted: Client, mut talk: Talk) {
    let host = counted.0.clone();
    let (mut machine, mut within) = (None, None);
    let request = loop {
        let first = tokio::time::timeout(FIRST, talk.frames.first(&mut talk.stream)).await;
        let Ok(Ok(Some(byte))) = first else { return };
        if byte == b'S' {
            // To a client that speaks SSH the end of the stream is all that
            // can be said.
            if let Ok(warm) = named(&host, machine.as_deref().or(host.only.as_deref())) {
                warm.ssh_client(talk.stream, talk.frames, within).await;
            }
            return;
        }
        let Ok(Ok(Some(request))) = tokio::time::timeout(FIRST, talk.next(Kind::Request)).await else { return };
        if request["op"] != "machine" {
            break request;
        }
        machine = request["name"].as_str().map(String::from);
        within = request["within"].as_u64().map(Duration::from_secs);
        // One that cannot see a refusal later asks for a word now.
        if request["ack"] == true {
            match named(&host, machine.as_deref()) {
                Ok(_) => talk.reply(&json!({"ok": true})).await,
                Err(fail) => return talk.reply(&refusal(&fail)).await,
            }
        }
    };
    if let Some(name) = machine {
        return of_machine(&host, &name, talk, &request).await;
    }
    let answer = match request["op"].as_str() {
        Some(_) if host.gone.load(Ordering::SeqCst) => wire::left(),
        // Between two processes a stop is for the one that will have the name.
        Some("stop" | "drain") if !host.has_name() => wire::left(),
        Some("status") => {
            let host = host.clone();
            tokio::task::spawn_blocking(move || host.status())
                .await
                .unwrap_or_else(|_| wire::no("internal", "status reader ended"))
        }
        Some("tunnels") => json!({"ok": true, "tunnels": host.machines.tunnels()}),
        Some("reload") => host.reload().await,
        Some("drain") => super::drain::run(&host, &request).await,
        Some("want") => {
            host.machines.want(request["name"].as_str());
            json!({"ok": true})
        }
        #[cfg(debug_assertions)]
        Some("memory") => {
            json!({"ok": true, "live": super::live_bytes::live(), "large": super::live_bytes::large()})
        }
        Some("watch") => {
            // The guard: it hears of the end by the end of this stream.
            drop(counted);
            tokio::select! {
                _ = talk.next(Kind::Request) => {}
                () = host.left.notified() => {}
            }
            return;
        }
        Some("retire") => {
            // The process that asks is no client that this one waits for.
            drop(counted);
            return super::takeover::retire(host, talk, &request).await;
        }
        Some("stop") => {
            // The guard's, for a process that is not wanted any more: who
            // drains it says so first.
            if request["unwanted"] == true {
                host.machines.drained().await;
            }
            talk.reply(&json!({"ok": true})).await;
            let _ = host.ctl.send(Ctl::Stop).await;
            return;
        }
        Some(op) => wire::no("unknown_op", &format!("no op {op:?} of a home")),
        None => wire::no("usage", "the request names no machine"),
    };
    talk.reply(&answer).await;
}

/// The request of a client that named its machine, as a mux of one host
/// takes it.
async fn of_machine(host: &Arc<Host>, name: &str, mut talk: Talk, request: &Value) {
    let warm = match named(host, Some(name)) {
        Ok(warm) => warm,
        Err(fail) => return talk.reply(&refusal(&fail)).await,
    };
    // The handle in the request is the name or an alias, as the user wrote it.
    let own = |key: &&str| matches!(host.machines.get(key), Some(Ok(its)) if Arc::ptr_eq(&its, &warm));
    let handle = request["key"].as_str().filter(own).unwrap_or(name);
    let answer = match binding::opened(request.to_string().as_bytes(), handle, None) {
        Err((code, why)) => frame::refused(code, &why),
        Ok(Op::Check | Op::Status) => {
            let mut fields = warm.status().await;
            fields.insert("host".into(), json!(warm.name()));
            fields.insert("ready".into(), json!(true));
            frame::ok(fields)
        }
        Ok(Op::Stop) => frame::failed(EX_USAGE, "a machine of a home is stopped by podssh mux stop NAME"),
        Ok(op) => {
            return warm.client(talk.stream, talk.frames, Some(frame::request(&op))).await;
        }
    };
    let _ = frame::write(&mut talk.stream, Kind::Reply, &answer).await;
}

fn refusal(fail: &Fail) -> Value {
    let why = frame::Why::new(fail.text.clone(), fail.code, fail.kind.word());
    serde_json::from_slice(&frame::refused(fail.exit, &why)).unwrap_or_default()
}

fn named(host: &Host, name: Option<&str>) -> Done<Arc<crate::mux::engine::warm::Warm>> {
    let name = name.ok_or_else(|| Fail::usage("the request names no machine"))?;
    let none = || match host.home.off(name).exists() {
        true => Fail::not_running(format!("{name} was stopped; podssh mux start starts it")),
        false => Fail::no_machine(name),
    };
    host.machines.get(name).ok_or_else(none)?.map_err(Fail::config)
}

/// Run the machines of `home`, or `only` one; the exit code.
pub async fn run(home: Home, only: Option<&str>, take_over: bool) -> i32 {
    let log = Log::of(&home, only.unwrap_or("mux")).background();
    // What a login keeps stays in the home, as its sockets do.
    crate::pins::keep_logins_in(home.file("cache"));
    // The settings that each run takes before it connects: pinned addresses,
    // Encrypted Client Hello, and the records of a login above. A word that
    // does not read is said, and the machines run on without it.
    match crate::pins::apply_for_status(None) {
        Ok(faults) => faults.iter().for_each(|fault| log.say(fault)),
        Err(refusal) => log.say(&refusal.message),
    }
    let said = log.clone();
    crate::fault::goes_on(move |line| said.say(line));
    #[cfg(debug_assertions)]
    super::live_bytes::start();
    log.done(start(home, only, take_over, &log).await).await
}

/// [`begin`], and why it failed for good, where the status finds it.
async fn start(home: Home, only: Option<&str>, take_over: bool, log: &Log) -> Done<i32> {
    let done = begin(home.clone(), only, take_over, log).await;
    match &done {
        Err(fail) if fail.kind == super::answer::Kind::Refused && !take_over => {
            home.keep_failure(Who::of(only), fail);
        }
        Err(_) if !take_over => home.forget_failure(Who::of(only)),
        _ => {}
    }
    done
}

async fn begin(home: Home, only: Option<&str>, take_over: bool, log: &Log) -> Done<i32> {
    let registry = Registry::load(&home)?;
    let only = only.map(|name| registry.find(name).ok_or_else(|| Fail::no_machine(name))).transpose()?;
    let only = only.map(|machine| machine.name.clone());
    let who = Who::of(only.as_deref());
    let address = home.address(who);
    let machines = Machines::new(&home, only.as_deref(), log);
    let mut door = Door::make(&address).map_err(|e| Fail::no_stream(&e))?;
    let (lock, before, taken) = if take_over {
        let busy = || Fail::busy("another process takes over already");
        let taking = place::take(&home.take_lock(who), PATIENCE).await?.ok_or_else(busy)?;
        super::takeover::crash_at("new:start");
        place::remove(&home.why(who));
        log.say(&format!("takes over, podssh {}", super::version()));
        machines.set(&registry).await;
        let new = super::takeover::New { home: &home, who, log, registry: &registry, machines: &machines };
        let got = new.take_name(&mut door, &address).await;
        if let Err(fail) = &got {
            machines.end().await;
            let _ = place::replace(&home.why(who), fail.text.as_bytes());
        }
        drop(taking);
        got?
    } else {
        let busy = || Fail::busy("the process of this home runs already");
        let lock = place::take(&home.lock(who), PATIENCE).await?.ok_or_else(busy)?;
        // The address first: a client that comes now waits here, not nowhere.
        door.publish(&address).map_err(|e| Fail::no_stream(&e))?;
        let taken = place::now_ms();
        let _ = home.write_record(who, taken);
        log.say(&format!("starts, podssh {}", super::version()));
        machines.set(&registry).await;
        (lock, None, taken)
    };
    home.forget_failure(who);
    machines.serve_tunnels();
    let (ctl, asked) = mpsc::channel(8);
    let host = Arc::new(Host {
        home: home.clone(),
        only: only.clone(),
        log: log.clone(),
        machines,
        lock: Mutex::new(Some(lock)),
        ctl,
        taken,
        old: Default::default(),
        retiring: AtomicBool::new(false),
        gone: AtomicBool::new(false),
        before_ends: AtomicBool::new(false),
        clients: AtomicUsize::new(0),
        left: Notify::new(),
        before: Mutex::new(None),
        to_new: Mutex::new(None),
    });
    if let Some((before, knows)) = before {
        super::drain::watch_before(&host, before, knows);
    }
    // A change of the registry between its reading and the address.
    host.reload().await;
    Ok(serve(host, door, asked, &address).await)
}

/// The loop of the process, until it is stopped or has left its name.
async fn serve(host: Arc<Host>, mut door: Door, mut asked: mpsc::Receiver<Ctl>, address: &std::path::Path) -> i32 {
    let mut look = tokio::time::interval(LOOK);
    look.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let guard = crate::fault::needed(tokio::spawn(keep_guard(host.clone())));
    let machines = host.machines.clone();
    let log = host.log.clone();
    let changed = move || {
        log.say("this host's network changed, or it slept: each connection is asked now");
        machines.woke();
    };
    let watch = async move { match host_watch::follow(changed).await {} };
    let watch = crate::fault::needed(tokio::spawn(watch));
    let mut signals = crate::agent::serve::Stop::new();
    let kept = Kept::of(&host.home.dir);
    let deleted = kept.deleted();
    tokio::pin!(deleted);
    loop {
        tokio::select! {
            () = &mut deleted => {
                // Nobody finds this process any more: what runs goes to its
                // end, and nothing else begins.
                [guard, watch].iter().for_each(tokio::task::AbortHandle::abort);
                drop(door);
                host.machines.finish().await;
                return 0;
            }
            got = door.accept() => match got {
                Ok(stream) => {
                    // Counted from here on, not from its task's first turn.
                    tokio::spawn(client(Client::of(&host), Talk::new(stream)));
                }
                Err(e) => {
                    host.log.say(&format!("the local stream: {}", place::said(&e)));
                    tokio::time::sleep(Duration::from_millis(100)).await;
                }
            },
            Some(ctl) = asked.recv() => match ctl {
                Ctl::Publish(reply) => {
                    let _ = reply.send(republish(&mut door, address));
                }
                Ctl::Leave => {
                    [guard, watch].iter().for_each(tokio::task::AbortHandle::abort);
                    leave(&host, door).await;
                    return 0;
                }
                Ctl::Stop => break,
            },
            // The address of a deleted home would make its directory again.
            _ = look.tick() => if host.has_name() && !door.intact() && host.home.dir.is_dir() {
                host.log.say("the local stream was gone; it is made again");
                let _ = republish(&mut door, address);
            },
            _ = signals.next() => break,
        }
    }
    [guard, watch].iter().for_each(tokio::task::AbortHandle::abort);
    host.log.say("stops");
    host.machines.hold_tunnels().await;
    host.machines.end().await;
    // The address goes before the lock: who sees the lock free finds no
    // address that leads to a process that ends.
    drop(door);
    host.set_lock(None);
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
/// address at the last moment, then what runs, however long it takes, or
/// until the home is stopped.
async fn leave(host: &Arc<Host>, mut door: Door) {
    host.gone.store(true, Ordering::SeqCst);
    host.left.notify_waiters();
    door.last_clients();
    while let Ok(Ok(stream)) = tokio::time::timeout(LAST_CLIENTS, door.accept()).await {
        tokio::spawn(client(Client::of(host), Talk::new(stream)));
    }
    drop(door);
    host.log.say(&format!("left its name; {} commands and streams go on here", host.runs()));
    super::takeover::crash_at("old:draining");
    // Keep the chain of take-overs intact even when only a grandparent
    // has commands left. It can still receive a drain through this process.
    while (host.runs() > 0 || host.before_ends.load(Ordering::SeqCst)) && !host.home.stopped().exists() {
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let why = if host.runs() > 0 { "the home is stopped" } else { "nothing runs here any more" };
    host.machines.retire();
    super::drain::say_left(host).await;
    host.machines.end().await;
    host.log.say(&format!("ends, as {why}"));
}

/// Hold a stream to the guard, and start a guard where it ended.
async fn keep_guard(host: Arc<Host>) {
    let (home, log) = (&host.home, &host.log);
    // A guard that this process started is its child, which it must reap.
    let mut children: Vec<super::spawn::Kid> = Vec::new();
    loop {
        if let Ok(mut talk) = Talk::connect(&home.address(Who::Guard)).await {
            if talk.send(Kind::Request, &wire::request("watch", Value::Null)).await.is_ok() {
                let _ = talk.next(Kind::Reply).await;
            }
        }
        // Where each machine has a process of its own, they do not all look
        // at the same moment.
        let spread = if host.only.is_some() { rand::random_range(0..3000) } else { 0 };
        tokio::time::sleep(GUARD_CHANGES + Duration::from_millis(spread)).await;
        children.retain_mut(|child| matches!(child.try_wait(), Ok(None)));
        if home.held(Who::Guard) {
            continue;
        }
        if home.stopped().exists() {
            // Nobody wants a guard; this process is about to be stopped too.
            tokio::time::sleep(LOOK).await;
            continue;
        }
        let own = home.clone();
        match tokio::task::spawn_blocking(move || super::spawn::guard_once(&own)).await {
            Ok(Ok(Some(child))) => {
                log.say("no guard ran; this process started one");
                children.push(child);
            }
            Ok(Err(e)) => log.say(&format!("no guard runs, and none could be started: {}", place::said(&e))),
            _ => {}
        }
    }
}
