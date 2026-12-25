//! What happens to this host and matters to each warm connection: its default
//! route changed, or it slept. One watch serves all machines of a process.

use std::convert::Infallible;
use std::time::{Duration, SystemTime};

use tokio::time::Instant;

use crate::ssh::route_watch;

/// How often the host is looked at.
const EVERY: Duration = Duration::from_secs(2);
/// The wall clock went on by this much more than the timer's: it slept.
const SLEPT: Duration = Duration::from_secs(5);

/// Call `changed` after each change, for as long as this runs. On Windows it
/// does nothing: there the timers run on in a sleep, so each link sees that it
/// is late, and the routes are not read.
pub(in crate::mux) async fn follow(changed: impl Fn()) -> Infallible {
    if cfg!(windows) {
        std::future::pending::<()>().await;
    }
    let mut seen = Seen::now(None);
    loop {
        tokio::time::sleep(EVERY).await;
        let now = Seen::now(seen.routes.as_deref());
        if now.differs(&seen) {
            changed();
        }
        seen = now;
    }
}

struct Seen {
    wall: SystemTime,
    timer: Instant,
    /// The default routes, where they can be read.
    routes: Option<String>,
}

impl Seen {
    /// The files are of the kernel and small, so a read of them waits for
    /// nothing. Routes that cannot be read this once stay as they were.
    fn now(before: Option<&str>) -> Seen {
        let file = |path: &str| std::fs::read_to_string(path).ok();
        let (v4, v6) = match cfg!(target_os = "linux") {
            true => (file("/proc/net/route"), file("/proc/net/ipv6_route")),
            false => (None, None),
        };
        let routes = route_watch::fingerprint(v4.as_deref(), v6.as_deref()).or_else(|| before.map(str::to_string));
        Seen { wall: SystemTime::now(), timer: Instant::now(), routes }
    }

    fn differs(&self, before: &Seen) -> bool {
        let wall = self.wall.duration_since(before.wall).unwrap_or_default();
        let slept = wall > self.timer - before.timer + SLEPT;
        // A route that is gone is no reason to ask: the answer cannot come.
        let gone = self.routes.as_deref() == Some("");
        slept || before.routes.is_some() && self.routes != before.routes && !gone
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_route_and_a_sleep_are_changes_and_a_lost_route_is_none() {
        let start = Seen { wall: SystemTime::UNIX_EPOCH, timer: Instant::now(), routes: Some("a".into()) };
        let after = |wall: u64, timer: u64, routes: &str| Seen {
            wall: start.wall + Duration::from_secs(wall),
            timer: start.timer + Duration::from_secs(timer),
            routes: Some(routes.to_string()),
        };
        for (now, want) in [
            (after(2, 2, "a"), false),
            (after(2, 2, "b"), true),
            (after(2, 2, ""), false),
            (after(3600, 2, "a"), true),
            (after(6, 2, "a"), false),
        ] {
            assert_eq!(now.differs(&start), want, "{:?}", now.routes);
        }
        assert!(after(4, 4, "a").differs(&after(2, 2, "")), "the route is back");
    }
}
