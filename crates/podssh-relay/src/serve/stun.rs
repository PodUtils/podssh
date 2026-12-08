//! STUN on UDP (T-1133): the Binding of RFC 8489 that a Tailscale node asks
//! of a DERP server's `STUNPort` (3478) to learn its own address and port as
//! the server sees them. `podssh relay serve --stun ADDR:PORT` binds the
//! socket, a second one that its owner asks for (rule 2, exception 1); each
//! Binding request gets a success that names its source in
//! XOR-MAPPED-ADDRESS, and each other datagram gets nothing, so that the
//! socket answers no stranger with more bytes than it got. The codec is
//! `pod-turn`'s. No state is kept between datagrams.

use std::net::{SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};

use pod_turn::stun;

/// The largest datagram read: a Binding request is 20 bytes and a few
/// attributes, and the rest of a larger datagram is no request.
const DATAGRAM: usize = 1500;

/// Whether the responder runs, which `/health` says as `roads.stun`.
static SERVING: AtomicBool = AtomicBool::new(false);

/// Whether STUN is served.
pub fn serving() -> bool {
    SERVING.load(Ordering::SeqCst)
}

/// The answer to the datagram `bytes` from `from`: a Binding success that
/// names `from` (an IPv4 client of a socket of both families by its IPv4
/// address), or none for anything that is not a Binding request.
pub fn answer(bytes: &[u8], from: SocketAddr) -> Option<Vec<u8>> {
    let message = stun::decode(bytes).ok()?;
    if message.kind != stun::BINDING_REQUEST {
        return None;
    }
    let from = SocketAddr::new(from.ip().to_canonical(), from.port());
    Some(stun::binding_success(&message.id, from))
}

/// Answer each Binding request on `socket`, a socket that the caller bound,
/// until the process ends; it must be made in a runtime. `Err` when the
/// socket cannot be given to the runtime.
pub fn spawn(socket: UdpSocket) -> Result<(), String> {
    socket.set_nonblocking(true).map_err(|e| format!("STUN's socket: {}", podssh_ws::text::said(&e)))?;
    let socket =
        tokio::net::UdpSocket::from_std(socket).map_err(|e| format!("STUN's socket: {}", podssh_ws::text::said(&e)))?;
    SERVING.store(true, Ordering::SeqCst);
    tokio::spawn(async move {
        let mut buffer = vec![0u8; DATAGRAM];
        loop {
            // An error of one datagram (an ICMP of an earlier answer) ends
            // nothing: the next is read.
            let Ok((n, from)) = socket.recv_from(&mut buffer).await else { continue };
            if let Some(reply) = answer(&buffer[..n], from) {
                let _ = socket.send_to(&reply, from).await;
            }
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A Binding request gets its source back, IPv4 by its IPv4 address and
    /// IPv6 as it is, in the transaction of the request; anything else none.
    #[test]
    fn a_binding_request_gets_its_source_and_nothing_else_gets_an_answer() {
        let id = [7u8; 12];
        let table: [(&str, &str); 3] = [
            ("192.0.2.1:4242", "192.0.2.1:4242"),
            ("[::ffff:192.0.2.9]:9", "192.0.2.9:9"),
            ("[2001:db8::1]:3478", "[2001:db8::1]:3478"),
        ];
        for (from, mapped) in table {
            let reply = answer(&stun::binding_request(&id), from.parse().unwrap()).expect(from);
            let read = stun::decode(&reply).unwrap();
            assert_eq!((read.kind, read.id), (stun::BINDING_SUCCESS, id), "{from}");
            assert_eq!(read.mapped().unwrap().unwrap(), mapped.parse::<SocketAddr>().unwrap(), "{from}");
        }
        let from: SocketAddr = "192.0.2.1:1".parse().unwrap();
        let success = stun::binding_success(&id, from);
        for other in [&b""[..], b"GET / HTTP/1.1\r\n\r\n", &[0u8; 20], &success] {
            assert_eq!(answer(other, from), None, "{other:?}");
        }
    }

    /// The responder answers on its socket, over the loopback.
    #[tokio::test]
    async fn the_responder_answers_on_its_socket() {
        let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
        let at = socket.local_addr().unwrap();
        spawn(socket).unwrap();
        assert!(serving());
        let client = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let id = [9u8; 12];
        client.send_to(&stun::binding_request(&id), at).await.unwrap();
        let mut buffer = [0u8; 256];
        let wait = std::time::Duration::from_secs(5);
        let (n, _) = tokio::time::timeout(wait, client.recv_from(&mut buffer)).await.unwrap().unwrap();
        let read = stun::decode(&buffer[..n]).unwrap();
        assert_eq!(read.mapped().unwrap().unwrap(), client.local_addr().unwrap());
    }
}
