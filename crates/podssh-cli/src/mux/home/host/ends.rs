//! The ends of a process of the machines that let its commands run on: after
//! a take-over, and with the life of the home.

use super::*;
use crate::mux::home::{drain, lifetime, takeover};
use pod_core::lock::Mode;

/// How long the tunnels have to free their ports.
const PORTS: Duration = Duration::from_secs(5);
/// How soon a stop is seen.
const STOPPED: Duration = Duration::from_millis(250);

/// Accept streams that connected just before the socket name went away.
async fn last_clients(host: &Arc<Host>, mut door: Door) {
    door.last_clients();
    while let Ok(Ok(stream)) = tokio::time::timeout(LAST_CLIENTS, door.accept()).await {
        tokio::spawn(client(Client::of(host), Talk::new(stream)));
    }
}

/// The end after a take-over: first the clients that came to the old
/// address at the last moment, then what runs, however long it takes, or
/// until the home is stopped.
pub(super) async fn leave(host: &Arc<Host>, door: Door) {
    host.gone.store(true, Ordering::SeqCst);
    host.left.notify_waiters();
    last_clients(host, door).await;
    host.log.say(&format!("left its name; {} commands and streams go on here", host.runs()));
    takeover::crash_at("old:draining");
    // Keep the chain of take-overs intact even when only a grandparent
    // has commands left. It can still receive a drain through this process.
    while (host.runs() > 0 || host.before_ends.load(Ordering::SeqCst)) && !lifetime::is_stopped(&host.home) {
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let why = if host.runs() > 0 { "the home is stopped" } else { "nothing runs here any more" };
    host.machines.retire();
    drain::say_left(host).await;
    host.machines.end().await;
    host.log.say(&format!("ends, as {why}"));
}

/// The end with the life of the home. The name, the address and the ports go
/// first, so that a `start` that comes now has its home at once; then each
/// command that was sent goes to its end, or until the home is stopped. A
/// stream to another host ends, as it may have no end of its own.
pub(super) async fn finish(host: &Arc<Host>, door: Door) {
    host.gone.store(true, Ordering::SeqCst);
    host.left.notify_waiters();
    let _record = super::super::status::Retiring::keep(&host.home, host.only.clone());
    // Held, it tells a later process that commands of this one still run.
    let old = FileLock::try_lock(&host.home.leaving(host.who()), Mode::Shared).ok().flatten();
    if let Some(old) = old {
        *host.old.lock().unwrap_or_else(PoisonError::into_inner) = Some(old);
    }
    let _ = tokio::time::timeout(PORTS, host.machines.hold_tunnels()).await;
    last_clients(host, door).await;
    host.set_lock(None);
    host.log.say(&format!("the home ends by itself; {} commands and streams are here", host.machines.busy()));
    let stopped = async {
        while !lifetime::is_stopped(&host.home) {
            tokio::time::sleep(STOPPED).await;
        }
    };
    tokio::select! {
        () = host.machines.finish() => {}
        () = stopped => host.machines.end().await,
    }
    // A connected client may still be writing its first request or reading
    // its final reply. Give it the normal first-frame deadline.
    let _ = tokio::time::timeout(FIRST, async {
        while host.clients.load(Ordering::SeqCst) > 0 {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await;
    host.log.say("ends");
}
