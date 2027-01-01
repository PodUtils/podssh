//! An agent that takes the question and never answers, on a socket of the test.

use super::*;
use crate::log::Log;
use crate::options::{Hop, LogLevel, Options};

/// An agent that takes the connection and says nothing holds no login, and
/// is asked once where a key file can go on.
#[tokio::test]
async fn a_silent_agent_holds_no_login() {
    let dir = std::env::temp_dir().join(format!("podssh-silent-{:016x}", rand::random::<u64>()));
    std::fs::create_dir_all(&dir).unwrap();
    let (socket, file) = (dir.join("agent"), dir.join("id"));
    std::fs::write(&file, "").unwrap();
    let listener = std::os::unix::net::UnixListener::bind(&socket).unwrap();
    listener.set_nonblocking(true).unwrap();
    let asked = || std::iter::from_fn(|| listener.accept().ok()).count();
    let login = |file: Option<&PathBuf>, batch: bool| {
        let mut opts = Options::new(Hop::default(), "u".into());
        (opts.agent, opts.batch_mode) = (Agent::Path(socket.clone()), batch);
        opts.identity_files = file.into_iter().cloned().collect();
        PublicKeys::new(&opts, "h", Arc::new(Log::new(LogLevel::Quiet)))
    };
    tokio::time::pause();
    // With a key file in BatchMode, again at once, and with no other key.
    for (file, batch, waits, asks) in
        [(Some(&file), true, LISTS_ALONE, 1), (Some(&file), true, Duration::ZERO, 0), (None, true, LISTS, 1)]
    {
        let began = Instant::now();
        let state = tokio::time::timeout(LISTS * 10, login(file, batch).open_agent()).await;
        assert!(matches!(state, Ok(AgentState::Done)), "{file:?}: it holds the login");
        assert_eq!((began.elapsed().as_secs(), asked()), (waits.as_secs(), asks), "{file:?}");
    }
    tokio::time::advance(LEFT_ALONE).await;
    login(Some(&file), false).open_agent().await;
    assert_eq!(asked(), 1, "later it is asked again");
    let _ = std::fs::remove_dir_all(&dir);
}
