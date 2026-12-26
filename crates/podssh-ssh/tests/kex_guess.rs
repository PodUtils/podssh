//! The key exchange's guess (T-752), against russh's own server in this
//! process, on a link whose server's bytes come late: the first login
//! records the host's first names, and the next sends its KEXINIT with its
//! identification and the guessed packet behind it, so the server answers a
//! wait sooner. A host whose names changed ignores the guess, and the login
//! goes on the usual way. Its own binary: the record is the process's, and
//! no other test's login meets it.

mod late_link;

use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use late_link::link_late;
use podssh_ssh::run::{connect_hops, disconnect_all};
use podssh_ssh::{accepted::KeptFile, kex_first};
use podssh_ssh::{Agent, Hop, Log, LogLevel, Options, StrictHostKeyChecking};
use russh::keys::{Algorithm, PrivateKey};
use russh::server::{self, Auth};

/// The server's bytes come this late.
const FAR: Duration = Duration::from_millis(400);
const LIMIT: Duration = Duration::from_secs(20);

#[derive(Clone, Default)]
struct Memory(Arc<Mutex<Option<String>>>);

impl KeptFile for Memory {
    fn load(&self) -> Option<String> {
        self.0.lock().unwrap().clone()
    }

    fn store(&self, text: &[u8]) {
        *self.0.lock().unwrap() = Some(String::from_utf8_lossy(text).into_owned());
    }
}

/// The record of the hosts' first names, one for this process.
fn record() -> Memory {
    static KEPT: OnceLock<Memory> = OnceLock::new();
    let kept = KEPT.get_or_init(|| {
        let memory = Memory::default();
        assert!(kex_first::keep_in(Box::new(memory.clone())));
        memory
    });
    kept.clone()
}

#[derive(Clone)]
struct Open;

impl server::Handler for Open {
    type Error = russh::Error;

    async fn auth_none(&mut self, _user: &str) -> Result<Auth, Self::Error> {
        Ok(Auth::Accept)
    }
}

/// One login to a server of `config` over the late link: how many of the
/// server's answers it waited for, by tokio's clock, which the test pauses:
/// it moves only where each side waits for a timer, never as the host is slow.
async fn login(config: Arc<server::Config>, name: &str) -> u32 {
    let (client_end, server_end) = link_late(FAR);
    tokio::spawn(async move {
        if let Ok(session) = server::run_stream(config, server_end, Open).await {
            let _ = session.await;
        }
    });
    let hop = Hop { user: Some("podtest".into()), host: name.into(), port: 22, tls: false };
    let mut opts = Options::new(hop, "podtest".into());
    opts.connect_timeout = LIMIT;
    opts.agent = Agent::Off;
    opts.batch_mode = true;
    opts.identities_only = true;
    opts.strict_host_key_checking = StrictHostKeyChecking::No;
    opts.log_level = LogLevel::Quiet;
    let log = Arc::new(Log::new(LogLevel::Quiet));
    let start = tokio::time::Instant::now();
    let handles =
        tokio::time::timeout(LIMIT, connect_hops(client_end, &opts, &log)).await.expect("in time").expect("logged in");
    let took = start.elapsed();
    disconnect_all(&handles).await;
    let waits = took.as_secs_f64() / FAR.as_secs_f64();
    assert!((waits - waits.round()).abs() < 0.05, "a part of a wait: {took:?}");
    waits.round() as u32
}

fn config(host: &PrivateKey, kex_first: Option<russh::kex::Name>) -> Arc<server::Config> {
    let mut config = server::Config::default();
    config.keys.push(host.clone());
    if let Some(first) = kex_first {
        let mut order = vec![first];
        order.extend(config.preferred.kex.iter().filter(|k| **k != first).cloned());
        config.preferred.kex = order.into();
    }
    Arc::new(config)
}

#[tokio::test(start_paused = true)]
async fn a_second_login_guesses_the_key_exchange_and_an_answer_comes_sooner_and_a_wrong_guess_costs_none() {
    let memory = record();
    let host = PrivateKey::random(&mut rand::rng(), Algorithm::Ed25519).expect("a host key");
    let first = login(config(&host, None), "guess.test").await;
    assert!(
        memory.load().is_some_and(|text| text.contains(&kex_first::host_id("guess.test"))),
        "the host's names were kept"
    );
    let guessed = login(config(&host, None), "guess.test").await;
    // The banner and the key exchange's offer, then its reply, then the
    // auth: three waits; with the guess the reply comes with the offer.
    assert_eq!((first, guessed), (3, 2), "the waits of the first login, and with the guess");
    // The server's first key exchange changed: the guess is wrong, ignored,
    // and the login takes the usual waits, no more.
    let changed = login(config(&host, Some(russh::kex::CURVE25519)), "guess.test").await;
    assert_eq!(changed, first, "after a wrong guess");
}

/// The first names of OpenSSH 9.0 to 9.8, and of 9.9, which has ML-KEM too:
/// the guess goes for the first, and the second keeps ML-KEM before it.
#[tokio::test(start_paused = true)]
async fn sntrup761_is_guessed_where_a_host_has_no_ml_kem() {
    use russh::kex::{CURVE25519, MLKEM768X25519_SHA256, SNTRUP761X25519_SHA512, SNTRUP761X25519_SHA512_OPENSSH};
    record();
    let host = PrivateKey::random(&mut rand::rng(), Algorithm::Ed25519).expect("a host key");
    let names = |kex: &[russh::kex::Name]| {
        let mut config = server::Config { keys: vec![host.clone()], ..server::Config::default() };
        config.preferred.kex = kex.to_vec().into();
        Arc::new(config)
    };
    let old = names(&[SNTRUP761X25519_SHA512_OPENSSH, CURVE25519]);
    assert_eq!((login(old.clone(), "old.test").await, login(old, "old.test").await), (3, 2));
    let both = names(&[SNTRUP761X25519_SHA512, SNTRUP761X25519_SHA512_OPENSSH, MLKEM768X25519_SHA256]);
    assert_eq!((login(both.clone(), "both.test").await, login(both, "both.test").await), (3, 3));
    // The host of 9.6 is of 10.0 now: one guess is wrong, which costs the
    // waits of a first login and no failure, and the next one is right.
    let new = names(&[MLKEM768X25519_SHA256, SNTRUP761X25519_SHA512, SNTRUP761X25519_SHA512_OPENSSH, CURVE25519]);
    assert_eq!((login(new.clone(), "old.test").await, login(new, "old.test").await), (3, 2));
}
