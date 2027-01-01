//! The login at a first hop that a dial program reaches, apart from the
//! machine's own behind it. Each side so has its own wire: a byte of the
//! carrier is no answer of the machine, and the carrier is kept in use while
//! the machine says nothing. One carrier can serve several machines; each has
//! a channel, a login and a history of its own.
use std::sync::Weak;

use podssh_ssh::run::HopError;
use sha2::{Digest, Sha256};
use tokio::sync::{OnceCell, OwnedSemaphorePermit, Semaphore};

use super::*;
use dial_program::Program;

/// The machines on one carrier.
const MAX: usize = 32;
/// A tunnel service ends a tunnel with no byte for some minutes (300 s is
/// known). The machine's own questions stop at the first with no answer.
const ALIVE: Duration = Duration::from_secs(15);
/// The logins under way at one carrier: an sshd with the usual `MaxStartups`
/// drops some from the eleventh on.
const LOGINS: usize = 8;
/// A carrier that gives no byte for this long after a question, or for as
/// long as its own login took on a slow line, is not used for a new login.
const LATE: Duration = Duration::from_secs(3);

#[derive(PartialEq, Clone)]
struct Key {
    /// With no limit: that of a try grows, and the carrier stays the same.
    program: Program,
    environment: [u8; 32],
    hop: podssh_ssh::Hop,
    pins: Vec<String>,
    algorithms: podssh_ssh::algorithms::Algorithms,
    compression: bool,
    timeout: Duration,
}

struct Carrier {
    handle: Connection,
    wire: Arc<Wire>,
    /// [`LATE`], or more on a slow line.
    late: Duration,
    /// What its program says, also of the end of each machine on it.
    said: Said,
    _cut: Cut,
}

impl Carrier {
    /// Resolves once it gave no byte for its `late`; never where it answers.
    async fn silent(&self) {
        let asked = Instant::now();
        let ping = self.handle.send_ping();
        tokio::pin!(ping);
        loop {
            let heard = asked.max(self.wire.last_heard());
            tokio::select! {
                // At its end the open beside this one says why.
                _ = &mut ping => return std::future::pending().await,
                () = tokio::time::sleep_until(heard + self.late) => {
                    if self.wire.last_heard() <= heard {
                        return;
                    }
                }
            }
        }
    }
}

pub(super) struct Slot {
    key: Key,
    retired: AtomicBool,
    login: OnceCell<Carrier>,
}

impl Slot {
    fn new(key: Key) -> Arc<Slot> {
        Arc::new(Slot { key, retired: AtomicBool::new(false), login: OnceCell::new() })
    }
}

/// A place on a shared carrier that lives, or a new one.
fn reserve(key: Key) -> Arc<Slot> {
    static POOL: Mutex<Vec<Weak<Slot>>> = Mutex::new(Vec::new());
    let mut pool = POOL.lock().unwrap_or_else(PoisonError::into_inner);
    pool.retain(|entry| entry.strong_count() > 0);
    for slot in pool.iter().filter_map(Weak::upgrade) {
        // The only strong references are leases, including this one.
        if slot.key == key
            && Arc::strong_count(&slot) <= MAX
            && !slot.retired.load(Ordering::Acquire)
            && slot.login.get().is_none_or(|carrier| !carrier.handle.is_closed())
        {
            return slot;
        }
    }
    let slot = Slot::new(key);
    pool.push(Arc::downgrade(&slot));
    slot
}

/// The places for logins at the carrier that `program` reaches, whoever asks.
fn places(program: &Program) -> Arc<Semaphore> {
    static PLACES: Mutex<Vec<(Program, Weak<Semaphore>)>> = Mutex::new(Vec::new());
    let program = Program { machine: None, share: false, limit: Duration::ZERO, ..program.clone() };
    let mut all = PLACES.lock().unwrap_or_else(PoisonError::into_inner);
    all.retain(|(_, places)| places.strong_count() > 0);
    if let Some(places) = all.iter().find(|(of, _)| *of == program).and_then(|(_, places)| places.upgrade()) {
        return places;
    }
    let places = Arc::new(Semaphore::new(LOGINS));
    all.push((program, Arc::downgrade(&places)));
    places
}

/// A stream to what is behind the first hop.
pub(super) struct Opened {
    pub reached: Reached,
    /// Keeps the carrier; the last one ends it.
    pub lease: Arc<Slot>,
    pub said: Said,
    /// Held until the login behind the carrier is done.
    pub _login: Option<OwnedSemaphorePermit>,
}

pub(super) async fn open(
    program: &Program,
    options: &Options,
    log: &Arc<Log>,
    lines: &Lines,
    said: &Said,
    known: bool,
) -> Result<Opened, Failed> {
    let login = places(program).acquire_owned().await.ok();
    let limit = program.limit;
    let mut program = Program { limit: Duration::ZERO, ..program.clone() };
    if program.share {
        program.machine = None;
    }
    let failure = |e: dial_program::Failed| (failed::program(&e, known), vec![e.line()]);
    let env = dial_program::variables(&program).map_err(failure)?;
    let mut hash = Sha256::new();
    for (name, value) in &env {
        for part in [name.as_bytes(), value.as_encoded_bytes()] {
            hash.update(part.len().to_le_bytes());
            hash.update(part);
        }
    }
    let hop = &options.jump_options[0];
    let key = Key {
        program,
        environment: hash.finalize().into(),
        hop: hop.destination.clone(),
        pins: hop.host_key_fingerprints.clone(),
        algorithms: hop.algorithms.clone(),
        compression: hop.compression,
        timeout: hop.connect_timeout,
    };
    let ends = Ends { relay: None, proxy: None, program: said.clone(), target: hop.destination.host.clone() };
    let login_error = |e: HopError| {
        let unsaid = vec![podssh_ws::text::said(&e)];
        (failed::login(e, &ends, lines.take()), unsaid)
    };
    let next = options.jump.get(1).unwrap_or(&options.destination);
    // One is left at most: a new one that is as slow gets its time.
    let mut left = false;
    loop {
        let slot = if key.program.share { reserve(key.clone()) } else { Slot::new(key.clone()) };
        // Concurrent starters await the same handshake, never another
        // machine's channel open. A cancelled starter leaves the cell free.
        let carrier = slot
            .login
            .get_or_try_init(|| async {
                let program = Program { limit, ..slot.key.program.clone() };
                let dial = dial_program::dial_with(&program, said.clone(), env.clone(), None);
                let dial = dial.await.map_err(failure)?;
                let (wire, began) = (Wire::new(), Instant::now());
                let cut = Cut(wire.clone(), None);
                let mut outer = hop.clone();
                outer.load = podssh_ssh::pace::Load::Shared;
                outer.window_cap = window::cap(podssh_ssh::pace::Road::Program);
                // It only speaks: the link of each machine decides what ends.
                (outer.keepalive_interval, outer.keepalive_max) = (Some(ALIVE), 0);
                let handle = Scope::new()
                    .run(podssh_ssh::run::connect_carrier(wire.watch(dial.stream), &outer, log))
                    .await
                    .map_err(login_error)?;
                // Under the limit of the open, which would end first.
                let late = began.elapsed().min(options.connect_timeout / 2).max(LATE);
                Ok::<_, Failed>(Carrier { handle, wire, late, said: said.clone(), _cut: cut })
            })
            .await?;
        let began = Instant::now();
        let open = podssh_ssh::forward::open(&carrier.handle, &next.host, next.port);
        let open = tokio::time::timeout(options.connect_timeout, open);
        let opened = tokio::select! {
            biased;
            opened = open => opened,
            () = carrier.silent(), if slot.key.program.share && !left => {
                left = true;
                slot.retired.store(true, Ordering::Release);
                continue;
            }
        };
        return match opened {
            Ok(Ok(stream)) => {
                let (reached, said) = (Reached::plain(Box::new(stream)), carrier.said.clone());
                Ok(Opened { reached, lease: slot, said, _login: login })
            }
            Ok(Err(why)) => Err(login_error(HopError::Unreachable(why))),
            Err(_) => {
                // The next dial takes another one.
                if carrier.wire.last_heard() <= began {
                    slot.retired.store(true, Ordering::Release);
                }
                let (hop, limit) = (&hop.destination.host, options.connect_timeout.as_secs());
                let why = format!("the hop {hop} opened no channel to {}:{} within {limit} s", next.host, next.port);
                Err(login_error(HopError::Unreachable(why)))
            }
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn program(word: &str) -> Program {
        Program {
            words: vec![word.into()],
            carrier: true,
            share: true,
            machine: None,
            limit: GOODBYE,
            env: Vec::new(),
            env_file: None,
        }
    }

    fn key(marker: u8) -> Key {
        Key {
            program: program("dial"),
            environment: [marker; 32],
            hop: Default::default(),
            pins: Vec::new(),
            algorithms: Default::default(),
            compression: false,
            timeout: GOODBYE,
        }
    }

    #[test]
    fn jump_pool_limits_and_separates_leases() {
        let leases: Vec<_> = (0..MAX).map(|_| reserve(key(0))).collect();
        assert!(leases.iter().all(|l| Arc::ptr_eq(l, &leases[0])));
        assert!(!Arc::ptr_eq(&reserve(key(0)), &leases[0]));
        let first = Arc::downgrade(&leases[0]);
        drop(leases);
        assert!(first.upgrade().is_none());
        let fresh = reserve(key(0));
        assert!(!Arc::ptr_eq(&fresh, &reserve(key(1))));
        fresh.retired.store(true, Ordering::Release);
        assert!(!Arc::ptr_eq(&fresh, &reserve(key(0))), "a silent carrier takes nobody new");
    }

    /// Each machine at one carrier counts, with a carrier of its own or not;
    /// another carrier has places of its own. Eight leave room under the ten of
    /// a usual sshd.
    #[test]
    fn jump_logins_at_one_carrier_are_bounded() {
        let named = |name: &str, share| Program { machine: Some(name.into()), share, ..program("busy") };
        let held: Vec<_> = (0..8)
            .map(|n| places(&named(&format!("m{n}"), n % 2 == 0)).try_acquire_owned().expect("a place"))
            .collect();
        assert!(places(&named("late", false)).try_acquire_owned().is_err());
        let longer = Program { limit: GOODBYE * 2, ..named("later", false) };
        assert!(places(&longer).try_acquire_owned().is_err(), "a try with another limit has places of its own");
        assert!(places(&program("other")).try_acquire_owned().is_ok());
        drop(held);
        assert!(places(&named("late", false)).try_acquire_owned().is_ok());
    }
}
