//! A process by its number and its birth. A number alone may belong to a
//! stranger later, so nothing is ended by a number alone.

/// When the process `pid` began, in the system's own words; empty where it
/// is gone or the system does not say.
#[cfg(target_os = "linux")]
pub fn born(pid: u32) -> String {
    let Ok(stat) = std::fs::read_to_string(format!("/proc/{pid}/stat")) else { return String::new() };
    let Some(fields) = pod_core::proc_stat::after_name(&stat) else { return String::new() };
    // A zombie has ended: field 3 is the state, field 22 the start in ticks
    // since the boot, so the boot belongs to it.
    if fields.first() == Some(&"Z") {
        return String::new();
    }
    let boot = std::fs::read_to_string("/proc/sys/kernel/random/boot_id").unwrap_or_default();
    fields.get(19).map_or_else(String::new, |start| format!("{}/{start}", boot.trim()))
}

#[cfg(windows)]
pub fn born(pid: u32) -> String {
    windows::open(pid, 0).map_or_else(String::new, |process| process.born())
}

#[cfg(not(any(target_os = "linux", windows)))]
pub fn born(_: u32) -> String {
    String::new()
}

/// End the process `pid` that was born at `birth`; false where that process
/// is gone or its birth is not known.
pub fn end(pid: u32, birth: &str) -> bool {
    if birth.is_empty() || pid == std::process::id() {
        return false;
    }
    #[cfg(windows)]
    {
        // The birth is read from the handle that ends it.
        windows::open(pid, windows_sys::Win32::System::Threading::PROCESS_TERMINATE)
            .is_some_and(|process| process.born() == birth && process.end())
    }
    #[cfg(not(windows))]
    {
        let Ok(number) = i32::try_from(pid) else { return false };
        // SAFETY: a signal to a process of this user that was just read.
        born(pid) == birth && unsafe { libc::kill(number, libc::SIGKILL) } == 0
    }
}

/// Whether the process `pid` that was born at `birth` surely is no more. A
/// system that does not say it just now (no descriptor is left, say) is no
/// proof.
pub fn is_gone(pid: u32, birth: &str) -> bool {
    let now = born(pid);
    if !now.is_empty() {
        return now != birth;
    }
    #[cfg(target_os = "linux")]
    return match std::fs::read_to_string(format!("/proc/{pid}/stat")) {
        // It says nothing of a zombie, and nothing else that can be read.
        Ok(_) => born(pid).is_empty(),
        Err(e) => e.kind() == std::io::ErrorKind::NotFound || e.raw_os_error() == Some(libc::ESRCH),
    };
    #[cfg(windows)]
    return windows::is_gone(pid);
    #[cfg(not(any(target_os = "linux", windows)))]
    false
}

fn recorded(record: &serde_json::Value) -> Option<(u32, &str)> {
    let pid = record.get("pid").and_then(serde_json::Value::as_u64).and_then(|pid| u32::try_from(pid).ok())?;
    let birth = record.get("born").and_then(serde_json::Value::as_str).filter(|b| !b.is_empty())?;
    Some((pid, birth))
}

/// End the process that a record names, where it is still that one.
pub fn end_recorded(record: &serde_json::Value) -> bool {
    recorded(record).is_some_and(|(pid, birth)| end(pid, birth))
}

/// Whether the process that a record names still runs.
pub fn lives(record: &serde_json::Value) -> bool {
    recorded(record).is_some_and(|(pid, birth)| born(pid) == birth)
}

#[cfg(windows)]
mod windows {
    use windows_sys::Win32::Foundation::{CloseHandle, FILETIME, HANDLE};
    use windows_sys::Win32::System::Threading::{
        GetExitCodeProcess, GetProcessTimes, OpenProcess, TerminateProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };

    /// `STILL_ACTIVE`.
    const ACTIVE: u32 = 259;

    pub struct Process(HANDLE);

    impl Drop for Process {
        fn drop(&mut self) {
            // SAFETY: the handle was opened by `open`, and is closed once.
            unsafe { CloseHandle(self.0) };
        }
    }

    pub fn open(pid: u32, also: u32) -> Option<Process> {
        // SAFETY: no pointer; the handle is closed by the drop.
        let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | also, 0, pid) };
        (!handle.is_null()).then_some(Process(handle))
    }

    /// No process has the number, or the one that had it ended and somebody
    /// still holds its handle.
    pub fn is_gone(pid: u32) -> bool {
        use windows_sys::Win32::Foundation::{GetLastError, ERROR_INVALID_PARAMETER};
        match open(pid, 0) {
            Some(process) => {
                let mut code = ACTIVE;
                // SAFETY: an open handle, and a place of this frame.
                unsafe { GetExitCodeProcess(process.0, &mut code) != 0 && code != ACTIVE }
            }
            // SAFETY: no argument; the error of the open just before.
            None => unsafe { GetLastError() == ERROR_INVALID_PARAMETER },
        }
    }

    impl Process {
        pub fn born(&self) -> String {
            let (mut created, mut other) = (FILETIME::default(), [FILETIME::default(); 3]);
            let mut code = 0;
            let [exited, kernel, user] = &mut other;
            // SAFETY: an open handle, and places of this frame.
            let read = unsafe {
                GetProcessTimes(self.0, &mut created, exited, kernel, user) != 0
                    && GetExitCodeProcess(self.0, &mut code) != 0
            };
            if !read || code != ACTIVE {
                return String::new();
            }
            format!("{}", (u64::from(created.dwHighDateTime) << 32) | u64::from(created.dwLowDateTime))
        }

        pub fn end(&self) -> bool {
            // SAFETY: a handle opened with the right to end the process.
            unsafe { TerminateProcess(self.0, 1) != 0 }
        }
    }
}
