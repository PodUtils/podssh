//! An agent that takes the question and never answers, on a socket of the test.

use std::io::Write;
use std::os::unix::net::UnixStream;

use super::*;
use crate::log::Log;
use crate::options::{Hop, LogLevel, Options};

/// An agent that takes the connection and says nothing holds no login, and
/// is asked once where a key file can go on, until it answers after all.
#[tokio::test]
async fn a_silent_agent_holds_no_login() {
    let dir = std::env::temp_dir().join(format!("podssh-silent-{:016x}", rand::random::<u64>()));
    std::fs::create_dir_all(&dir).unwrap();
    let (socket, file) = (dir.join("agent"), dir.join("id"));
    let key = russh::keys::PrivateKey::random(&mut rand::rng(), russh::keys::Algorithm::Ed25519).unwrap();
    let text = |key: &russh::keys::PrivateKey| key.to_openssh(Default::default()).unwrap();
    std::fs::write(&file, text(&key).as_bytes()).unwrap();
    let locked = dir.join("locked");
    std::fs::write(&locked, text(&key.encrypt(&mut rand::rng(), "x").unwrap()).as_bytes()).unwrap();
    let listener = std::os::unix::net::UnixListener::bind(&socket).unwrap();
    listener.set_nonblocking(true).unwrap();
    // Each stays open: an agent that closes has answered.
    let mut open: Vec<UnixStream> = Vec::new();
    let mut asked = || {
        let before = open.len();
        open.extend(std::iter::from_fn(|| listener.accept().ok()).map(|(stream, _)| stream));
        open.len() - before
    };
    let login = |file: Option<&PathBuf>, batch: bool| {
        let mut opts = Options::new(Hop::default(), "u".into());
        (opts.agent, opts.batch_mode) = (Agent::Path(socket.clone()), batch);
        opts.identity_files = file.into_iter().cloned().collect();
        PublicKeys::new(&opts, "h", Arc::new(Log::new(LogLevel::Quiet)))
    };
    tokio::time::pause();
    // With a key file in BatchMode, again at once, and with no key that can
    // go on alone.
    for (file, batch, waits, asks) in [
        (Some(&file), true, LISTS_ALONE, 1),
        (Some(&file), true, Duration::ZERO, 0),
        (Some(&locked), true, LISTS, 1),
        (None, true, LISTS, 1),
    ] {
        let began = Instant::now();
        let state = tokio::time::timeout(LISTS * 10, login(file, batch).open_agent()).await;
        assert!(matches!(state, Ok(AgentState::Done)), "{file:?}: it holds the login");
        assert_eq!((began.elapsed().as_secs(), asked()), (waits.as_secs(), asks), "{file:?}");
    }
    tokio::time::advance(LEFT_ALONE).await;
    login(Some(&file), false).open_agent().await;
    assert_eq!(asked(), 1, "later it is asked again");
    // Somebody unlocks it: its list, with no key, comes late.
    assert!(was_silent(&Agent::Path(socket.clone())));
    open.last_mut().unwrap().write_all(&[0, 0, 0, 5, 12, 0, 0, 0, 0]).unwrap();
    let began = std::time::Instant::now();
    while was_silent(&Agent::Path(socket.clone())) {
        assert!(began.elapsed() < Duration::from_secs(10), "an agent that answers is still left alone");
        tokio::task::yield_now().await;
    }
    let _ = std::fs::remove_dir_all(&dir);
}
