//! What happens to this host and matters to each warm connection: its default
//! route or the address on it changed, or it slept. One watch serves all
//! machines of a process.
//!
//! Two paths lead here, and each works alone. The host is looked at every two
//! seconds; and where the system tells of a change by itself (Windows, macOS),
//! its word brings the look at once. A system that tells nothing, or refuses
//! the notice, leaves the look.

#[cfg(target_vendor = "apple")]
#[path = "host_watch/apple.rs"]
mod notice;
#[cfg(any(target_vendor = "apple", test))]
#[path = "host_watch/route_message.rs"]
mod route_message;
#[cfg(windows)]
#[path = "host_watch/windows.rs"]
mod notice;

use std::convert::Infallible;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime};

use tokio::sync::Notify;
use tokio::time::Instant;

#[cfg(target_os = "linux")]
use crate::ssh::route_watch;

/// How often the host is looked at.
const EVERY: Duration = Duration::from_secs(2);
/// The wall clock went on by this much more than the timer's, or the look came
/// this late: the host slept, or this process stood still.
const SLEPT: Duration = Duration::from_secs(5);
/// The clock that counts a sleep went on by this much more than the one that
/// does not. No one sets these two, so little is enough.
const ASLEEP: Duration = Duration::from_secs(1);
/// A change of network is a few notices in a row, and the first has no address
/// yet: the look waits so long after one.
const SETTLE: Duration = Duration::from_millis(300);

/// What the system told, from whatever thread. It lives as long as the
/// process, so a notice that comes late finds it.
pub(super) struct Heard {
    /// The host came back from a sleep.
    woke: AtomicBool,
    /// A default route came: also one that is equal to the one that went.
    route: AtomicBool,
    look: Notify,
}

impl Heard {
    const fn new() -> Heard {
        Heard { woke: AtomicBool::new(false), route: AtomicBool::new(false), look: Notify::const_new() }
    }

    #[cfg_attr(not(any(windows, target_vendor = "apple", test)), allow(dead_code))]
    pub(super) fn woke(&self) {
        self.woke.store(true, Ordering::SeqCst);
        self.look.notify_one();
    }

    /// Something of the network changed; `came`: a default route did.
    #[cfg_attr(not(any(windows, target_vendor = "apple", test)), allow(dead_code))]
    pub(super) fn network(&self, came: bool) {
        self.route.fetch_or(came, Ordering::SeqCst);
        self.look.notify_one();
    }
}

static HEARD: Heard = Heard::new();

/// Call `changed` after each change, for as long as this runs.
pub(in crate::mux) async fn follow(changed: impl Fn()) -> Infallible {
    #[cfg(any(windows, target_vendor = "apple"))]
    let _notices = notice::start(&HEARD);
    watch(&HEARD, Seen::now, changed).await
}

async fn watch(heard: &Heard, look: impl Fn(Option<&Seen>) -> Seen, changed: impl Fn()) -> Infallible {
    let mut seen = look(None);
    loop {
        let due = Instant::now() + EVERY;
        tokio::select! {
            () = heard.look.notified() => if !heard.woke.load(Ordering::SeqCst) {
                tokio::time::sleep(SETTLE).await;
            },
            () = tokio::time::sleep_until(due) => {}
        }
        let late = Instant::now() > due + SLEPT;
        let woke = heard.woke.swap(false, Ordering::SeqCst);
        let now = look(Some(&seen));
        // A route that came while none can be read is there in a moment.
        let route = !now.gone() && heard.route.swap(false, Ordering::SeqCst);
        if woke || route || late || now.differs(&seen) {
            changed();
        }
        seen = now;
    }
}

struct Seen {
    wall: SystemTime,
    timer: Instant,
    /// How long the host slept since its start, where two clocks tell it.
    asleep: Option<Duration>,
    /// The default routes, and the addresses of this host on their
    /// interfaces, where they can be read.
    routes: Option<String>,
    addresses: Vec<String>,
}

impl Seen {
    /// What is read is the kernel's and small, so it waits for nothing. Routes
    /// that cannot be read this once stay as they were.
    fn now(before: Option<&Seen>) -> Seen {
        let network = network().or_else(|| before.and_then(|b| Some((b.routes.clone()?, b.addresses.clone()))));
        let (routes, addresses) = network.map_or((None, Vec::new()), |(routes, own)| (Some(routes), own));
        Seen { wall: SystemTime::now(), timer: Instant::now(), asleep: asleep(), routes, addresses }
    }

    /// There is no default route.
    fn gone(&self) -> bool {
        self.routes.as_deref() == Some("")
    }

    fn differs(&self, before: &Seen) -> bool {
        let wall = self.wall.duration_since(before.wall).unwrap_or_default();
        let slept = wall > self.timer - before.timer + SLEPT
            || self.asleep.zip(before.asleep).is_some_and(|(now, then)| now > then + ASLEEP);
        // A route or an address that is gone is no reason to ask: the answer
        // cannot come.
        let new = self.addresses.iter().any(|own| !before.addresses.contains(own));
        slept || before.routes.is_some() && !self.gone() && (self.routes != before.routes || new)
    }
}

/// The default routes, and the addresses on their interfaces.
#[cfg(target_os = "linux")]
fn network() -> Option<(String, Vec<String>)> {
    let file = |path: &str| std::fs::read_to_string(path).ok();
    let (v4, v6) = (file("/proc/net/route"), file("/proc/net/ipv6_route"));
    let routes = route_watch::fingerprint(v4.as_deref(), v6.as_deref())?;
    let own = own_addresses(&route_watch::interfaces(&routes));
    Some((routes, own))
}

#[cfg(windows)]
fn network() -> Option<(String, Vec<String>)> {
    notice::network()
}

/// The routing socket tells of them, or nothing does.
#[cfg(not(any(target_os = "linux", windows)))]
fn network() -> Option<(String, Vec<String>)> {
    None
}

/// The addresses of this host on `interfaces`.
#[cfg(target_os = "linux")]
fn own_addresses(interfaces: &[&str]) -> Vec<String> {
    let mut all: *mut libc::ifaddrs = std::ptr::null_mut();
    // SAFETY: getifaddrs writes one pointer, freed below.
    if interfaces.is_empty() || unsafe { libc::getifaddrs(&mut all) } != 0 {
        return Vec::new();
    }
    let (mut own, mut at) = (Vec::new(), all);
    while !at.is_null() {
        // SAFETY: an entry of the list, which lives until freeifaddrs.
        let entry = unsafe { &*at };
        at = entry.ifa_next;
        // SAFETY: the name is a string of the same list.
        let name = unsafe { std::ffi::CStr::from_ptr(entry.ifa_name) }.to_string_lossy();
        if entry.ifa_addr.is_null() || !interfaces.contains(&&*name) {
            continue;
        }
        // SAFETY: the family says which kind of address stands there.
        let address = unsafe {
            match i32::from((*entry.ifa_addr).sa_family) {
                libc::AF_INET => {
                    let v4 = &*entry.ifa_addr.cast::<libc::sockaddr_in>();
                    std::net::Ipv4Addr::from(u32::from_be(v4.sin_addr.s_addr)).to_string()
                }
                libc::AF_INET6 => {
                    let v6 = &*entry.ifa_addr.cast::<libc::sockaddr_in6>();
                    std::net::Ipv6Addr::from(v6.sin6_addr.s6_addr).to_string()
                }
                _ => continue,
            }
        };
        own.push(format!("{name} {address}"));
    }
    // SAFETY: the list that getifaddrs made, freed once.
    unsafe { libc::freeifaddrs(all) };
    own.sort();
    own
}

#[cfg(windows)]
fn asleep() -> Option<Duration> {
    notice::asleep()
}

/// The wall clock tells it there.
#[cfg(not(windows))]
fn asleep() -> Option<Duration> {
    None
}

#[cfg(test)]
#[path = "host_watch/tests.rs"]
mod tests;
