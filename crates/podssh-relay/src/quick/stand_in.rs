//! A stand-in of the edge of Cloudflare's tunnels (feature `quick-standin`,
//! T-1075), for a test that runs a node as a process: the test's TLS server
//! takes the node's connection (the name `h2.cftunnel.com`, of the test's
//! CA, at `edge::TEST_EDGE_ENV`), and this is the edge's side of it: the
//! client of HTTP/2, the control stream whose registration it answers with
//! the bytes of the reference encoder (`tests/fixtures/quick`), and a
//! visitor's WebSocket. It reads what the node registered with, so that a
//! test checks the token's account and tunnel. It is not the edge: one
//! location, no GOAWAY, no push of configuration, no unregistration.

use std::time::Duration;

use bytes::Bytes;
use h2::client::SendRequest;
use h2::{RecvStream, SendStream};
use http::Request;
use podssh_ws::frame::{self, Role};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, DuplexStream};
use tokio::task::JoinHandle;

use super::capnp::{self, Message};
use super::h2_stream::send_all;
use super::headers;
use super::register::{REGISTER_CONNECTION, REGISTRATION_SERVER};
use super::rpc::{self, Incoming};

/// The edge's answers, as capnproto2 wrote them: the bootstrap's capability
/// (question 0), and the registration's details (question 1, `msp01`).
const RETURN_CAPABILITY: &[u8] = include_bytes!("../../tests/fixtures/quick/rpc-return-capability.bin");
const RETURN_DETAILS: &[u8] = include_bytes!("../../tests/fixtures/quick/rpc-return-details.bin");
/// A refusal of the registration; its byte at 0x68 says whether to try again.
const RETURN_REFUSED: &[u8] = include_bytes!("../../tests/fixtures/quick/rpc-return-refused.bin");
/// The node's questions that those answers name.
const BOOTSTRAP_QUESTION: u32 = 0;
const REGISTER_QUESTION: u32 = 1;
/// The location that the details name, which the node's line says.
pub const LOCATION: &str = "msp01";

/// What the node registered a connection with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Registered {
    pub account_tag: String,
    pub tunnel_id: [u8; 16],
    /// 0 or 1, and 2 or 3 in their place after a GOAWAY.
    pub conn_index: u8,
}

/// A connection of the node that the stand-in registered; dropping it
/// drops the connection, as a lost link of the edge does.
pub struct Connection {
    pub registered: Registered,
    edge: SendRequest<Bytes>,
    // Open while the connection is registered: its end is an unregistration.
    _control: (SendStream<Bytes>, RecvStream),
    driver: JoinHandle<()>,
}

impl Drop for Connection {
    fn drop(&mut self) {
        self.driver.abort();
    }
}

/// The edge's side of the node's connection `io`, once its TLS is done:
/// the control stream, and the registration answered, each step within
/// `limit`; or why the node did not register as the edge expects.
pub async fn register<IO>(io: IO, limit: Duration) -> Result<Connection, String>
where
    IO: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    answer(io, limit, RETURN_DETAILS).await
}

/// As [`register`], with a registration that the edge refuses for good.
pub async fn refuse<IO>(io: IO, limit: Duration) -> Result<Connection, String>
where
    IO: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let mut refused = RETURN_REFUSED.to_vec();
    refused[0x68] = 0;
    answer(io, limit, &refused).await
}

async fn answer<IO>(io: IO, limit: Duration, outcome: &[u8]) -> Result<Connection, String>
where
    IO: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let shaken = tokio::time::timeout(limit, h2::client::handshake(io)).await;
    let (edge, connection) = shaken.map_err(|_| "no HTTP/2 preface in time")?.map_err(|e| format!("HTTP/2: {e}"))?;
    let driver = tokio::spawn(async move {
        let _ = connection.await;
    });
    let mut edge = edge.ready().await.map_err(|e| format!("HTTP/2: {e}"))?;
    let control = request(headers::CONTROL_STREAM).body(()).map_err(|e| e.to_string())?;
    let (answer, mut to_node) = edge.send_request(control, false).map_err(|e| format!("the control stream: {e}"))?;
    let answer = tokio::time::timeout(limit, answer).await.map_err(|_| "no answer to the control stream in time")?;
    let mut from_node = answer.map_err(|e| format!("the control stream: {e}"))?.into_body();
    let mut inbox = Vec::new();
    let first = next_frame(&mut from_node, &mut inbox, limit).await?;
    let second = next_frame(&mut from_node, &mut inbox, limit).await?;
    let registered = registration(&first, &second)?;
    let answers = Bytes::from([RETURN_CAPABILITY, outcome].concat());
    to_node.send_data(answers, false).map_err(|e| format!("the control stream: {e}"))?;
    let finish = next_frame(&mut from_node, &mut inbox, limit).await?;
    let message = Message::read(&finish).map_err(|e| e.to_string())?;
    if !matches!(rpc::read(&message).map_err(|e| e.to_string())?, Incoming::Finish(REGISTER_QUESTION)) {
        return Err("the node did not finish the answer of its registration".into());
    }
    Ok(Connection { registered, edge, _control: (to_node, from_node), driver })
}

impl Connection {
    /// A visitor's WebSocket opened on the node, and the payload of the
    /// first frame that the node sends on it: a far end greets first.
    pub async fn first_frame(&self, limit: Duration) -> Result<Vec<u8>, String> {
        let mut edge = self.edge.clone().ready().await.map_err(|e| format!("HTTP/2: {e}"))?;
        let visitor = request(headers::WEBSOCKET).header("sec-websocket-key", "dGhlIHNhbXBsZSBub25jZQ==");
        let visitor = visitor.body(()).map_err(|e| e.to_string())?;
        let (answer, _to_node) = edge.send_request(visitor, false).map_err(|e| format!("a visitor: {e}"))?;
        let answer = tokio::time::timeout(limit, answer).await.map_err(|_| "no answer to the visitor in time")?;
        let answer = answer.map_err(|e| format!("a visitor: {e}"))?;
        if answer.status() != 200 {
            return Err(format!("the node answered the visitor with {}", answer.status()));
        }
        let mut from_node = answer.into_body();
        let mut got = Vec::new();
        loop {
            if let Some((frame, _)) = frame::decode(&got, Role::Server).map_err(|e| e.to_string())? {
                return Ok(frame.payload);
            }
            got.extend_from_slice(&chunk(&mut from_node, limit, "the visitor's stream").await?);
        }
    }

    /// A visitor's WebSocket opened on the node, as the bytes of its stream
    /// both ways (T-1113): what the visitor sends goes to the node as it
    /// came, and the node's frames come back as they are. A test's front for
    /// a tunnel's name, which answers the visitor's upgrade itself, so joins
    /// a client's WebSocket to the node, as the edge does. The pipe ends when
    /// either end of it, or the connection, ends.
    pub async fn visit(&self, limit: Duration) -> Result<DuplexStream, String> {
        let mut edge = self.edge.clone().ready().await.map_err(|e| format!("HTTP/2: {e}"))?;
        let visitor = request(headers::WEBSOCKET).header("sec-websocket-key", "dGhlIHNhbXBsZSBub25jZQ==");
        let visitor = visitor.body(()).map_err(|e| e.to_string())?;
        let (answer, mut to_node) = edge.send_request(visitor, false).map_err(|e| format!("a visitor: {e}"))?;
        let answer = tokio::time::timeout(limit, answer).await.map_err(|_| "no answer to the visitor in time")?;
        let answer = answer.map_err(|e| format!("a visitor: {e}"))?;
        if answer.status() != 200 {
            return Err(format!("the node answered the visitor with {}", answer.status()));
        }
        let mut from_node = answer.into_body();
        let (theirs, ours) = tokio::io::duplex(VISIT_PIPE);
        let (mut from_visitor, mut to_visitor) = tokio::io::split(ours);
        tokio::spawn(async move {
            while let Some(Ok(data)) = from_node.data().await {
                let _ = from_node.flow_control().release_capacity(data.len());
                if to_visitor.write_all(&data).await.is_err() {
                    break;
                }
            }
            let _ = to_visitor.shutdown().await;
        });
        tokio::spawn(async move {
            let mut buf = vec![0u8; VISIT_PIPE];
            loop {
                match from_visitor.read(&mut buf).await {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        if send_all(&mut to_node, &buf[..n]).await.is_err() {
                            return;
                        }
                    }
                }
            }
            let _ = to_node.send_data(Bytes::new(), true);
        });
        Ok(theirs)
    }
}

/// Each direction of the pipe of a visit.
const VISIT_PIPE: usize = 64 * 1024;

/// A request of the edge of the kind `kind`, as cloudflared's edge sends it.
fn request(kind: &str) -> http::request::Builder {
    Request::get("http://localhost:8080/").header(headers::UPGRADE, kind)
}

/// The next bytes of `from`, within `limit`, its window given back.
async fn chunk(from: &mut RecvStream, limit: Duration, what: &str) -> Result<Bytes, String> {
    let data = tokio::time::timeout(limit, from.data()).await.map_err(|_| format!("no bytes of {what} in time"))?;
    let data = data.ok_or_else(|| format!("the node ended {what}"))?.map_err(|e| format!("{what}: {e}"))?;
    let _ = from.flow_control().release_capacity(data.len());
    Ok(data)
}

/// The next frame of Cap'n Proto of the control stream.
async fn next_frame(from: &mut RecvStream, inbox: &mut Vec<u8>, limit: Duration) -> Result<Vec<u8>, String> {
    loop {
        if let Some(len) = capnp::frame_len(inbox).map_err(|e| e.to_string())? {
            if inbox.len() >= len {
                return Ok(inbox.drain(..len).collect());
            }
        }
        inbox.extend_from_slice(&chunk(from, limit, "the control stream").await?);
    }
}

/// The node's first two messages: the bootstrap, and its call of
/// `registerConnection` on it, with what it registers.
pub fn registration(bootstrap: &[u8], call: &[u8]) -> Result<Registered, String> {
    let message = Message::read(bootstrap).map_err(|e| e.to_string())?;
    if !matches!(rpc::read(&message).map_err(|e| e.to_string())?, Incoming::Bootstrap(BOOTSTRAP_QUESTION)) {
        return Err("the node's first message is not its bootstrap, question 0".into());
    }
    let message = Message::read(call).map_err(|e| e.to_string())?;
    let Incoming::Call(call) = rpc::read(&message).map_err(|e| e.to_string())? else {
        return Err("the node's second message is not a call".into());
    };
    let registers = call.interface == REGISTRATION_SERVER && call.method == REGISTER_CONNECTION;
    if !registers || call.question != REGISTER_QUESTION {
        return Err("the node's call is not registerConnection, question 1".into());
    }
    let params = call.params.ok_or("the registration has no parameters")?;
    let auth = params.get_struct(0).map_err(|e| e.to_string())?.ok_or("the registration names no account")?;
    let account_tag = auth.get_text(0).map_err(|e| e.to_string())?.unwrap_or_default().to_string();
    let id = params.get_data(1).map_err(|e| e.to_string())?.unwrap_or_default();
    let tunnel_id: [u8; 16] = id.try_into().map_err(|_| "the registration's tunnel id is not 16 bytes")?;
    Ok(Registered { account_tag, tunnel_id, conn_index: params.u8(0) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::quick::control::Control;
    use crate::quick::register::Connector;

    /// The node's own first bytes read back as what it registered; the
    /// fixture of the reference's call too; and the stand-in's answers read
    /// as a registration at `msp01` by the node's control stream.
    #[test]
    fn the_stand_in_reads_a_registration_and_its_answer_registers_the_node() {
        let connector = Connector {
            account_tag: "0123456789abcdef0123456789abcdef".into(),
            secret: zeroize::Zeroizing::new(vec![7; 32]),
            tunnel_id: [9; 16],
            client_id: [1; 16],
            version: "podssh test".into(),
            arch: "linux_amd64".into(),
        };
        let (mut control, sent) = Control::register(&connector.registration(1));
        let first = capnp::frame_len(&sent).unwrap().unwrap();
        let registered = registration(&sent[..first], &sent[first..]).unwrap();
        let want = Registered { account_tag: connector.account_tag.clone(), tunnel_id: [9; 16], conn_index: 1 };
        assert_eq!(registered, want);
        assert!(registration(&sent[first..], &sent[..first]).is_err(), "a call before the bootstrap");
        let bootstrap: &[u8] = include_bytes!("../../tests/fixtures/quick/rpc-bootstrap.bin");
        assert!(registration(bootstrap, RETURN_CAPABILITY).is_err(), "an answer is no call");
        let (events, out) = control.feed(&[RETURN_CAPABILITY, RETURN_DETAILS].concat()).unwrap();
        let shown = format!("{events:?}");
        assert!(shown.contains(LOCATION), "{shown}");
        let message = Message::read(&out).unwrap();
        assert!(matches!(rpc::read(&message).unwrap(), Incoming::Finish(REGISTER_QUESTION)));
    }
}
