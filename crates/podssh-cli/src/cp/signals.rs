//! The signals that end a copy, and the exit that each gives (T-1130):
//! `cp`, `mv`, `scp`, `sftp` and `podssh edit` wait for them.

/// The exit of a copy that SIGINT (Ctrl-C) ended: 128 + 2.
pub(crate) const EXIT_INTERRUPTED: i32 = 130;
/// The exit of a copy that SIGTERM ended: 128 + 15, as `pipe` gives it.
pub(crate) const EXIT_TERMINATED: i32 = 143;

/// A signal that asks the run to end: SIGINT or SIGTERM, or Ctrl-C on
/// Windows; never when none can be listened for. `podssh edit` waits for it
/// too.
pub(crate) async fn interrupted() {
    let _ = signalled().await;
}

/// [`interrupted`], with the exit that the signal gives: [`EXIT_INTERRUPTED`]
/// or [`EXIT_TERMINATED`].
pub(crate) async fn signalled() -> i32 {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{signal, SignalKind};
        match (signal(SignalKind::interrupt()), signal(SignalKind::terminate())) {
            (Ok(mut int), Ok(mut term)) => {
                tokio::select! {
                    _ = int.recv() => EXIT_INTERRUPTED,
                    _ = term.recv() => EXIT_TERMINATED,
                }
            }
            _ => std::future::pending().await,
        }
    }
    #[cfg(windows)]
    {
        if tokio::signal::ctrl_c().await.is_err() {
            std::future::pending::<()>().await;
        }
        EXIT_INTERRUPTED
    }
}
