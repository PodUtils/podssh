//! The machines of one process: a [`Warm`] for each, with its own state and
//! its own tasks. One that breaks, by a fault of the program too, is started
//! again by itself, and the others do not hear of it. No lock is held here
//! while anything waits, and none is of two machines.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use podssh_ssh::{Log as SshLog, LogLevel};
use tokio::task::AbortHandle;
use tokio::time::Instant;

use super::log::Log;
use super::place::Home;
use super::registry::{Machine, Registry, Tunnel};
use super::slots::{pause, Slots};
use super::status::{MachineStatus, TunnelStatus};
use crate::mux::engine::link::{self, BoxFuture, Phase, Settings, Ticket};
use crate::mux::engine::warm::Warm;
use crate::ssh::resolve::{self, Env, Resolved};

/// A machine that ran this long before a fault starts again at once.
const GOOD: Duration = Duration::from_secs(60);

/// One machine as this process serves it.
struct Served {
    machine: Machine,
    tunnels: Vec<Tunnel>,
    /// None: its words cannot be used, and why.
    warm: Result<Arc<Warm>, String>,
    /// Starts it again after a fault.
    watch: Option<AbortHandle>,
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
    all: Mutex<BTreeMap<String, Served>>,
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
    let Some(file) = std::env::var_os("PODSSH_MUX_TEST_PANIC") else { return };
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
    ssh.no_command = true;
    let mut resolved = resolve::resolve_or_refuse(&ssh, &Env::from_process()).map_err(|refusal| refusal.message)?;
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
    settings
}

/// Another key or another way is another machine: what runs on the old one
/// ends now. A setting drops nothing.
fn change(warm: &Warm, old: &Machine, new: &Machine, ways: Vec<Resolved>) {
    let other = old.host_key != new.host_key || old.args != new.args;
    if other || old.fallbacks != new.fallbacks {
        warm.change(ways, settings(new), other);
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
        let (home, only) = (home.clone(), only.map(String::from));
        Arc::new(Machines { home, only, log: log.clone(), all: Mutex::default(), turn: tokio::sync::Mutex::default() })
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
        let _turn = self.turn.lock().await;
        let mine: Vec<Machine> = registry.machines.iter().filter(|m| self.mine(m)).cloned().collect();
        let new = |m: &&Machine| self.all().get(&m.name).is_none_or(|s| s.machine != **m || s.warm.is_err());
        let new: Vec<Machine> = mine.iter().filter(new).cloned().collect();
        // Their words may name files, which are read with no lock held and on
        // no thread that serves the others.
        let read = move || new.into_iter().map(|m| (m.name.clone(), ways(&m))).collect::<BTreeMap<_, _>>();
        let mut read = tokio::task::spawn_blocking(read).await.unwrap_or_default();
        let mut ended = Vec::new();
        {
            let mut all = self.all();
            let gone: Vec<String> = all.keys().filter(|name| !mine.iter().any(|m| m.name == **name)).cloned().collect();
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
                    (Some(served), Some(ways)) => (served, ways),
                    (None, ways) => {
                        let ways = ways.unwrap_or_else(|| Err("its words were not read".into()));
                        all.insert(machine.name.clone(), self.start(machine, tunnels, ways));
                        continue;
                    }
                };
                match (&served.warm, ways) {
                    (Ok(warm), Ok(ways)) => {
                        change(warm, &served.machine, &machine, ways);
                        (served.machine, served.tunnels) = (machine, tunnels);
                    }
                    (_, ways) => ended.push(std::mem::replace(served, self.start(machine, tunnels, ways))),
                }
            }
        }
        for warm in ended.iter().filter_map(|served| served.warm.as_ref().ok()) {
            let warm = warm.clone();
            tokio::spawn(async move { warm.end().await });
        }
    }

    fn start(self: &Arc<Self>, machine: Machine, tunnels: Vec<Tunnel>, ways: Ways) -> Served {
        let warm = ways.map(|ways| self.warm(&machine, ways));
        if let Err(why) = &warm {
            self.log.say(&format!("{}: refused: {why}", machine.name));
        }
        let watch = warm.as_ref().ok().map(|warm| self.watch(&machine.name, warm.clone()));
        Served { machine, tunnels, warm, watch }
    }

    fn warm(&self, machine: &Machine, ways: Vec<Resolved>) -> Arc<Warm> {
        let slots = Arc::new(Places { slots: Slots::of(&self.home), name: machine.name.clone() });
        let log = Arc::new(SshLog::new(LogLevel::Quiet));
        Warm::start(ways, settings(machine), machine.settings.spares as usize, slots, log)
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
                let mut last = (Phase::default(), 0);
                loop {
                    let line = {
                        let now = state.borrow_and_update();
                        let new = (now.phase, now.generation);
                        (std::mem::replace(&mut last, new) != new).then(|| {
                            let why = now.waiting_reason.as_ref().map_or_else(String::new, |why| format!(": {why}"));
                            format!("{name}: {}{why}", now.phase.word())
                        })
                    };
                    if let Some(line) = line {
                        log.say(&line);
                    }
                    if state.changed().await.is_err() {
                        break;
                    }
                }
                faults = if began.elapsed() > GOOD { 1 } else { faults + 1 };
                log.say(&format!("{name}: a fault of the program ended its task; it starts again"));
                tokio::time::sleep(pause(faults)).await;
                let Some(own) = own.upgrade() else { return };
                let Some(machine) = own.all().get(&name).map(|served| served.machine.clone()) else { return };
                let Ok(ways) = ways(&machine) else { return };
                let mut all = own.all();
                let Some(served) = all.get_mut(&name) else { return };
                warm = own.warm(&machine, ways);
                served.warm = Ok(warm.clone());
            }
        };
        crate::fault::needed(tokio::spawn(watching))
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
        let all: Vec<_> = self.all().values().map(|s| (s.machine.clone(), s.warm.clone())).collect();
        let row = |(machine, warm): (Machine, Result<Arc<Warm>, String>)| match warm {
            Ok(warm) => {
                let mut row: MachineStatus =
                    serde_json::from_value(warm.row().into()).unwrap_or_else(|_| MachineStatus::of(&machine));
                row.way_name = row.way.clone();
                row.host_key = machine.fingerprint();
                row
            }
            Err(why) => MachineStatus::without(&machine, "refused", "config_bad", &why),
        };
        all.into_iter().map(row).collect()
    }

    pub fn tunnels(&self) -> Vec<TunnelStatus> {
        let not_yet = |tunnel: &Tunnel| TunnelStatus {
            reason_code: Some("internal".into()),
            last_error: Some("this build keeps the tunnel and does not serve it yet".into()),
            ..TunnelStatus::of(tunnel)
        };
        self.all().values().flat_map(|s| s.tunnels.iter().map(not_yet)).collect()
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

    fn warms(&self) -> Vec<Arc<Warm>> {
        self.all().values().filter_map(|s| s.warm.as_ref().ok().cloned()).collect()
    }

    /// The commands, the streams and the clients that wait, of all.
    pub fn busy(&self) -> usize {
        self.warms().iter().map(|warm| warm.busy()).sum()
    }

    /// Take no new connection of a tunnel, and free each port.
    pub async fn hold_tunnels(&self) {}

    pub fn serve_tunnels(&self) {}

    /// Make no new connection: another process has the machines.
    pub fn retire(&self) {
        self.warms().iter().for_each(|warm| warm.retire());
    }

    /// End each machine, all at once.
    pub async fn end(&self) {
        let all = std::mem::take(&mut *self.all());
        let ends =
            all.values().filter_map(|s| s.warm.as_ref().ok().cloned()).map(|warm| async move { warm.end().await });
        futures_util::future::join_all(ends).await;
    }
}
