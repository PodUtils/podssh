//! Pool only the outer login. A destination owns its own wire, timers and
//! command history. The last lease drops the cut even on cancellation.
use std::sync::Weak;

use podssh_ssh::run::HopError;
use sha2::{Digest, Sha256};
use tokio::sync::OnceCell;

use super::*;
use dial_program::Program;

const MAX: usize = 32;

#[derive(PartialEq)]
struct Key {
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
    _cut: Cut,
}

pub(super) struct Slot {
    key: Key,
    retired: AtomicBool,
    login: OnceCell<Carrier>,
}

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
    let slot = Arc::new(Slot { key, retired: AtomicBool::new(false), login: OnceCell::new() });
    pool.push(Arc::downgrade(&slot));
    slot
}

pub(super) async fn open(
    program: &Program,
    options: &Options,
    log: &Arc<Log>,
    lines: &Lines,
    said: &Said,
    known: bool,
) -> Result<(Reached, Arc<Slot>), Failed> {
    let mut program = program.clone();
    program.machine = None;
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
    let slot = reserve(Key {
        program,
        environment: hash.finalize().into(),
        hop: hop.destination.clone(),
        pins: hop.host_key_fingerprints.clone(),
        algorithms: hop.algorithms.clone(),
        compression: hop.compression,
        timeout: hop.connect_timeout,
    });
    let ends = Ends { relay: None, proxy: None, program: said.clone(), target: hop.destination.host.clone() };
    let login_error = |e: HopError| {
        let unsaid = vec![podssh_ws::text::said(&e)];
        (failed::login(e, &ends, lines.take()), unsaid)
    };
    // Concurrent starters await the same handshake, never another machine's
    // channel open. A cancelled starter leaves the cell available.
    let carrier = slot
        .login
        .get_or_try_init(|| async {
            let dial = dial_program::dial_with(&slot.key.program, said.clone(), env).await.map_err(failure)?;
            let wire = Wire::new();
            let cut = Cut(wire.clone(), None);
            let mut outer = hop.clone();
            outer.load = podssh_ssh::pace::Load::Shared;
            outer.window_cap = window::cap(podssh_ssh::pace::Road::Program);
            let mut handles = Scope::new()
                .run(podssh_ssh::run::connect_hops(wire.watch(dial.stream), &outer, log))
                .await
                .map_err(login_error)?;
            Ok::<_, Failed>(Carrier { handle: handles.remove(0), _cut: cut })
        })
        .await?;
    let next = options.jump.get(1).unwrap_or(&options.destination);
    let open = podssh_ssh::forward::open(&carrier.handle, &next.host, next.port);
    match tokio::time::timeout(options.connect_timeout, open).await {
        Ok(Ok(stream)) => Ok((Reached::plain(Box::new(stream)), slot)),
        Ok(Err(why)) => Err(login_error(HopError::Unreachable(why))),
        Err(_) => {
            slot.retired.store(true, Ordering::Release);
            Err(login_error(HopError::Unreachable("shared carrier channel open timed out".into())))
        }
    }
}

#[test]
fn jump_pool_limits_and_separates_leases() {
    let key = |marker| Key {
        program: Program {
            words: vec!["dial".into()],
            carrier: true,
            share: true,
            machine: None,
            limit: GOODBYE,
            env: Vec::new(),
            env_file: None,
        },
        environment: [marker; 32],
        hop: Default::default(),
        pins: Vec::new(),
        algorithms: Default::default(),
        compression: false,
        timeout: GOODBYE,
    };
    let leases: Vec<_> = (0..MAX).map(|_| reserve(key(0))).collect();
    assert!(leases.iter().all(|l| Arc::ptr_eq(l, &leases[0])));
    assert!(!Arc::ptr_eq(&reserve(key(0)), &leases[0]));
    let first = Arc::downgrade(&leases[0]);
    drop(leases);
    assert!(first.upgrade().is_none());
    let fresh = reserve(key(0));
    assert!(!Arc::ptr_eq(&fresh, &reserve(key(1))));
}
