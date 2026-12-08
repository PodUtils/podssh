//! `--stun ADDR:PORT` and `--iroh-qad ADDR:PORT` of `podssh relay serve`
//! (T-1133): STUN on UDP for the nodes of DERP (its `STUNPort`, 3478), and
//! iroh's QUIC address discovery on UDP (7842), each a socket that its owner
//! asks for (rule 2, exception 1). STUN's socket is bound with the listener,
//! before the role gives up its capabilities; QUIC address discovery is
//! iroh-relay's own server, which binds its socket in the runtime, with the
//! role's certificate of each handshake. The routes are
//! `podssh_relay::serve::stun`'s and `qad`'s.

use std::net::{SocketAddr, UdpSocket};

use crate::exitmap::sysexits::EX_UNAVAILABLE;
use crate::relay_settings::Refusal;

/// The roads of UDP that the flags ask for.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(super) struct Asked {
    pub stun: Option<SocketAddr>,
    pub qad: Option<SocketAddr>,
}

/// The addresses of `--stun` and `--iroh-qad`, each `ADDR:PORT` as
/// `--listen` reads it (64 for another word); QUIC address discovery in a
/// build with no iroh road is refused with 70.
pub(super) fn asked(stun: Option<&str>, qad: Option<&str>) -> Result<Asked, Refusal> {
    let read = |flag: &str, text: &str| -> Result<SocketAddr, Refusal> {
        let listen = super::args::listen_of(text)
            .map_err(|r| Refusal { message: r.message.replacen("--listen", flag, 1), ..r })?;
        listen.parse().map_err(|_| Refusal::usage(format!("{flag} {text:?}: not ADDR:PORT")))
    };
    let stun = stun.map(|text| read("--stun", text)).transpose()?;
    let qad = qad.map(|text| read("--iroh-qad", text)).transpose()?;
    if qad.is_some() && !cfg!(feature = "iroh") {
        return Err(Refusal {
            message: crate::ssh::iroh::not_built("--iroh-qad"),
            code: crate::exit_codes::EXIT_NOT_IMPLEMENTED,
        });
    }
    Ok(Asked { stun, qad })
}

/// STUN's socket, bound now: a port that is taken is 69, as the listener's.
pub(super) fn bind_stun(at: SocketAddr) -> Result<UdpSocket, Refusal> {
    UdpSocket::bind(at).map_err(|e| Refusal {
        message: format!("--stun {at}: cannot bind UDP: {}", podssh_ws::text::said(&e)),
        code: EX_UNAVAILABLE,
    })
}

/// STUN served on `socket`, in the runtime; its port for the documents.
pub(super) fn spawn_stun(socket: UdpSocket) -> Result<String, String> {
    let at = socket.local_addr().map_err(|e| podssh_ws::text::said(&e))?;
    podssh_relay::serve::stun::spawn(socket)?;
    let _ = podssh_relay::serve::spec_doc::UDP_PORTS.stun.set(at.port());
    Ok(format!("STUN on UDP {at}"))
}

/// QUIC address discovery at `at`, in the runtime, with `resolver`'s
/// certificate of each handshake; the line that says where.
#[cfg(feature = "iroh")]
pub(super) async fn spawn_qad(
    at: SocketAddr,
    resolver: std::sync::Arc<dyn rustls::server::ResolvesServerCert>,
) -> Result<String, String> {
    let bound = podssh_relay::serve::qad::spawn(at, resolver).await?;
    let _ = podssh_relay::serve::spec_doc::UDP_PORTS.qad.set(bound.port());
    Ok(format!("iroh's QUIC address discovery on UDP {bound}"))
}

/// No iroh road in this build: `asked` refused the flag already.
#[cfg(not(feature = "iroh"))]
pub(super) async fn spawn_qad(
    at: SocketAddr,
    _: std::sync::Arc<dyn rustls::server::ResolvesServerCert>,
) -> Result<String, String> {
    Err(format!("--iroh-qad {at}: this build has no iroh road"))
}

/// The words of the first line, after a comma: each road asked for.
pub(super) fn shown(asked: &Asked) -> String {
    let mut words = String::new();
    if let Some(at) = asked.stun {
        words.push_str(&format!(", STUN on UDP {at}"));
    }
    if let Some(at) = asked.qad {
        words.push_str(&format!(", iroh's QUIC address discovery on UDP {at}"));
    }
    words
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each flag reads ADDR:PORT as `--listen` does, and names itself in a
    /// refusal.
    #[test]
    fn each_road_of_udp_reads_an_address_and_a_port() {
        let asked = asked(Some("0.0.0.0:3478"), None).unwrap();
        assert_eq!(asked.stun, Some("0.0.0.0:3478".parse().unwrap()));
        assert_eq!(asked.qad, None);
        for bad in ["3478", "stun.example:3478", ""] {
            let refused = super::asked(Some(bad), None).unwrap_err();
            assert_eq!(refused.code, crate::exit_codes::EXIT_USAGE, "{bad}");
            assert!(refused.message.starts_with("--stun "), "{}", refused.message);
        }
        #[cfg(feature = "iroh")]
        assert_eq!(super::asked(None, Some("[::]:7842")).unwrap().qad, Some("[::]:7842".parse().unwrap()));
        #[cfg(not(feature = "iroh"))]
        assert_eq!(super::asked(None, Some("[::]:7842")).unwrap_err().code, crate::exit_codes::EXIT_NOT_IMPLEMENTED);
    }
}
