//! The named pipe of a mux on Windows (T-1082). Its security descriptor
//! has an access list with one entry, this user's: no other user may open
//! it, also where the default list of a pipe lets each user read. Its first
//! instance is made with `FILE_FLAG_FIRST_PIPE_INSTANCE`, so a pipe of that
//! name made before by another program refuses the bind, and no client of
//! a remote host is taken. Each end checks the other: the daemon closes a
//! client whose process runs as another user, as `podssh pipe` does
//! (`listen_win.rs`), and a client refuses a server of another user, by its
//! process and by the pipe's owner, so a pipe that another user made first
//! never gets a command.
//!
//! The name is `\\.\pipe\podssh-mux-USER-KEY~DIGEST`, or, for a mux of a home,
//! `\\.\pipe\podssh-muxhome-USER-HOME-KEY~DIGEST`, USER and HOME each a
//! digest, and DIGEST that of the exact name ([`key`]).

use std::io;
use std::os::windows::io::AsRawHandle;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use tokio::net::windows::named_pipe::{NamedPipeClient, NamedPipeServer, ServerOptions};
use windows_sys::Win32::Foundation::{GENERIC_ALL, HANDLE};
use windows_sys::Win32::Security::{
    AddAccessAllowedAce, EqualSid, GetKernelObjectSecurity, GetLengthSid, GetSecurityDescriptorOwner, InitializeAcl,
    InitializeSecurityDescriptor, SetSecurityDescriptorDacl, SetSecurityDescriptorOwner, ACCESS_ALLOWED_ACE, ACL,
    ACL_REVISION, OWNER_SECURITY_INFORMATION, SECURITY_ATTRIBUTES, SECURITY_DESCRIPTOR, TOKEN_USER,
};
use windows_sys::Win32::System::Pipes::GetNamedPipeServerProcessId;
use windows_sys::Win32::System::Threading::GetCurrentProcess;

use super::local::{not_ours, Site};
use crate::exitmap::sysexits::EX_UNAVAILABLE;
use crate::pipe::listen_win::{pipe_pid, same_user, token_user};

/// `SECURITY_DESCRIPTOR_REVISION` of winnt.h.
const SD_REVISION: u32 = 1;

/// This process's user, and a security descriptor that lets that user
/// alone open the pipe. The descriptor points into the access list, which
/// lives as long as it.
pub(crate) struct OwnerOnly {
    /// This process's `TOKEN_USER`, in words for its alignment.
    ours: Vec<u64>,
    /// The access list, in words for its alignment.
    _acl: Vec<u64>,
    descriptor: Box<SECURITY_DESCRIPTOR>,
}

// SAFETY: its pointers go into its own heap buffers alone, which move with it
// and which no thread has a part in.
unsafe impl Send for OwnerOnly {}

impl OwnerOnly {
    pub(crate) fn new() -> io::Result<OwnerOnly> {
        // SAFETY: the pseudo-handle of this process needs no closing.
        let ours = token_user(unsafe { GetCurrentProcess() })?;
        // SAFETY: the buffer holds a TOKEN_USER that GetTokenInformation
        // wrote, aligned as u64; its SID points inside the same buffer.
        let sid = unsafe { (*(ours.as_ptr() as *const TOKEN_USER)).User.Sid };
        // SAFETY: a valid SID of the buffer above.
        let sid_len = unsafe { GetLengthSid(sid) } as usize;
        let acl_len = std::mem::size_of::<ACL>() + std::mem::size_of::<ACCESS_ALLOWED_ACE>()
            - std::mem::size_of::<u32>()
            + sid_len;
        let mut acl = vec![0u64; acl_len.div_ceil(8)];
        let acl_ptr = acl.as_mut_ptr() as *mut ACL;
        // SAFETY: `acl` holds `acl_len` bytes, aligned for an ACL; the
        // calls write inside it, and the ACE copies the SID.
        let made = unsafe {
            InitializeAcl(acl_ptr, acl_len as u32, ACL_REVISION) != 0
                && AddAccessAllowedAce(acl_ptr, ACL_REVISION, GENERIC_ALL, sid) != 0
        };
        if !made {
            return Err(io::Error::last_os_error());
        }
        let mut descriptor: Box<SECURITY_DESCRIPTOR> = Box::default();
        let at = (&mut *descriptor as *mut SECURITY_DESCRIPTOR).cast();
        // SAFETY: an absolute descriptor in its own box; its DACL points at
        // `acl`, whose heap buffer this value keeps and never moves.
        let made = unsafe {
            InitializeSecurityDescriptor(at, SD_REVISION) != 0
                && SetSecurityDescriptorDacl(at, 1, acl_ptr, 0) != 0
                && SetSecurityDescriptorOwner(at, sid, 0) != 0
        };
        if !made {
            return Err(io::Error::last_os_error());
        }
        Ok(OwnerOnly { ours, _acl: acl, descriptor })
    }

    /// This process's `TOKEN_USER`, to compare with a peer's.
    fn user(&self) -> &[u64] {
        &self.ours
    }

    /// A short name of this user: a digest of its SID, for the pipe's name.
    fn tag(&self) -> String {
        // SAFETY: as in `new`.
        let sid = unsafe { (*(self.ours.as_ptr() as *const TOKEN_USER)).User.Sid };
        // SAFETY: the SID is valid for its length, inside `ours`.
        let bytes = unsafe { std::slice::from_raw_parts(sid as *const u8, GetLengthSid(sid) as usize) };
        format!("{:016x}", super::place::digest(bytes))
    }

    /// The attributes of a pipe of this user alone, for as long as `self` is.
    pub(crate) fn attributes(&mut self) -> SECURITY_ATTRIBUTES {
        SECURITY_ATTRIBUTES {
            nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: (&mut *self.descriptor as *mut SECURITY_DESCRIPTOR).cast(),
            bInheritHandle: 0,
        }
    }

    /// One instance of the pipe `name` with this descriptor.
    fn instance(&mut self, name: &str, first: bool) -> io::Result<NamedPipeServer> {
        let mut attributes = self.attributes();
        let mut options = ServerOptions::new();
        options.first_pipe_instance(first).reject_remote_clients(true);
        let raw = (&mut attributes as *mut SECURITY_ATTRIBUTES).cast();
        // SAFETY: `attributes` lives through the call, and its descriptor
        // through this value.
        unsafe { options.create_with_security_attributes_raw(name, raw) }
    }
}

/// The key of `host` in a pipe's name. Windows folds case in the namespace of
/// pipes and in the name of the start's lock, so the exact spelling goes in as
/// a digest behind the readable key; a '~' occurs in no key of `place::key`.
pub(super) fn key(host: &str) -> String {
    use sha2::{Digest, Sha256};
    format!("{}~{}", super::place::key(host), crate::net::token::hex(&Sha256::digest(host.as_bytes())))
}

/// The start of the name of each pipe of a mux of `site`.
fn prefix(owner: &OwnerOnly, site: &Site) -> String {
    match site {
        Site::Own => format!(r"\\.\pipe\podssh-mux-{}-", owner.tag()),
        Site::Home(home) => format!(r"\\.\pipe\podssh-muxhome-{}-{}-", owner.tag(), home.tag()),
    }
}

/// The pipe of the mux of `key`, for this user.
pub(super) fn place(site: &Site, key: &str) -> io::Result<String> {
    Ok(format!("{}{key}", prefix(&owner()?, site)))
}

fn owner() -> io::Result<OwnerOnly> {
    OwnerOnly::new().map_err(|e| {
        io::Error::new(e.kind(), format!("this process's user cannot be read: {}", podssh_ws::text::said(&e)))
    })
}

/// The path that the turn's lock of `key` stands beside: in the home, else in
/// the first directory of the cache's `mux` that podssh can make private; the
/// error says why none can.
pub(super) fn turn_place(site: &Site, key: &str) -> Result<PathBuf, String> {
    let name = format!("{key}.pipe");
    if let Site::Home(home) = site {
        return Ok(home.run().join(name));
    }
    let mut why = Vec::new();
    for dir in podssh_relay::cache::candidate_dirs() {
        let dir = dir.join("mux");
        match podssh_relay::cache::private_dir(&dir) {
            Ok(()) => return Ok(dir.join(name)),
            Err(e) => why.push(format!("{}: {}", dir.display(), podssh_ws::text::said(&e))),
        }
    }
    if why.is_empty() {
        why.push(format!("{} is none", podssh_relay::cache::DIR_ENV));
    }
    Err(format!("no directory takes the turn's lock: {}", why.join("; ")))
}

/// Each pipe of a mux of `site`: the key and the name.
pub(super) fn all(site: &Site) -> io::Result<Vec<(String, String)>> {
    let prefix = prefix(&owner()?, site);
    let mut found: Vec<(String, String)> = std::fs::read_dir(r"\\.\pipe\")?
        .flatten()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .map(|name| format!(r"\\.\pipe\{name}"))
        .filter_map(|pipe| pipe.strip_prefix(&prefix).map(|key| (key.to_string(), pipe.clone())))
        .collect();
    found.sort();
    found.dedup();
    Ok(found)
}

/// How many instances wait for a client. One that finds none free tries again
/// after a pause, so that a burst of commands took as many pauses as it had
/// commands for each instance.
const WAITING: usize = 8;

/// The pipe of a daemon: the instances that wait for the next clients.
pub(super) struct Listener {
    name: String,
    owner: OwnerOnly,
    next: Vec<NamedPipeServer>,
    /// No instance is made after `next`.
    last: bool,
}

/// How long a new process waits for a free instance of the one before it.
const BESIDE: Duration = Duration::from_secs(1);
/// `ERROR_PIPE_BUSY`: each instance has a client.
const PIPE_BUSY: i32 = 231;

/// The pipe's list does not let this process in.
fn closed_to_us(name: &str) -> io::Error {
    let why = format!(
        "{name} is closed to this process: a program of another user has the name, or one of this user with \
         administrator rights where this one has none"
    );
    io::Error::new(io::ErrorKind::PermissionDenied, why)
}

impl Listener {
    /// The first instance of `name`, for the mux of `host`: the exit code and
    /// the line when a pipe of that name is there already, a mux that runs,
    /// or another program's pipe.
    pub(super) fn first(name: &str, host: &str) -> Result<Listener, (i32, String)> {
        let made = OwnerOnly::new().and_then(|mut owner| {
            let next = owner.instance(name, true)?;
            Ok(Listener { name: name.to_string(), owner, next: vec![next], last: false })
        });
        made.map_err(|e| {
            let why = format!(
                "{name}: a pipe of that name is there already (a mux of {host}, or another program's), or this user \
                 may not make it: {}",
                podssh_ws::text::said(&e)
            );
            (EX_UNAVAILABLE, why)
        })
    }

    /// One more instance of `name`, beside those of the process that is being
    /// replaced, once that is known to be this user's.
    pub(super) fn beside(name: &str) -> io::Result<Listener> {
        let mut owner = owner()?;
        let until = Instant::now() + BESIDE;
        let next = loop {
            let made = match tokio::net::windows::named_pipe::ClientOptions::new().open(name) {
                Ok(client) => match served_by_this_user(&client) {
                    Ok(true) => owner.instance(name, false),
                    Ok(false) => return Err(not_ours(name, "a process")),
                    // It ended just now.
                    Err(e) => Err(e),
                },
                Err(e) if e.kind() == io::ErrorKind::NotFound => owner.instance(name, true),
                Err(e) if e.kind() == io::ErrorKind::PermissionDenied => return Err(closed_to_us(name)),
                // Each instance has a client: whose they are is not known yet.
                Err(e) => Err(e),
            };
            match made {
                Ok(next) => break next,
                Err(e) if Instant::now() > until && e.raw_os_error() == Some(PIPE_BUSY) => {
                    let why = format!("{name}: whoever has this name takes no client, and does not say whose it is");
                    return Err(io::Error::new(io::ErrorKind::WouldBlock, why));
                }
                Err(e) if Instant::now() > until => return Err(e),
                Err(_) => std::thread::sleep(Duration::from_millis(10)),
            }
        };
        Ok(Listener { name: name.to_string(), owner, next: vec![next], last: false })
    }

    /// Take the clients that the last instances may have, and no other ones.
    pub(super) fn last_clients(&mut self) {
        self.last = true;
    }

    /// The next client of this user; another user's is closed, and `say`
    /// has the line.
    pub(super) async fn accept(&mut self, say: &mut (dyn FnMut(&str) + Send)) -> io::Result<NamedPipeServer> {
        let mut gone = 0;
        loop {
            // The next instances at once: a client that comes meanwhile finds
            // one; those that cannot be made are made at the next accept.
            let made = self.fill();
            if self.next.is_empty() {
                return Err(made.err().unwrap_or_else(|| io::ErrorKind::NotConnected.into()));
            }
            // An instance stays while the wait goes on: a wait that is given
            // up loses no client.
            let (came, at) = {
                let waits = self.next.iter().map(|server| Box::pin(server.connect()));
                let (came, at, _) = futures_util::future::select_all(waits).await;
                (came, at)
            };
            let server = self.next.remove(at);
            match came {
                Ok(()) => {}
                // It came and went, and Windows has several errors for that.
                // Its instance takes no other one. The caller pauses after an
                // error: a burst of such clients is none.
                Err(_) if gone < 4 * WAITING => {
                    gone += 1;
                    continue;
                }
                Err(e) => {
                    let _ = self.fill();
                    return Err(e);
                }
            }
            let _ = self.fill();
            match pipe_pid(&server).and_then(|pid| same_user(self.owner.user(), pid)) {
                Ok(true) => return Ok(server),
                Ok(false) => say("closed a client of another user: this mux is for this user"),
                Err(e) => say(&format!("closed a client whose user is not known: {}", podssh_ws::text::said(&e))),
            }
        }
    }

    /// See that [`WAITING`] instances are there; the first error of one.
    fn fill(&mut self) -> io::Result<()> {
        while !self.last && self.next.len() < WAITING {
            self.next.push(self.owner.instance(&self.name, false)?);
        }
        Ok(())
    }
}

/// The digest of this user in the names of its pipes.
pub(super) fn user_tag() -> io::Result<String> {
    Ok(owner()?.tag())
}

/// The pipe `name` as a client, once its server is known to run as this
/// user. A pipe whose instances are all busy is asked again for 5 s.
pub(super) async fn connect(name: &str) -> io::Result<NamedPipeClient> {
    let client = crate::pipe::unix::named_pipe(name).await.map_err(|e| match e.kind() {
        io::ErrorKind::PermissionDenied => closed_to_us(name),
        _ => e,
    })?;
    if served_by_this_user(&client)? {
        return Ok(client);
    }
    let who = server_pid(&client).map_or_else(|_| "a process".into(), |pid| format!("process {pid}"));
    Err(not_ours(name, &who))
}

/// Whether the server of the pipe behind `client` is this user, by two signs:
/// the user of the process that made the pipe, and the owner of the pipe
/// itself. The process alone is no proof: one can make a pipe, leave it to
/// another process and end, and Windows gives its number to a new process,
/// which can be this user's. Another user cannot make a pipe that this one
/// owns, and each pipe of podssh names its user as the owner
/// ([`OwnerOnly::new`]), so the group of the administrators is no sign of it.
pub(crate) fn served_by_this_user(client: &impl AsRawHandle) -> io::Result<bool> {
    let ours = owner()?;
    if !owned_by(client.as_raw_handle() as HANDLE, ours.user())? {
        return Ok(false);
    }
    same_user(ours.user(), server_pid(client)?)
}

fn server_pid(client: &impl AsRawHandle) -> io::Result<u32> {
    let mut pid: u32 = 0;
    // SAFETY: the handle is the client's, open while it is borrowed.
    if unsafe { GetNamedPipeServerProcessId(client.as_raw_handle() as HANDLE, &mut pid) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(pid)
}

/// Whether `pipe` is owned by the user of `ours`, a `TOKEN_USER`.
fn owned_by(pipe: HANDLE, ours: &[u64]) -> io::Result<bool> {
    let mut length = 0;
    // SAFETY: a call with no buffer asks for the length.
    unsafe { GetKernelObjectSecurity(pipe, OWNER_SECURITY_INFORMATION, std::ptr::null_mut(), 0, &mut length) };
    let mut descriptor = vec![0u64; (length as usize).div_ceil(8).max(1)];
    let at = descriptor.as_mut_ptr().cast();
    let (mut sid, mut defaulted) = (std::ptr::null_mut(), 0);
    // SAFETY: the buffer holds `length` bytes, aligned for a descriptor, and
    // the SID points inside it; `ours` holds a TOKEN_USER with its SID.
    unsafe {
        if GetKernelObjectSecurity(pipe, OWNER_SECURITY_INFORMATION, at, length, &mut length) == 0
            || GetSecurityDescriptorOwner(at, &mut sid, &mut defaulted) == 0
        {
            return Err(io::Error::last_os_error());
        }
        let user = (*(ours.as_ptr() as *const TOKEN_USER)).User.Sid;
        Ok(!sid.is_null() && EqualSid(sid, user) != 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// So many clients at one moment each find an instance, before the daemon
    /// did anything, and each is served; so is one that comes after a client
    /// that came and went.
    #[tokio::test]
    async fn a_burst_of_clients_waits_for_nobody() {
        tokio::task::LocalSet::new().run_until(burst()).await;
    }

    async fn burst() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let name = format!(r"\\.\pipe\podssh-test-{:032x}", rand::random::<u128>());
        let mut listener = Listener::first(&name, "test").map_err(|(_, why)| why).unwrap();
        let daemon = tokio::task::spawn_local(async move {
            let mut served = Vec::new();
            while let Ok(mut client) = listener.accept(&mut |_| {}).await {
                let _ = client.write_all(b"x").await;
                served.push(client);
            }
        });
        let open = || tokio::net::windows::named_pipe::ClientOptions::new().open(&name);
        // This test has one thread: the daemon does nothing between two opens.
        for clients in [1, WAITING, WAITING, WAITING] {
            let opened: Vec<_> = (0..clients).map(|n| open().unwrap_or_else(|e| panic!("client {n}: {e}"))).collect();
            for mut client in opened {
                let byte = tokio::time::timeout(Duration::from_secs(5), client.read_u8()).await;
                assert_eq!(byte.expect("each client is served").unwrap(), b'x');
            }
        }
        for _ in 0..20 {
            drop((0..WAITING).map_while(|_| open().ok()).collect::<Vec<_>>());
            let mut client = crate::pipe::unix::named_pipe(&name).await.unwrap();
            let byte = tokio::time::timeout(Duration::from_secs(5), client.read_u8()).await;
            assert_eq!((byte.unwrap().unwrap(), daemon.is_finished()), (b'x', false));
        }
    }

    /// A pipe of the mux is its user's by both signs, also for a client that
    /// may only read; the same process with a pipe that is owned by nobody
    /// known here is not.
    #[tokio::test]
    async fn a_pipe_is_judged_by_its_owner_too() {
        let name = format!(r"\\.\pipe\podssh-test-{:032x}", rand::random::<u128>());
        let mut owner = OwnerOnly::new().unwrap();
        let _server = owner.instance(&name, true).unwrap();
        let client = std::fs::OpenOptions::new().read(true).open(&name).unwrap();
        assert!(served_by_this_user(&client).unwrap());
        // A user of the test: LocalService (S-1-5-19), as its bytes are.
        let mut other = vec![0u64; 4];
        let sid: [u8; 12] = [1, 1, 0, 0, 0, 0, 0, 5, 19, 0, 0, 0];
        // SAFETY: a TOKEN_USER of 16 bytes and a SID of 12 behind it.
        unsafe {
            let at = other.as_mut_ptr().cast::<u8>().add(16);
            std::ptr::copy_nonoverlapping(sid.as_ptr(), at, sid.len());
            (*other.as_mut_ptr().cast::<TOKEN_USER>()).User.Sid = at.cast();
        }
        // An elevated test may make what the administrators own.
        let theirs = owned_by(client.as_raw_handle() as HANDLE, &other).unwrap();
        assert!(!theirs, "another user's pipe was taken for this one's");
    }
}
