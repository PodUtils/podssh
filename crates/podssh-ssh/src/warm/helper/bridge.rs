//! The SSH connection inside this process whose server side is the helper:
//! each stream of the helper is a channel of it, so that whoever takes a
//! channel of a warm connection takes one of these too.

use std::io;
use std::pin::Pin;
use std::sync::{Arc, Mutex, PoisonError};
use std::task::{ready, Context, Poll};

use russh::client::{self, ChannelOpenHandle};
use russh::keys::{Algorithm, PrivateKey, PublicKeyOrCertificate};
use russh::server::{self, Auth, Handle};
use russh::{Channel, ChannelId, ChannelMsg, ChannelOpenFailure};
use tokio::io::{AsyncRead, ReadBuf};
use tokio::sync::mpsc;

use super::wire::{kind, Stream, WINDOW};
use super::{no, Shared};
use crate::warm::listeners::Listeners;

/// The listeners of the helper: its number for each, and the port.
type Ports = Arc<Mutex<Vec<(u32, u32)>>>;

/// The near side: takes the channels of the listeners.
pub struct Near(Arc<Listeners>);

impl client::Handler for Near {
    type Error = russh::Error;

    // Both ends are this process.
    async fn check_server_key(&mut self, _: &PublicKeyOrCertificate) -> Result<bool, Self::Error> {
        Ok(true)
    }

    async fn server_channel_open_forwarded_tcpip(
        &mut self,
        channel: Channel<client::Msg>,
        address: &str,
        port: u32,
        from: &str,
        from_port: u32,
        reply: ChannelOpenHandle,
        _session: &mut client::Session,
    ) -> Result<(), Self::Error> {
        if let Some(reply) = self.0.arrived(channel, (address, port), (from, from_port), reply) {
            reply.reject(ChannelOpenFailure::AdministrativelyProhibited).await;
        }
        Ok(())
    }
}

/// The far side: opens the streams of the near one through the helper.
struct There {
    shared: Arc<Shared>,
}

impl server::Handler for There {
    type Error = russh::Error;

    async fn auth_none(&mut self, _user: &str) -> Result<Auth, Self::Error> {
        Ok(Auth::Accept)
    }

    fn window_on_read(&mut self, _channel: ChannelId) -> bool {
        true
    }

    async fn channel_open_direct_tcpip(
        &mut self,
        channel: Channel<server::Msg>,
        host: &str,
        port: u32,
        _from: &str,
        _from_port: u32,
        reply: server::ChannelOpenHandle,
        session: &mut server::Session,
    ) -> Result<(), Self::Error> {
        let (shared, handle, host) = (self.shared.clone(), session.handle(), host.to_string());
        tokio::spawn(async move {
            let number = shared.number();
            let stream = shared.mux.open(number);
            let mut data = port.to_be_bytes().to_vec();
            data.extend(host.as_bytes());
            let answer = shared.ask(kind::CONNECT, number, &data).await;
            let why = match answer {
                Some(frame) if frame.kind == kind::CONNECTED => {
                    reply.accept().await;
                    return pump(&shared, stream, channel, handle).await;
                }
                Some(frame) => no("the helper", &frame).text,
                None => "the helper ended".into(),
            };
            shared.mux.forget(number);
            let code = ChannelOpenFailure::ConnectFailed.code();
            reply.reject(ChannelOpenFailure::Other { code, reason: why }).await;
        });
        Ok(())
    }
}

/// Carry `stream` of the helper to and from `channel` of the far side.
async fn pump(shared: &Shared, stream: Stream, channel: Channel<server::Msg>, handle: Handle) {
    let id = channel.id();
    let (mut from_near, to_near) = channel.split();
    // Bounded by the channel's window, which opens as the helper takes it.
    let (queue, queued) = mpsc::unbounded_channel();
    let arriving = tokio::spawn(async move {
        while let Some(message) = from_near.wait().await {
            match message {
                ChannelMsg::Data { data } => drop(queue.send(Ok(data.to_vec()))),
                ChannelMsg::Eof => drop(queue.send(Ok(Vec::new()))),
                ChannelMsg::Close => break,
                _ => {}
            }
        }
        let _ = queue.send(Err(io::ErrorKind::ConnectionReset.into()));
    });
    let read = Taken { queued, piece: Vec::new(), at: 0, handle, id };
    shared.mux.carry(stream, read, to_near.make_writer()).await;
    let _ = to_near.close().await;
    arriving.abort();
}

/// The bytes of a channel, each of which opens its window as it is read.
struct Taken {
    /// An empty piece is the end of the input.
    queued: mpsc::UnboundedReceiver<io::Result<Vec<u8>>>,
    piece: Vec<u8>,
    at: usize,
    handle: Handle,
    id: ChannelId,
}

impl AsyncRead for Taken {
    fn poll_read(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        if self.at == self.piece.len() {
            match ready!(self.queued.poll_recv(cx)) {
                Some(Ok(piece)) if piece.is_empty() => return Poll::Ready(Ok(())),
                Some(Ok(piece)) => (self.piece, self.at) = (piece, 0),
                Some(Err(e)) => return Poll::Ready(Err(e)),
                None => return Poll::Ready(Err(io::ErrorKind::ConnectionReset.into())),
            }
        }
        let n = buf.remaining().min(self.piece.len() - self.at);
        let at = self.at;
        buf.put_slice(&self.piece[at..at + n]);
        self.at += n;
        let _ = self.handle.grant_window(self.id, n as u32);
        Poll::Ready(Ok(()))
    }
}

/// Tells the near side of a connection that came to a listener.
#[derive(Clone)]
pub struct Comes {
    shared: Arc<Shared>,
    handle: Handle,
    ports: Ports,
}

impl Comes {
    /// False where the wire takes no word any more.
    pub(super) fn came(&self, listener: u32, stream: Stream, from: (String, u32)) -> bool {
        let ports = self.ports.lock().unwrap_or_else(PoisonError::into_inner);
        let port = ports.iter().find(|(own, _)| *own == listener).map(|(_, port)| *port);
        drop(ports);
        let Some(port) = port else {
            self.shared.mux.forget(stream.number);
            return self.shared.mux.turns_away(stream.number);
        };
        let this = self.clone();
        tokio::spawn(async move {
            let number = stream.number;
            let opened = this.handle.channel_open_forwarded_tcpip("127.0.0.1", port, from.0, from.1).await;
            if let Ok(channel) = opened {
                return pump(&this.shared, stream, channel, this.handle.clone()).await;
            }
            this.shared.mux.forget(number);
            this.shared.mux.say(kind::CLOSE, number, &[]).await;
        });
        true
    }
}

/// The connection inside this process.
pub struct Inner {
    near: client::Handle<Near>,
    comes: Comes,
}

impl Inner {
    pub(super) async fn start(shared: Arc<Shared>, listeners: Arc<Listeners>) -> Result<Inner, russh::Error> {
        let (one, other) = tokio::io::duplex(1 << 20);
        let key = PrivateKey::random(&mut rand::rng(), Algorithm::Ed25519).map_err(|_| russh::Error::KexInit)?;
        let far = server::Config {
            keys: vec![key],
            inactivity_timeout: None,
            window_size: WINDOW as u32,
            maximum_packet_size: 32 * 1024,
            ..server::Config::default()
        };
        let near = client::Config {
            inactivity_timeout: None,
            window_size: WINDOW as u32,
            maximum_packet_size: 32 * 1024,
            ..client::Config::default()
        };
        let there = There { shared: shared.clone() };
        let serving = tokio::spawn(async move { server::run_stream(Arc::new(far), other, there).await });
        let mut near = client::connect_stream(Arc::new(near), one, Near(listeners)).await?;
        if !near.authenticate_none("podssh").await?.success() {
            return Err(russh::Error::NotAuthenticated);
        }
        let far = serving.await.map_err(|_| russh::Error::Disconnect)??;
        let comes = Comes { shared, handle: far.handle(), ports: Ports::default() };
        tokio::spawn(far);
        Ok(Inner { near, comes })
    }

    pub(super) fn handle(&self) -> &client::Handle<Near> {
        &self.near
    }

    pub(super) fn comes(&self) -> Comes {
        self.comes.clone()
    }

    fn ports(&self) -> std::sync::MutexGuard<'_, Vec<(u32, u32)>> {
        self.comes.ports.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The helper's listener `own` is on `port`.
    pub(super) fn listens(&self, own: u32, port: u32) {
        let mut ports = self.ports();
        ports.retain(|(number, _)| *number != own);
        ports.push((own, port));
    }

    pub(super) fn on(&self, port: u32) -> Option<u32> {
        self.ports().iter().find(|(_, on)| *on == port).map(|(own, _)| *own)
    }

    pub(super) fn forget(&self, own: u32) {
        self.ports().retain(|(number, _)| *number != own);
    }
}
