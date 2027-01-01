//! A kept run tries again at once when the host's default route changes (T-1184): a new Wi-Fi or
//! a VPN up or down is a change that a read of the routing table sees, and the wait of
//! `persist` need not run out first. The table is read, never listened to: no socket, no
//! helper (rule 2), and where it cannot be read (not Linux, `/proc` refused) there is no watch
//! and the wait is the old one (rule 1). podcrates is asked for a shared watcher (COORD in
//! T-1184); this module is the fallback until it exists.

use std::future::Future;
use std::time::Duration;

/// How often the table is read while a run waits.
const POLL: Duration = Duration::from_secs(2);
/// After a change, the table settles for this long before the run connects: a change of network
/// is often a few writes, and the first of them has no address yet.
const SETTLE: Duration = Duration::from_secs(1);

/// The default routes of the IPv4 table (`/proc/net/route`) and of IPv6's (`/proc/net/ipv6_route`)
/// as one comparable string: the interface, gateway and metric of each, sorted. A table with
/// no default route gives the empty string, which is itself a state: the network is gone.
pub fn fingerprint(v4: Option<&str>, v6: Option<&str>) -> Option<String> {
    if v4.is_none() && v6.is_none() {
        return None;
    }
    let mut routes = Vec::new();
    for line in v4.unwrap_or_default().lines().skip(1) {
        // Iface Destination Gateway Flags RefCnt Use Metric Mask ...
        let f: Vec<&str> = line.split_whitespace().collect();
        let up = f.get(3).and_then(|x| u32::from_str_radix(x, 16).ok()).is_some_and(|x| x & 1 != 0);
        if f.len() >= 8 && up && f[1] == "00000000" && f[7] == "00000000" {
            routes.push(format!("4 {} {} {}", f[0], f[2], f[6]));
        }
    }
    for line in v6.unwrap_or_default().lines() {
        // dest plen src slen nexthop metric refcnt use flags iface
        let f: Vec<&str> = line.split_whitespace().collect();
        let reject = f.get(8).and_then(|x| u32::from_str_radix(x, 16).ok()).is_some_and(|x| x & 0x0200 != 0);
        if f.len() >= 10 && !reject && f[1] == "00" && f[0].bytes().all(|b| b == b'0') {
            routes.push(format!("6 {} {} {}", f[9], f[4], f[5]));
        }
    }
    routes.sort();
    Some(routes.join("\n"))
}

/// The interfaces that `routes`, a [`fingerprint`], names.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn interfaces(routes: &str) -> Vec<&str> {
    let mut names: Vec<&str> = routes.lines().filter_map(|line| line.split(' ').nth(1)).collect();
    names.sort_unstable();
    names.dedup();
    names
}

/// The table now, or `None` where it cannot be read.
pub async fn snapshot() -> Option<String> {
    if !cfg!(target_os = "linux") {
        return None;
    }
    let v4 = tokio::fs::read_to_string("/proc/net/route").await.ok();
    let v6 = tokio::fs::read_to_string("/proc/net/ipv6_route").await.ok();
    fingerprint(v4.as_deref(), v6.as_deref())
}

/// The table as it stood when a connection began.
pub struct Watch(Option<String>);

impl Watch {
    pub async fn start() -> Watch {
        Watch(snapshot().await)
    }

    /// Resolves when the table differs from the one at the start, settled; never where it
    /// cannot be read. The first read is at once: the change may be the cause of the loss.
    pub async fn changed(&self) {
        let Some(base) = self.0.as_deref() else { return std::future::pending().await };
        loop {
            if snapshot().await.is_some_and(|now| now != base) {
                tokio::time::sleep(SETTLE).await;
                return;
            }
            tokio::time::sleep(POLL).await;
        }
    }
}

/// Wait `wait`, or until `changed` resolves; true when the change cut it short.
pub async fn pause(wait: Duration, changed: impl Future<Output = ()>) -> bool {
    tokio::select! {
        _ = tokio::time::sleep(wait) => false,
        _ = changed => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const V4: &str = "Iface\tDestination\tGateway\tFlags\tRefCnt\tUse\tMetric\tMask\tMTU\tWindow\tIRTT\n\
        wlan0\t00000000\t0100A8C0\t0003\t0\t0\t600\t00000000\t0\t0\t0\n\
        wlan0\t0000A8C0\t00000000\t0001\t0\t0\t600\t00FFFFFF\t0\t0\t0\n";

    /// One rule: the fingerprint changes with the default route, not with other routes.
    #[test]
    fn the_fingerprint_follows_the_default_route_only() {
        let base = fingerprint(Some(V4), None);
        assert!(base.as_deref().is_some_and(|b| b.contains("wlan0 0100A8C0 600")));
        assert_eq!(interfaces(base.as_deref().unwrap()), ["wlan0"]);
        assert!(interfaces("").is_empty());
        let other_net = V4.replace("0000A8C0\t00000000", "0000A9C0\t00000000");
        assert_eq!(fingerprint(Some(&other_net), None), base);
        let new_gw = V4.replace("0100A8C0", "0100000A");
        assert_ne!(fingerprint(Some(&new_gw), None), base);
        let new_if = V4.replace("wlan0\t00000000", "tun0\t00000000");
        assert_ne!(fingerprint(Some(&new_if), None), base);
        let down = V4.replace("0003", "0002");
        assert_eq!(fingerprint(Some(&down), None).as_deref(), Some(""));
        // IPv6: the default is the all-zero destination with prefix 00; a reject route is no route.
        let z = "00000000000000000000000000000000";
        let v6 = format!("{z} 00 {z} 00 fe800000000000000000000000000001 00000400 00000001 00000000 00000003 eth0\n");
        assert!(fingerprint(None, Some(&v6)).unwrap().contains("6 eth0"));
        let rej = v6.replace("00000003 eth0", "00000203 lo");
        assert_eq!(fingerprint(None, Some(&rej)).as_deref(), Some(""));
    }

    #[test]
    fn an_unreadable_table_gives_no_fingerprint_and_so_no_watch() {
        assert_eq!(fingerprint(None, None), None);
    }

    #[tokio::test]
    async fn a_change_of_route_ends_the_wait_at_once_and_no_watcher_keeps_it() {
        let began = std::time::Instant::now();
        assert!(pause(Duration::from_secs(30), std::future::ready(())).await);
        assert!(began.elapsed() < Duration::from_secs(5));
        let none = Watch(None);
        assert!(!pause(Duration::from_millis(50), none.changed()).await);
    }
}
