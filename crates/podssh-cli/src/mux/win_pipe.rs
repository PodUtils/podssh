//! The named pipe of a mux on Windows (T-1082). Its security descriptor
//! has an access list with one entry, this user's: no other user may open
//! it, also where the default list of a pipe lets each user read. Its first
//! instance is made with `FILE_FLAG_FIRST_PIPE_INSTANCE`, so a pipe of that
//! name made before by another program refuses the bind, and no client of
//! a remote host is taken. Each end checks the other: the daemon closes a
//! client whose process runs as another user, as `podssh pipe` does
//! (`listen_win.rs`), and a client refuses a server of another user, so a
//! pipe that another user made first never gets a command.
//!
//! The name is `\\.\pipe\podssh-mux-USER-KEY`, or, for a mux of a home,
//! `\\.\pipe\podssh-muxhome-USER-HOME-KEY`, USER and HOME each a digest.

use std::io;
use std::os::windows::io::AsRawHandle;
use std::path::PathBuf;

use tokio::net::windows::named_pipe::{NamedPipeClient, NamedPipeServer, ServerOptions};
use windows_sys::Win32::Foundation::{GENERIC_ALL, HANDLE};
use windows_sys::Win32::Security::{
    AddAccessAllowedAce, GetLengthSid, InitializeAcl, InitializeSecurityDescriptor, SetSecurityDescriptorDacl,
    ACCESS_ALLOWED_ACE, ACL, ACL_REVISION, SECURITY_ATTRIBUTES, SECURITY_DESCRIPTOR, TOKEN_USER,
};
use windows_sys::Win32::System::Pipes::GetNamedPipeServerProcessId;
use windows_sys::Win32::System::Threading::GetCurrentProcess;

use super::local::{not_ours, Site};
use crate::exitmap::sysexits::EX_UNAVAILABLE;
use crate::pipe::listen_win::{pipe_pid, same_user, token_user};

/// The stream of a client.
pub(super) type ClientStream = NamedPipeClient;

/// `SECURITY_DESCRIPTOR_REVISION` of winnt.h.
const SD_REVISION: u32 = 1;

/// This process's user, and a security descriptor that lets that user
/// alone open the pipe. The descriptor points into the access list, which
/// lives as long as it.
struct OwnerOnly {
    /// This process's `TOKEN_USER`, in words for its alignment.
    ours: Vec<u64>,
    /// The access list, in words for its alignment.
    _acl: Vec<u64>,
    descriptor: Box<SECURITY_DESCRIPTOR>,
}

impl OwnerOnly {
    fn new() -> io::Result<OwnerOnly> {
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
            InitializeSecurityDescriptor(at, SD_REVISION) != 0 && SetSecurityDescriptorDacl(at, 1, acl_ptr, 0) != 0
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

    /// One instance of the pipe `name` with this descriptor.
    fn instance(&mut self, name: &str, first: bool) -> io::Result<NamedPipeServer> {
        let mut attributes = SECURITY_ATTRIBUTES {
            nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: (&mut *self.descriptor as *mut SECURITY_DESCRIPTOR).cast(),
            bInheritHandle: 0,
        };
        let mut options = ServerOptions::new();
        options.first_pipe_instance(first).reject_remote_clients(true);
        let raw = (&mut attributes as *mut SECURITY_ATTRIBUTES).cast();
        // SAFETY: `attributes` lives through the call, and its descriptor
        // through this value.
        unsafe { options.create_with_security_attributes_raw(name, raw) }
    }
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

/// The pipe of a daemon: the instance that waits for the next client.
pub(super) struct Listener {
    name: String,
    owner: OwnerOnly,
    next: Option<NamedPipeServer>,
}

impl Listener {
    /// The first instance of `name`, for the mux of `host`: the exit code and
    /// the line when a pipe of that name is there already, a mux that runs,
    /// or another program's pipe.
    pub(super) fn first(name: &str, host: &str) -> Result<Listener, (i32, String)> {
        let made = OwnerOnly::new().and_then(|mut owner| {
            let next = owner.instance(name, true)?;
            Ok(Listener { name: name.to_string(), owner, next: Some(next) })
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
    /// replaced, once that is known to run as this user.
    pub(super) fn beside(name: &str) -> io::Result<Listener> {
        let mut owner = owner()?;
        if let Some(pid) = other_server(name)? {
            if !same_user(owner.user(), pid)? {
                return Err(not_ours(name, &format!("process {pid}")));
            }
        }
        let next = match owner.instance(name, true) {
            Ok(first) => first,
            Err(_) => owner.instance(name, false)?,
        };
        Ok(Listener { name: name.to_string(), owner, next: Some(next) })
    }

    /// The next client of this user; another user's is closed, and `say`
    /// has the line.
    pub(super) async fn accept(&mut self, say: &mut (dyn FnMut(&str) + Send)) -> io::Result<NamedPipeServer> {
        loop {
            if self.next.is_none() {
                // The last one could not be made: try again.
                self.next = Some(self.owner.instance(&self.name, false)?);
            }
            // The instance stays while the wait goes on: a wait that is
            // given up loses no client.
            if let Some(waiting) = self.next.as_ref() {
                if let Err(e) = waiting.connect().await {
                    // A client that came and went leaves an instance that
                    // takes no other one.
                    self.next = self.owner.instance(&self.name, false).ok();
                    return Err(e);
                }
            }
            let Some(server) = self.next.take() else { continue };
            // The next instance at once: a client that comes meanwhile
            // finds it; one that cannot be made is made at the next accept.
            self.next = self.owner.instance(&self.name, false).ok();
            match pipe_pid(&server).and_then(|pid| same_user(self.owner.user(), pid)) {
                Ok(true) => return Ok(server),
                Ok(false) => say("closed a client of another user: this mux is for this user"),
                Err(e) => say(&format!("closed a client whose user is not known: {}", podssh_ws::text::said(&e))),
            }
        }
    }
}

/// The digest of this user in the names of its pipes.
pub(super) fn user_tag() -> io::Result<String> {
    Ok(owner()?.tag())
}

/// The process that serves the instance of `name` which waits longest.
fn other_server(name: &str) -> io::Result<Option<u32>> {
    let client = match tokio::net::windows::named_pipe::ClientOptions::new().open(name) {
        Ok(client) => client,
        Err(_) => return Ok(None),
    };
    let mut pid: u32 = 0;
    // SAFETY: the handle is the client's, open while it is borrowed.
    let read = unsafe { GetNamedPipeServerProcessId(client.as_raw_handle() as HANDLE, &mut pid) };
    Ok((read != 0).then_some(pid))
}

/// The pipe `name` as a client, once its server is known to run as this
/// user. A pipe whose instances are all busy is asked again for 5 s.
pub(super) async fn connect(name: &str) -> io::Result<NamedPipeClient> {
    let client = crate::pipe::unix::named_pipe(name).await?;
    // Read once the pipe is open: a task that waits here may move between
    // threads, and this value may not.
    let owner = owner()?;
    let mut pid: u32 = 0;
    // SAFETY: the handle is the client's, open while it is borrowed.
    if unsafe { GetNamedPipeServerProcessId(client.as_raw_handle() as HANDLE, &mut pid) } == 0 {
        return Err(io::Error::last_os_error());
    }
    if !same_user(owner.user(), pid)? {
        return Err(not_ours(name, &format!("process {pid}")));
    }
    Ok(client)
}
