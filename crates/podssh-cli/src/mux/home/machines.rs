//! The machines of one process: a [`Warm`] for each, with its own state and
//! its own tasks. One that breaks, by a fault of the program too, is started
//! again by itself, and the others do not hear of it. No lock is held here
//! while anything waits, and none is of two machines.

mod drain;
mod retired;

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use podssh_ssh::russh::keys::PrivateKey;
use podssh_ssh::{Log as SshLog, LogLevel};
use tokio::task::AbortHandle;
use tokio::time::Instant;

use super::log::Log;
use super::pending::Records;
use super::place::Home;
use super::registry::{Machine, Registry, Settings as KeptSettings, Tunnel};
use super::slots::{pause, Slots};
use super::status::{MachineStatus, TunnelStatus};
use crate::mux::engine::link::{self, BoxFuture, Phase, Settings, Ticket};
use crate::mux::engine::sent::{Left, Sent};
use crate::mux::engine::told::Teller;
use crate::mux::engine::warm::Warm;
use crate::mux::Spec;
use crate::ssh::resolve::{self, Env, Resolved, Transport};

/// A machine that ran this long before a fault starts again at once.
const GOOD: Duration = Duration::from_secs(60);
/// How long a change waits for the ports of the tunnels that it removes: a
/// machine that does not answer cannot say that one is free.
const FREE: Duration = Duration::from_secs(6);
/// How long it waits for the end of a machine that it removes.
const GOODBYE: Duration = Duration::from_secs(2);

/// One machine as this process serves it.
struct Served {
    machine: Machine,
    tunnels: Vec<Tunnel>,
    /// None: its words cannot be used, and why.
    warm: Result<Arc<Warm>, String>,
    /// What went out to it, also before a fault started it again.
    sent: Arc<Sent>,
    /// The drains that wait for its commands: no change touches it.
    draining: usize,
    /// Starts it again after a fault.
    watch: Option<AbortHandle>,
    /// How often that was.
    restarts: u64,
}

impl Served {
    /// Bring its tunnels to what the registry asks for; the future ends once
    /// each port that is given up is free.
    fn serve_tunnels(&self) -> Option<impl std::future::Future<Output = ()> + Send + use<>> {
        let wanted: Vec<Spec> = self.tunnels.iter().filter_map(spec).collect();
        self.warm.as_ref().ok().map(|warm| warm.tunnels().set(&wanted))
    }
}

fn spec(tunnel: &Tunnel) -> Option<Spec> {
    let spec = tunnel.spec.clone();
    match tunnel.kind.as_str() {
        "R" => Some(Spec::Remote(spec)),
        "L" => Some(Spec::Local(spec)),
        "D" => Some(Spec::Dynamic(spec)),
        _ => None,
    }
}

impl Drop for Served {
    fn drop(&mut self) {
        if let Some(watch) = self.watch.take() {
            watch.abort();
        }
    }
}

/// Every machine of this process, by its name.
pub struct Machines {
    home: Home,
    /// The one machine of this process, where each has one of its own.
    only: Option<String>,
    log: Log,
    /// The key of the SSH server for stock `ssh`; none closes such a client.
    ssh_key: Option<PrivateKey>,
    /// This process has the name, and so the ports of the tunnels.
    pub(super) retiring: tokio::sync::watch::Sender<bool>,
    has_ports: AtomicBool,
    all: Mutex<BTreeMap<String, Served>>,
    /// What the process before this one left of each machine.
    before: Mutex<BTreeMap<String, Left>>,
    /// One change of the machines at a time.
    turn: tokio::sync::Mutex<()>,
}

/// The dial places of the home, for one machine's link.
struct Places {
    slots: Slots,
    #[cfg_attr(not(debug_assertions), allow(dead_code))]
    name: String,
}

impl link::Slots for Places {
    fn take(&self) -> BoxFuture<'_, Ticket> {
        Box::pin(async {
            #[cfg(debug_assertions)]
            planted(&self.name);
            Box::new(self.slots.take(|| {}).await) as Ticket
        })
    }
}

/// In a test build: a fault in the machine that the file names, once, where
/// its link dials.
#[cfg(debug_assertions)]
fn planted(name: &str) {
    let Some(file) = std::env::var_os(super::names_tests::PANIC) else { return };
    if std::fs::read_to_string(&file).is_ok_and(|text| text.trim() == name) && std::fs::remove_file(&file).is_ok() {
        panic!("a planted fault");
    }
}

/// One way as `podssh ssh` would go it, with the machine's key as the only
/// one that is taken, whatever known_hosts or the words say.
fn way(words: &[String], machine: &Machine) -> Result<Resolved, String> {
    let parsed = crate::tree::parse(std::iter::once("ssh".to_string()).chain(words.iter().cloned()));
    let crate::parsed::Parsed::Command { ssh: Some(mut ssh), .. } = parsed else {
        return Err("podssh ssh does not take the words of the machine".into());
    };
    (ssh.no_command, ssh.pinned, ssh.past_mux) = (true, true, true);
    let mut resolved = resolve::resolve_or_refuse(&ssh, &Env::from_process()).map_err(|refusal| refusal.message)?;
    if let Transport::Exec(program) = &mut resolved.transport {
        program.machine = Some(machine.name.clone());
    }
    let options = &mut resolved.options;
    options.host_key_fingerprints = vec![machine.fingerprint().ok_or("the machine's host key cannot be read")?];
    // An entry of known_hosts with another key would count before the pin.
    options.user_known_hosts.clear();
    options.global_known_hosts.clear();
    options.no_user_known_hosts = Some("the machine's own pin is used");
    options.set_batch_mode();
    // Its lines may hold a name or an address: the status has the reason.
    options.log_level = LogLevel::Quiet;
    Ok(resolved)
}

type Ways = Result<Vec<Resolved>, String>;

fn ways(machine: &Machine) -> Ways {
    std::iter::once(&machine.args).chain(&machine.fallbacks).map(|words| way(words, machine)).collect()
}

fn settings(machine: &Machine) -> Settings {
    let mut settings = Settings::new(&machine.name);
    settings.dial_limit = Duration::from_secs(machine.settings.dial_limit_s);
    settings.silent_limit = Duration::from_secs(machine.settings.silent_limit_s);
    settings.silent_given =
        machine.settings.silent_given || machine.settings.silent_limit_s != KeptSettings::default().silent_limit_s;
    settings
}

/// Another key or another way is another machine: what runs on the old one
/// ends now. A setting drops nothing.
fn change(warm: &Warm, old: &Machine, new: &Machine, ways: Vec<Resolved>) {
    let other = old.host_key != new.host_key || old.args != new.args;
    let ahead = new.settings.spares as usize;
    warm.lock_by(new.settings.lock_file.clone().map(Into::into));
    if other || old.fallbacks != new.fallbacks || old.settings.spares != new.settings.spares {
        warm.change(ways, settings(new), ahead, other);
    } else {
        warm.set(settings(new));
    }
}

/// What runs, as a take-over must know it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reach {
    Up,
    /// It has no connection, or one that does not answer.
    Away,
    /// It will not connect until something changes.
    Refused,
}

impl Machines {
    pub fn new(home: &Home, only: Option<&str>, log: &Log) -> Arc<Machines> {
        let ssh_key = crate::mux::local_key::keep(&home.file("run"));
        if let Err(why) = &ssh_key {
            log.say(&format!("stock ssh cannot use this home: {why}"));
        }
        Arc::new(Machines {
            home: home.clone(),
            only: only.map(String::from),
            log: log.clone(),
            ssh_key: ssh_key.ok(),
            retiring: tokio::sync::watch::channel(false).0,
            has_ports: AtomicBool::new(false),
            all: Mutex::default(),
            before: Mutex::default(),
            turn: tokio::sync::Mutex::default(),
        })
    }

    fn all(&self) -> MutexGuard<'_, BTreeMap<String, Served>> {
        self.all.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn mine(&self, machine: &Machine) -> bool {
        let one = self.only.as_ref().is_none_or(|only| *only == machine.name);
        one && !self.home.off(&machine.name).exists()
    }

    /// Bring what runs to what `registry` asks for: start, change and end
    /// machines. One that is asked for as it is, is not touched.
    pub async fn set(self: &Arc<Self>, registry: &Registry) {
        let turn = self.turn.lock().await;
        let mine: Vec<Machine> = registry.machines.iter().filter(|m| self.mine(m)).cloned().collect();
        let new = |m: &&Machine| {
            let stays = |s: &Served| s.draining > 0 || s.machine == **m && s.warm.is_ok() && !s.sent.is_shut();
            !self.all().get(&m.name).is_some_and(stays)
        };
        let new: Vec<Machine> = mine.iter().filter(new).cloned().collect();
        // Their words may name files, which are read with no lock held and on
        // no thread that serves the others.
        let read = move || new.into_iter().map(|m| (m.name.clone(), ways(&m))).collect::<BTreeMap<_, _>>();
        let mut read = tokio::task::spawn_blocking(read).await.unwrap_or_default();
        let mut ended = Vec::new();
        {
            let mut all = self.all();
            let gone = all.iter().filter(|(name, s)| s.draining == 0 && !mine.iter().any(|m| m.name == **name));
            let gone: Vec<String> = gone.map(|(name, _)| name.clone()).collect();
            for name in gone {
                self.log.say(&format!("{name}: ends"));
                ended.extend(all.remove(&name));
            }
            for machine in mine {
                let tunnels = registry.tunnels_of(&machine.name);
                let ways = read.remove(&machine.name);
                let (served, ways) = match (all.get_mut(&machine.name), ways) {
                    (Some(served), None) => {
                        served.tunnels = tunnels;
                        continue;
                    }
                    // A drain that began since its words were read.
                    (Some(served), Some(_)) if served.draining > 0 => continue,
                    (Some(served), Some(ways)) => (served, ways),
                    (None, ways) => {
                        let ways = ways.unwrap_or_else(|| Err("its words were not read".into()));
                        if let Err(why) = &ways {
                            self.log.say(&format!("{}: refused: {why}", machine.name));
                        }
                        all.insert(machine.name.clone(), self.start(machine, tunnels, ways));
                        continue;
                    }
                };
                match (&served.warm, ways) {
                    // One that takes nothing any more was started again.
                    (Ok(warm), Ok(ways)) if !served.sent.is_shut() => {
                        change(warm, &served.machine, &machine, ways);
                        (served.machine, served.tunnels) = (machine, tunnels);
                    }
                    (before, ways) => {
                        // The same words with the same fault are no event.
                        if let Err(why) = ways.as_ref().map_err(|why| why.clone()).map(drop) {
                            if before.as_ref().err() != Some(&why) {
                                self.log.say(&format!("{}: refused: {why}", machine.name));
                            }
                        }
                        ended.push(std::mem::replace(served, self.start(machine, tunnels, ways)));
                    }
                }
            }
        }
        let freed = self.free_ports();
        for served in &ended {
            // Nothing that waits is sent, and who asks later for the end of
            // the machine hears what was.
            served.sent.shut();
            self.keep_left(&served.machine.name, &served.sent);
        }
        drop(turn);
        // The ends go on where nobody waits for them any more.
        let ends = ended.iter().filter_map(|served| served.warm.as_ref().ok().cloned());
        let ends: Vec<_> = ends.map(|warm| tokio::spawn(async move { warm.end().await })).collect();
        let _ = tokio::join!(
            tokio::time::timeout(GOODBYE, futures_util::future::join_all(ends)),
            tokio::time::timeout(FREE, freed),
        );
    }

    /// Bring the tunnels of each machine to what is asked for, where this
    /// process has the name; done once each port that it gives up is free.
    fn free_ports(&self) -> impl std::future::Future<Output = ()> + Send + use<> {
        let freed: Vec<_> = match self.has_ports.load(Ordering::SeqCst) {
            true => self.all().values().filter_map(Served::serve_tunnels).collect(),
            false => Vec::new(),
        };
        async move {
            futures_util::future::join_all(freed).await;
        }
    }

    fn start(self: &Arc<Self>, machine: Machine, tunnels: Vec<Tunnel>, ways: Ways) -> Served {
        let mut sent = Sent::for_owner(self.retiring.clone(), Some(retired::policy(&self.home, &machine.name)));
        sent.records = Some(Records::of(self.home.pending(&machine.name)));
        let sent = Arc::new(sent);
        let warm = ways.map(|ways| self.warm(&machine, ways, sent.clone()));
        let watch = warm.as_ref().ok().map(|warm| self.watch(&machine.name, warm.clone()));
        Served { machine, tunnels, warm, sent, draining: 0, watch, restarts: 0 }
    }

    fn warm(&self, machine: &Machine, ways: Vec<Resolved>, sent: Arc<Sent>) -> Arc<Warm> {
        let slots = Arc::new(Places { slots: Slots::of(&self.home.dir), name: machine.name.clone() });
        let log = Arc::new(SshLog::new(LogLevel::Quiet));
        let warm = Warm::start(ways, settings(machine), machine.settings.spares as usize, false, slots, sent, log);
        warm.lock_by(machine.settings.lock_file.clone().map(Into::into));
        if let Some(key) = &self.ssh_key {
            warm.serve_ssh(key.clone());
        }
        warm
    }

    /// One line of the log for each change of the connection; and a new start
    /// where the machine's own task died of a fault.
    fn watch(self: &Arc<Self>, name: &str, first: Arc<Warm>) -> AbortHandle {
        let (own, name) = (Arc::downgrade(self), name.to_string());
        let log = self.log.clone();
        let watching = async move {
            let (mut warm, mut faults) = (first, 0u32);
            loop {
                let began = Instant::now();
                let mut state = warm.watch();
                let mut teller = Teller::new(true);
                loop {
                    let lines = teller.lines(&state.borrow_and_update());
                    for line in lines {
                        log.say(&format!("{name}: {line}"));
                    }
                    if state.changed().await.is_err() {
                        break;
                    }
                }
                // The end of a machine that was removed or changed is no fault.
                let Some(own) = own.upgrade().filter(|own| own.serves(&name, &warm)) else { return };
                faults = if began.elapsed() > GOOD { 1 } else { faults + 1 };
                log.say(&format!("{name}: a fault of the program ended its task; it starts again"));
                tokio::time::sleep(pause(faults)).await;
                let Some(machine) = own.all().get(&name).map(|served| served.machine.clone()) else { return };
                let snapshot = machine.clone();
                let Ok(Ok(ways)) = tokio::task::spawn_blocking(move || ways(&snapshot)).await else { return };
                let mut all = own.all();
                let Some(served) = all.get_mut(&name) else { return };
                if !served.warm.as_ref().is_ok_and(|current| Arc::ptr_eq(current, &warm)) {
                    return;
                }
                if served.machine != machine || served.draining > 0 || served.sent.is_shut() {
                    continue;
                }
                warm = own.warm(&machine, ways, served.sent.clone());
                served.warm = Ok(warm.clone());
                served.restarts += 1;
                if own.has_ports.load(Ordering::SeqCst) {
                    drop(served.serve_tunnels());
                }
            }
        };
        crate::fault::needed(tokio::spawn(watching))
    }

    /// Whether `warm` is what serves the machine `name` now.
    fn serves(&self, name: &str, warm: &Arc<Warm>) -> bool {
        self.all().get(name).and_then(|served| served.warm.as_ref().ok()).is_some_and(|its| Arc::ptr_eq(its, warm))
    }

    /// The machine that `name` or an alias of it names.
    pub fn get(&self, name: &str) -> Option<Result<Arc<Warm>, String>> {
        let all = self.all();
        let named = |s: &&Served| {
            let own = std::iter::once(&s.machine.name).chain(&s.machine.aliases);
            own.into_iter().any(|own| super::registry::same(own, name))
        };
        all.get(name).or_else(|| all.values().find(named)).map(|served| served.warm.clone())
    }

    pub fn rows(&self) -> Vec<MachineStatus> {
        let all: Vec<_> = self.all().values().map(|s| (s.machine.clone(), s.warm.clone(), s.restarts)).collect();
        let row = |(machine, warm, restarts): (Machine, Result<Arc<Warm>, String>, u64)| match warm {
            Ok(warm) => {
                let row = serde_json::from_value(warm.row().into()).unwrap_or_else(|_| MachineStatus::of(&machine));
                MachineStatus { host_key: machine.fingerprint(), restarts, ..row }
            }
            Err(why) => MachineStatus::without(&machine, "refused", "config_bad", &why),
        };
        all.into_iter().map(row).collect()
    }

    pub fn tunnels(&self) -> Vec<TunnelStatus> {
        let read = |row| serde_json::from_value(row).ok();
        let rows = |served: &Served| -> Vec<TunnelStatus> {
            match &served.warm {
                Ok(warm) => warm.tunnels().rows().into_iter().filter_map(read).collect(),
                Err(why) => {
                    let of = |tunnel| TunnelStatus {
                        state: "refused".into(),
                        reason_code: Some("config_bad".into()),
                        last_error: Some(why.clone()),
                        ..TunnelStatus::of(tunnel)
                    };
                    served.tunnels.iter().map(of).collect()
                }
            }
        };
        self.all().values().flat_map(rows).collect()
    }

    /// Somebody wants `name`, or each machine: one that is not connected is
    /// dialed soon, also where it refused.
    pub fn want(&self, name: Option<&str>) {
        let all = self.all();
        let wanted = all.values().filter(|s| name.is_none_or(|name| super::registry::same(&s.machine.name, name)));
        wanted.filter_map(|s| s.warm.as_ref().ok()).filter(|w| !w.state().connected()).for_each(|warm| warm.want());
    }

    /// Each machine and how it stands.
    pub fn reach(&self) -> BTreeMap<String, Reach> {
        let of = |served: &Served| match &served.warm {
            Err(_) => Reach::Refused,
            Ok(warm) => match warm.state().phase {
                Phase::Up => Reach::Up,
                Phase::Refused => Reach::Refused,
                _ => Reach::Away,
            },
        };
        self.all().iter().map(|(name, served)| (name.clone(), of(served))).collect()
    }

    /// This host's network changed, or it slept.
    pub fn woke(&self) {
        self.warms().iter().for_each(|warm| warm.woke());
    }

    fn warms(&self) -> Vec<Arc<Warm>> {
        self.all().values().filter_map(|s| s.warm.as_ref().ok().cloned()).collect()
    }

    /// The commands, the streams and the clients that wait, of all.
    pub fn busy(&self) -> usize {
        self.warms().iter().map(|warm| warm.busy()).sum()
    }

    /// Take no new connection of a tunnel, and free each port.
    pub async fn hold_tunnels(&self) {
        self.has_ports.store(false, Ordering::SeqCst);
        futures_util::future::join_all(self.warms().iter().map(|warm| warm.tunnels().hold())).await;
    }

    /// This process has the name: the tunnels are its own.
    pub fn serve_tunnels(&self) {
        self.has_ports.store(true, Ordering::SeqCst);
        drop(self.free_ports());
    }

    /// Make no new connection: another process has the machines.
    pub fn retire(&self) {
        for served in self.all().values_mut() {
            // Its end is no fault from here on.
            served.watch.take().iter().for_each(AbortHandle::abort);
            served.warm.iter().for_each(|warm| warm.retire());
        }
    }

    /// End each machine, all at once.
    pub async fn end(&self) {
        let warms = self.warms();
        // With each goes what would start it again.
        let all = std::mem::take(&mut *self.all());
        futures_util::future::join_all(warms.iter().map(|warm| warm.end())).await;
        // The next process must not find a command that is over.
        futures_util::future::join_all(all.values().map(|served| served.sent.written())).await;
    }
}
