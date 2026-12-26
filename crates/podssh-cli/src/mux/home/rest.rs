//! A resting process gives back what only its busy time needed. The program
//! is large, and the pages of its code that a start, a login or a copy ran
//! through stay mapped long after; on a host with little memory they count.
//! Once nothing ran for a while they are unmapped, once: what runs next maps
//! them again from the system's cache of the file, with no read of the disk
//! while the cache has them.

use std::sync::Arc;
use std::time::Duration;

use super::host::Host;

/// How long nothing may run before the pages go.
const AFTER: Duration = Duration::from_secs(20);

/// Wait for the end of work, then for a rest, for the life of the process.
pub(super) async fn keep_small(host: Arc<Host>) {
    loop {
        tokio::time::sleep(AFTER).await;
        if host.runs() > 0 {
            continue;
        }
        let _ = tokio::task::spawn_blocking(give_back).await;
        // At rest nothing wakes this until a client comes.
        host.worked.notified().await;
    }
}

/// Unmap the pages of the program's code. A mapping that was written to, as
/// the relocated data, is no copy of the file and is never touched: its
/// pages would come back without what was written, and the process would
/// crash.
#[cfg(target_os = "linux")]
fn give_back() {
    let Ok(text) = std::fs::read_to_string("/proc/self/smaps") else { return };
    let Ok(program) = std::fs::read_link("/proc/self/exe") else { return };
    let program = program.to_string_lossy().into_owned();
    for (at, len) in clean(&text, &program) {
        // SAFETY: a whole mapping of this program's file with no page of its
        // own: each page that is needed is read from the file again.
        unsafe { libc::madvise(at as *mut libc::c_void, len, libc::MADV_DONTNEED) };
    }
}

/// The mappings of `program` in `smaps` that cannot be written and that have
/// no page of their own. A kernel may count nothing here and say 0 for each,
/// so what can run is taken alone, which nothing writes to, unless a page of
/// its own is counted for the program's data, which each start writes to.
#[cfg(target_os = "linux")]
fn clean(smaps: &str, program: &str) -> Vec<(usize, usize)> {
    let mut found = Vec::new();
    let mut counts = false;
    let mut now: Option<(usize, usize, bool)> = None;
    for line in smaps.lines() {
        let mut words = line.split_whitespace();
        let (Some(first), second) = (words.next(), words.next()) else { continue };
        if !first.ends_with(':') {
            let range = first.split_once('-').and_then(|(from, to)| {
                let (from, to) = (usize::from_str_radix(from, 16).ok()?, usize::from_str_radix(to, 16).ok()?);
                Some((from, to.checked_sub(from)?))
            });
            let rights = second.unwrap_or("w");
            let whole = !rights.contains('w') && line.ends_with(program);
            now = range.filter(|_| whole).map(|(at, len)| (at, len, rights.contains('x')));
        } else if first == "Anonymous:" {
            if second == Some("0") {
                found.extend(now.take());
            } else {
                counts |= second.is_some();
            }
        }
    }
    found.into_iter().filter(|(_, _, runs)| *runs || counts).map(|(at, len, _)| (at, len)).collect()
}

/// On Windows the working set, which the system fills again as pages are
/// used; the private bytes stay as they are.
#[cfg(windows)]
fn give_back() {
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, SetProcessWorkingSetSize};
    // SAFETY: the pseudo-handle of this process; both sizes at their most is
    // the call that empties the working set.
    unsafe { SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX) };
}

#[cfg(not(any(target_os = "linux", windows)))]
fn give_back() {}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    /// Only a clean mapping of the program itself: not one that was written
    /// to (the relocated data), not one that can be, not another file's.
    #[test]
    fn only_the_clean_pages_of_the_program_go() {
        let of = |range: &str, rights: &str, file: &str, own: u32| {
            format!(
                "{range} {rights} 00000000 00:1f 77 {file}\nSize: 8 kB\nRss: 4 kB\nAnonymous: {own} kB\nVmFlags: rd\n"
            )
        };
        let smaps = [
            of("1000-3000", "r--p", "/opt/podssh", 0),
            of("3000-7000", "r-xp", "/opt/podssh", 0),
            of("7000-8000", "r--p", "/opt/podssh", 4),
            of("8000-9000", "rw-p", "/opt/podssh", 0),
            of("9000-a000", "r-xp", "/lib/libc.so", 0),
            of("a000-b000", "rw-p", "", 0),
        ]
        .concat();
        assert_eq!(clean(&smaps, "/opt/podssh"), [(0x1000, 0x2000), (0x3000, 0x4000)]);
        // A kernel that says 0 for the relocated data too.
        let silent = smaps.replace("Anonymous: 4", "Anonymous: 0");
        assert_eq!(clean(&silent, "/opt/podssh"), [(0x3000, 0x4000)]);
        // On this very test, which goes on.
        give_back();
    }
}
