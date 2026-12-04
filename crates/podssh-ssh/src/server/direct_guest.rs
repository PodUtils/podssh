//! direct-tcpip to a guest of this host (T-1085, GitHub #373): the host
//! `vsock/CID` of a client's `-J HOST vsock://CID:PORT`, or of OpenSSH's
//! `-W vsock/CID:PORT`, is the port of that guest's vsock. serve opens it
//! only where its user allows it (`--allow-vsock`), on Linux, which has
//! AF_VSOCK; the session, its pty and its forwards then run inside the
//! channel, as through any jump host. `podvm/BOX` is a box of podvm on
//! this host, reached by podvm's own socket (`podvm_link.rs`), with no flag:
//! that socket is the box's user's alone, as serve's own user is.
//!
//! Each other rule of a forward holds first (`--no-forwarding`, the port,
//! the key's `permitopen=`, which can name `vsock/CID`, and the bound of
//! forwards), and the audit log says each open and refusal, as for TCP.

use russh::server::{ChannelOpenHandle, Handle, Msg};
use russh::{Channel, ChannelOpenFailure};

use super::direct::{self, Slot, DIAL_LIMIT};
use crate::guest::Guest;

/// The guest that serve opens for a forward.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Open {
    /// The CID of a guest's vsock.
    Vsock(u32),
    /// The name of a box of podvm, whose link podvm names.
    #[cfg(unix)]
    Podvm(String),
}

/// What serve does with `host`: `None` for a host of the network, else the
/// guest to open, or the refusal of a guest's form.
pub(super) fn gate(allow_vsock: bool, host: &str) -> Option<Result<Open, ChannelOpenFailure>> {
    let guest = Guest::of_host(host)?;
    Some(match guest {
        Err(why) => Err(direct::connect_failed(&why)),
        #[cfg(unix)]
        Ok(Guest::Podvm(name)) => Ok(Open::Podvm(name)),
        // podvm's links are Unix sockets, which serve opens on Unix alone.
        #[cfg(not(unix))]
        Ok(Guest::Podvm(_)) => {
            Err(direct::connect_failed(&format!("{host}: podvm's link is a Unix socket, and this system has none")))
        }
        Ok(Guest::Vsock(_)) if !allow_vsock => Err(direct::prohibited(&format!(
            "{host}: this server opens no guest's vsock; its user allows it with --allow-vsock"
        ))),
        Ok(Guest::Vsock(_)) if !cfg!(target_os = "linux") => {
            Err(direct::connect_failed(&format!("{host}: AF_VSOCK is Linux's, and this system has none")))
        }
        Ok(Guest::Vsock(cid)) => Ok(Open::Vsock(cid)),
    })
}

/// Connect to `port` of the guest `cid` on a task of its own, then accept
/// the channel and carry it, or refuse it with the connect's error in
/// words. `slot` is held until the forward ends; `mark` says it in the
/// audit log, as [`direct::open`] does for TCP.
#[allow(clippy::too_many_arguments)]
pub(super) fn open(
    channel: Channel<Msg>,
    host: String,
    cid: u32,
    port: u16,
    reply: ChannelOpenHandle,
    slot: Slot,
    handle: Handle,
    mut mark: Option<super::audit::Forward>,
) {
    tokio::spawn(async move {
        let _slot = slot;
        match crate::vsock::connect(cid, u32::from(port), DIAL_LIMIT).await {
            Ok(stream) => carried(channel, stream, reply, handle, &mut mark).await,
            Err(e) => direct::refused(reply, &words(&host, port, &e), &mut mark).await,
        }
    });
}

#[cfg(target_os = "linux")]
async fn carried(
    channel: Channel<Msg>,
    stream: crate::vsock::Stream,
    reply: ChannelOpenHandle,
    handle: Handle,
    mark: &mut Option<super::audit::Forward>,
) {
    direct::accepted(channel, stream, reply, handle, mark).await;
}

/// No stream comes where the system has no vsock.
#[cfg(not(target_os = "linux"))]
async fn carried(
    _channel: Channel<Msg>,
    stream: crate::vsock::Stream,
    _reply: ChannelOpenHandle,
    _handle: Handle,
    _mark: &mut Option<super::audit::Forward>,
) {
    match stream {}
}

#[cfg(target_os = "linux")]
impl direct::Far for crate::vsock::Stream {
    type Read = crate::vsock::ReadHalf;
    type Write = crate::vsock::WriteHalf;
    fn halves(self) -> (crate::vsock::ReadHalf, crate::vsock::WriteHalf) {
        crate::vsock::Stream::halves(self)
    }
}

/// The words of a connect that failed: a reset or a refusal is a port of
/// the guest where nothing listens; each other error as the kernel said it.
fn words(host: &str, port: u16, e: &std::io::Error) -> String {
    let why = podssh_ws::text::said(e);
    match e.kind() {
        std::io::ErrorKind::ConnectionReset | std::io::ErrorKind::ConnectionRefused => {
            format!("{host}:{port}: nothing listens on port {port} of the guest ({why})")
        }
        _ => format!("{host}:{port}: could not connect to the guest's vsock: {why}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One table: each host and whether serve allows a guest's vsock, to
    /// what serve does (none for a host of the network; the CID; or the
    /// refusal's code and words).
    #[test]
    fn each_guest_host_is_opened_or_refused_by_one_table() {
        let linux = cfg!(target_os = "linux");
        // Whether serve allows a guest, the host asked, and what serve does:
        // nothing of a guest, the CID opened, or the code and words of a refusal.
        type Row<'a> = (bool, &'a str, Option<Result<Open, (u32, &'a str)>>);
        type Want = Result<Open, (u32, &'static str)>;
        let vsock = |cid: u32| -> Want {
            if linux {
                Ok(Open::Vsock(cid))
            } else {
                Err((2, "AF_VSOCK is Linux's"))
            }
        };
        // A box of podvm needs no flag: podvm's socket is its user's alone.
        #[cfg(unix)]
        let podvm: Want = Ok(Open::Podvm("dev".into()));
        #[cfg(not(unix))]
        let podvm: Want = Err((2, "podvm's link is a Unix socket"));
        #[rustfmt::skip]
        let table: &[Row] = &[
            (false, "example.org", None),
            (true, "10.0.0.3", None),
            (true, "vsock", None),
            (true, "vsock/3", Some(vsock(3))),
            (true, "vsock/1", Some(vsock(1))),
            (false, "vsock/3", Some(Err((1, "--allow-vsock")))),
            (true, "vsock/0", Some(Err((2, "hypervisor")))),
            (true, "vsock/x", Some(Err((2, "is not a CID")))),
            (true, "podvm/dev", Some(podvm.clone())),
            (false, "podvm/dev", Some(podvm)),
            (true, "podvm/a b", Some(Err((2, "is not the name of a box")))),
        ];
        for (allow, host, want) in table {
            let got = gate(*allow, host);
            match (got, want) {
                (None, None) => {}
                (Some(Ok(open)), Some(Ok(want))) => assert_eq!(open, *want, "{host}"),
                (Some(Err(refusal)), Some(Err((code, says)))) => {
                    assert_eq!(refusal.code(), *code, "{host}");
                    let why = refusal.description();
                    assert!(why.starts_with("podssh serve: ") && why.contains(says), "{host}: {why}");
                }
                (got, _) => panic!("{allow} {host}: {got:?}"),
            }
        }
    }

    /// A reset names the port where nothing listens; another error keeps
    /// the kernel's words.
    #[test]
    fn a_failed_connect_says_what_the_guest_answered() {
        let reset = std::io::Error::from(std::io::ErrorKind::ConnectionReset);
        let said = words("vsock/3", 2222, &reset);
        assert!(said.starts_with("vsock/3:2222: nothing listens on port 2222 of the guest"), "{said}");
        let other = std::io::Error::other("No such device");
        let said = words("vsock/3", 22, &other);
        assert_eq!(said, "vsock/3:22: could not connect to the guest's vsock: No such device");
    }
}
