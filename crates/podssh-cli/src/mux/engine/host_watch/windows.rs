//! The notices of Windows: a change of the routes and of this host's
//! addresses (`iphlpapi`), and the end of a sleep, which a process with no
//! window hears by a callback (`powrprof`). Each is asked for alone: one that
//! the system refuses leaves the others, and the look every two seconds.

use std::ffi::c_void;
use std::time::Duration;

use windows_sys::Win32::Foundation::HANDLE;
use windows_sys::Win32::NetworkManagement::IpHelper::{
    CancelMibChangeNotify2, FreeMibTable, GetIpForwardTable2, GetUnicastIpAddressTable, MibAddInstance,
    NotifyRouteChange2, NotifyUnicastIpAddressChange, MIB_IPFORWARD_ROW2, MIB_IPFORWARD_TABLE2, MIB_NOTIFICATION_TYPE,
    MIB_UNICASTIPADDRESS_ROW, MIB_UNICASTIPADDRESS_TABLE,
};
use windows_sys::Win32::Networking::WinSock::{IpDadStatePreferred, AF_INET, AF_INET6, AF_UNSPEC, SOCKADDR_INET};
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};
use windows_sys::Win32::System::SystemInformation::GetTickCount64;
use windows_sys::Win32::System::WindowsProgramming::QueryUnbiasedInterruptTime;

use super::Heard;

/// `DEVICE_NOTIFY_CALLBACK` and `PBT_APMRESUMEAUTOMATIC` of winuser.h: the
/// second comes at each end of a sleep, whoever or whatever ended it.
const BY_CALLBACK: u32 = 2;
const RESUMED: u32 = 0x12;

/// `DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS`.
#[repr(C)]
struct Subscription {
    callback: unsafe extern "system" fn(*const c_void, u32, *const c_void) -> u32,
    context: *const c_void,
}
type Subscribe = unsafe extern "system" fn(u32, *const Subscription, *mut *mut c_void) -> u32;
type Unsubscribe = unsafe extern "system" fn(*mut c_void) -> u32;

/// The notices that were given; they end with it.
pub(super) struct Notices {
    network: Vec<HANDLE>,
    power: Option<(*mut c_void, Unsubscribe)>,
}

// SAFETY: the handles belong to the process, and the calls that end them may
// come from any thread.
unsafe impl Send for Notices {}

impl Drop for Notices {
    fn drop(&mut self) {
        for handle in &self.network {
            // SAFETY: a handle that a Notify call gave, ended once. The
            // callbacks take no lock, so the wait for them is short.
            unsafe { CancelMibChangeNotify2(*handle) };
        }
        if let Some((handle, end)) = self.power {
            // SAFETY: the handle of the registration, ended once.
            unsafe { end(handle) };
        }
    }
}

/// Tell `heard` of each change from now on.
pub(super) fn start(heard: &'static Heard) -> Notices {
    let context = std::ptr::from_ref(heard).cast::<c_void>();
    let mut network = Vec::new();
    let (mut routes, mut addresses): (HANDLE, HANDLE) = (std::ptr::null_mut(), std::ptr::null_mut());
    // SAFETY: the callbacks have the signatures of the calls, and `context`
    // lives as long as the process.
    unsafe {
        if NotifyRouteChange2(AF_UNSPEC, Some(on_route), context, false, &mut routes) == 0 {
            network.push(routes);
        }
        if NotifyUnicastIpAddressChange(AF_UNSPEC, Some(on_address), context, false, &mut addresses) == 0 {
            network.push(addresses);
        }
    }
    Notices { network, power: power(context) }
}

/// `powrprof.dll` is loaded here and not with the program: each short run of
/// podssh would pay for it.
fn power(context: *const c_void) -> Option<(*mut c_void, Unsubscribe)> {
    let name: Vec<u16> = "powrprof.dll\0".encode_utf16().collect();
    // SAFETY: a name that ends with zero; the library stays loaded, as its
    // calls are used until the end. The two types are those of powrprof.h.
    unsafe {
        let library = LoadLibraryExW(name.as_ptr(), std::ptr::null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
        if library.is_null() {
            return None;
        }
        let begin = GetProcAddress(library, c"PowerRegisterSuspendResumeNotification".as_ptr().cast())?;
        let end = GetProcAddress(library, c"PowerUnregisterSuspendResumeNotification".as_ptr().cast())?;
        let begin = std::mem::transmute::<unsafe extern "system" fn() -> isize, Subscribe>(begin);
        let end = std::mem::transmute::<unsafe extern "system" fn() -> isize, Unsubscribe>(end);
        let mut handle = std::ptr::null_mut();
        let asked = Subscription { callback: on_power, context };
        (begin(BY_CALLBACK, &asked, &mut handle) == 0).then_some((handle, end))
    }
}

unsafe extern "system" fn on_power(context: *const c_void, event: u32, _: *const c_void) -> u32 {
    if event == RESUMED {
        // SAFETY: the `Heard` of `start`, which lives as long as the process.
        unsafe { &*context.cast::<Heard>() }.woke();
    }
    0
}

unsafe extern "system" fn on_route(
    context: *const c_void,
    row: *const MIB_IPFORWARD_ROW2,
    kind: MIB_NOTIFICATION_TYPE,
) {
    // SAFETY: Windows gives the row for the time of this call, or none.
    let default = unsafe { row.as_ref() }.is_some_and(|row| row.DestinationPrefix.PrefixLength == 0);
    if default {
        // SAFETY: as in `on_power`.
        unsafe { &*context.cast::<Heard>() }.network(kind == MibAddInstance);
    }
}

unsafe extern "system" fn on_address(
    context: *const c_void,
    _: *const MIB_UNICASTIPADDRESS_ROW,
    _: MIB_NOTIFICATION_TYPE,
) {
    // SAFETY: as in `on_power`.
    unsafe { &*context.cast::<Heard>() }.network(false);
}

/// The address in words; empty for another family.
fn shown(address: &SOCKADDR_INET) -> String {
    // SAFETY: the family says which member of the union is there, and each
    // form of an address in it is the same bytes.
    unsafe {
        match address.si_family {
            AF_INET => std::net::Ipv4Addr::from(u32::from_be(address.Ipv4.sin_addr.S_un.S_addr)).to_string(),
            AF_INET6 => std::net::Ipv6Addr::from(address.Ipv6.sin6_addr.u.Byte).to_string(),
            _ => String::new(),
        }
    }
}

/// The default routes, and the addresses on their interfaces that may be used.
pub(super) fn network() -> Option<(String, Vec<String>)> {
    let mut table: *mut MIB_IPFORWARD_TABLE2 = std::ptr::null_mut();
    // SAFETY: the call writes one pointer, freed below.
    if unsafe { GetIpForwardTable2(AF_UNSPEC, &mut table) } != 0 {
        return None;
    }
    // SAFETY: the table holds so many rows behind its head, until it is freed.
    let rows = unsafe { std::slice::from_raw_parts((*table).Table.as_ptr(), (*table).NumEntries as usize) };
    let default = rows.iter().filter(|row| row.DestinationPrefix.PrefixLength == 0);
    let (mut lines, mut on): (Vec<String>, Vec<u32>) = default
        .map(|row| (format!("{} {} {}", row.InterfaceIndex, shown(&row.NextHop), row.Metric), row.InterfaceIndex))
        .unzip();
    // SAFETY: the table of the call above, freed once.
    unsafe { FreeMibTable(table.cast()) };
    lines.sort();
    on.sort_unstable();
    on.dedup();
    Some((lines.join("\n"), addresses(&on)))
}

fn addresses(on: &[u32]) -> Vec<String> {
    let mut table: *mut MIB_UNICASTIPADDRESS_TABLE = std::ptr::null_mut();
    // SAFETY: as in `network`.
    if on.is_empty() || unsafe { GetUnicastIpAddressTable(AF_UNSPEC, &mut table) } != 0 {
        return Vec::new();
    }
    // SAFETY: as in `network`.
    let rows = unsafe { std::slice::from_raw_parts((*table).Table.as_ptr(), (*table).NumEntries as usize) };
    // One that is still looked for on the network carries nothing yet.
    let used = rows.iter().filter(|row| on.contains(&row.InterfaceIndex) && row.DadState == IpDadStatePreferred);
    let mut own: Vec<String> = used.map(|row| format!("{} {}", row.InterfaceIndex, shown(&row.Address))).collect();
    // SAFETY: as in `network`.
    unsafe { FreeMibTable(table.cast()) };
    own.sort();
    own
}

/// The clock that counts a sleep, less the one that does not.
pub(super) fn asleep() -> Option<Duration> {
    let mut awake = 0u64;
    // SAFETY: the call writes one number, in units of 100 ns.
    let read = unsafe { QueryUnbiasedInterruptTime(&mut awake) } != 0;
    // SAFETY: GetTickCount64 cannot fail.
    let all = unsafe { GetTickCount64() };
    read.then(|| Duration::from_millis(all.saturating_sub(awake / 10_000)))
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::Ordering;

    use super::*;

    /// Windows gives each notice that is asked for, and takes it back; its
    /// first word of the routes, which it gives with no change when asked to,
    /// comes to the callback.
    #[test]
    fn windows_gives_the_notices() {
        static HERE: Heard = Heard::new();
        let notices = start(&HERE);
        assert_eq!((notices.network.len(), notices.power.is_some()), (2, true));
        drop(notices);

        static CALLED: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        unsafe extern "system" fn first(_: *const c_void, _: *const MIB_IPFORWARD_ROW2, _: MIB_NOTIFICATION_TYPE) {
            CALLED.fetch_add(1, Ordering::SeqCst);
        }
        let mut handle: HANDLE = std::ptr::null_mut();
        // SAFETY: as in `start`; the handle is ended below.
        unsafe {
            assert_eq!(NotifyRouteChange2(AF_UNSPEC, Some(first), std::ptr::null(), true, &mut handle), 0);
        }
        let until = std::time::Instant::now() + Duration::from_secs(10);
        while CALLED.load(Ordering::SeqCst) == 0 && std::time::Instant::now() < until {
            std::thread::sleep(Duration::from_millis(5));
        }
        // SAFETY: the handle of the call above.
        unsafe { CancelMibChangeNotify2(handle) };
        // One for each family of addresses that this host has.
        assert!(CALLED.load(Ordering::SeqCst) > 0);
    }

    /// What each callback makes of what Windows tells: a default route that
    /// came, one that went, another route, and the end of a sleep.
    #[test]
    fn each_notice_is_heard_as_what_it_is() {
        static HERE: Heard = Heard::new();
        let context = std::ptr::from_ref(&HERE).cast::<c_void>();
        let heard = || (HERE.woke.swap(false, Ordering::SeqCst), HERE.route.swap(false, Ordering::SeqCst));
        // SAFETY: a structure of numbers; the callbacks read the one length.
        let mut row: MIB_IPFORWARD_ROW2 = unsafe { std::mem::zeroed() };
        for (length, kind, came) in
            [(0, MibAddInstance, true), (0, MibAddInstance + 1, false), (24, MibAddInstance, false)]
        {
            row.DestinationPrefix.PrefixLength = length;
            // SAFETY: the context and the row are of the kinds that Windows gives.
            unsafe { on_route(context, &row, kind) };
            assert_eq!(heard(), (false, came), "/{length}, {kind}");
        }
        // SAFETY: as above; a row that is not there is no news.
        unsafe { on_route(context, std::ptr::null(), MibAddInstance) };
        assert_eq!(heard(), (false, false));
        for (event, woke) in [(RESUMED, true), (4, false), (7, false)] {
            // SAFETY: as above.
            unsafe { on_power(context, event, std::ptr::null()) };
            assert_eq!(heard(), (woke, false), "{event}");
        }
    }

    /// This host has a default route with an address of its own on it, and
    /// was awake for the most part.
    #[test]
    fn the_tables_and_the_clocks_are_read() {
        let (routes, own) = network().expect("the tables of the routes");
        assert!(routes.is_empty() || !own.is_empty(), "{routes:?} {own:?}");
        assert!(own.iter().all(|line| !line.ends_with(' ')), "{own:?}");
        let (first, second) = (asleep().unwrap(), asleep().unwrap());
        assert!(second.abs_diff(first) < Duration::from_millis(200), "{first:?} {second:?}");
    }
}
