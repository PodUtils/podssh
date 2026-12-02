//! A guest of a jump host as a target (T-1085, GitHub #373): a virtual
//! machine with no network, which the jump host reaches by its vsock.
//! `vsock://CID[:PORT]` and `podvm://BOX[:PORT]` on the command line; in a
//! hop and on the wire of `direct-tcpip`, the host `vsock/CID` or
//! `podvm/BOX`, systemd's spelling (`systemd-ssh-proxy`), which no DNS name
//! and no IP address can be: a jump host that knows no guest refuses it as
//! a name it cannot resolve, and never dials another host by mistake.
//!
//! The client and `podssh serve` read the same grammar here, so that what
//! one sends the other reads.

/// The scheme of a guest reached by its vsock.
pub const VSOCK_SCHEME: &str = "vsock://";
/// The scheme of a box of podvm on the jump host.
pub const PODVM_SCHEME: &str = "podvm://";

/// The host of a guest in a hop and on the wire.
const VSOCK_HOST: &str = "vsock/";
const PODVM_HOST: &str = "podvm/";

/// The CID that names the hypervisor, reserved: no guest has it.
pub const CID_HYPERVISOR: u32 = 0;
/// `VMADDR_CID_ANY`: a wildcard of a bind, never a peer.
pub const CID_ANY: u32 = u32::MAX;

/// The longest name of a box: the length of a label of DNS, which is more
/// than podvm's own names need.
const MOST_BOX: usize = 63;

/// A guest of the jump host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Guest {
    /// A virtual machine by its context id (CID).
    Vsock(u32),
    /// A box of podvm by its name.
    Podvm(String),
}

impl Guest {
    /// The host of this guest in a hop and on the wire: `vsock/CID`,
    /// `podvm/BOX`.
    pub fn host(&self) -> String {
        match self {
            Guest::Vsock(cid) => format!("{VSOCK_HOST}{cid}"),
            Guest::Podvm(name) => format!("{PODVM_HOST}{name}"),
        }
    }

    /// The guest that `host` names; `None` for any other host, and `Err`
    /// for a guest's form whose CID or name is wrong.
    pub fn of_host(host: &str) -> Option<Result<Guest, String>> {
        if let Some(cid) = host.strip_prefix(VSOCK_HOST) {
            return Some(cid_of(cid).map(Guest::Vsock).map_err(|why| format!("{host}: {why}")));
        }
        let name = host.strip_prefix(PODVM_HOST)?;
        Some(box_rule(name).map(|()| Guest::Podvm(name.to_string())).map_err(|why| format!("{host}: {why}")))
    }

    /// The URL of this guest, as the command line takes it.
    pub fn url(&self) -> String {
        match self {
            Guest::Vsock(cid) => format!("{VSOCK_SCHEME}{cid}"),
            Guest::Podvm(name) => format!("{PODVM_SCHEME}{name}"),
        }
    }
}

/// Whether `host` is a guest's form at all, right or wrong.
pub fn is_guest(host: &str) -> bool {
    host.starts_with(VSOCK_HOST) || host.starts_with(PODVM_HOST)
}

/// A target of the command line, read: its user, its guest and its port.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub user: Option<String>,
    pub guest: Guest,
    /// `None` takes the port of SSH, 22, where systemd's sshd listens on
    /// a guest's vsock.
    pub port: Option<u16>,
}

/// `vsock://[USER@]CID[:PORT][/]` and `podvm://[USER@]BOX[:PORT][/]`;
/// `None` for any other text. A user before the scheme is no guest here:
/// the command line refuses it with the form that is meant (T-828).
pub fn of_url(text: &str) -> Option<Result<Target, String>> {
    let (vsock, rest) = match text.strip_prefix(VSOCK_SCHEME) {
        Some(rest) => (true, rest),
        None => (false, text.strip_prefix(PODVM_SCHEME)?),
    };
    Some(target(text, vsock, rest))
}

fn target(text: &str, vsock: bool, rest: &str) -> Result<Target, String> {
    let rest = rest.strip_suffix('/').unwrap_or(rest);
    let (user, rest) = match rest.rsplit_once('@') {
        Some(("", _)) => return Err(format!("{text:?}: empty user name")),
        Some((user, rest)) => (Some(user.to_string()), rest),
        None => (None, rest),
    };
    let (name, port) = match rest.split_once(':') {
        Some((name, port)) => (name, Some(port_of(port).map_err(|why| format!("{text:?}: {why}"))?)),
        None => (rest, None),
    };
    let guest = if vsock {
        Guest::Vsock(cid_of(name).map_err(|why| format!("{text:?}: {why}"))?)
    } else {
        box_rule(name).map_err(|why| format!("{text:?}: {why}"))?;
        Guest::Podvm(name.to_string())
    };
    Ok(Target { user, guest, port })
}

/// A CID in decimal: digits alone, no sign, and neither the hypervisor's
/// nor the wildcard.
pub fn cid_of(text: &str) -> Result<u32, String> {
    if text.is_empty() {
        return Err("no CID: a guest's vsock is vsock://CID, as vsock://3".into());
    }
    if !text.bytes().all(|b| b.is_ascii_digit()) || text.len() > 10 {
        return Err(format!("{text:?} is not a CID: a CID is a number from 1 to {}", CID_ANY - 1));
    }
    match text.parse::<u32>() {
        Ok(CID_HYPERVISOR) => Err("CID 0 is the hypervisor's, which no guest has".into()),
        Ok(CID_ANY) => Err(format!("CID {CID_ANY} is the wildcard of a bind, which names no guest")),
        Ok(cid) => Ok(cid),
        Err(_) => Err(format!("{text:?} is not a CID: a CID is a number from 1 to {}", CID_ANY - 1)),
    }
}

/// A port of a guest: 1 to 65535, as each port of an SSH channel is.
fn port_of(text: &str) -> Result<u16, String> {
    match text.parse::<u16>() {
        Ok(port) if port != 0 && text.bytes().all(|b| b.is_ascii_digit()) => Ok(port),
        _ => Err(format!("{text:?} is not a port: a guest's port is a number from 1 to 65535")),
    }
}

/// The name of a box: a letter or a digit first, then letters, digits,
/// `-`, `_` and `.`, at most [`MOST_BOX`] bytes. No `/`, no `:` and no
/// blank, so that the name never reads as a path or a port.
pub fn box_rule(name: &str) -> Result<(), String> {
    let first = name.bytes().next();
    let fits = first.is_some_and(|b| b.is_ascii_alphanumeric())
        && name.len() <= MOST_BOX
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'));
    if fits {
        Ok(())
    } else if name.is_empty() {
        Err("no box: a box of podvm is podvm://BOX".into())
    } else {
        Err(format!(
            "{name:?} is not the name of a box: a letter or a digit first, then letters, digits, '-', '_' and '.', \
             at most {MOST_BOX}"
        ))
    }
}

#[cfg(test)]
#[path = "guest_tests.rs"]
mod tests;
