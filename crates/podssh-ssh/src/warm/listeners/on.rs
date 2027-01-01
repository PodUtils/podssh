//! Global requests on a warm SSH connection.
use super::super::upstream::{hand_over, Place};
use super::{At, BoxFuture, Far, No};
use crate::Connection;
use russh::client::Msg;
use std::ops::Deref;
use tokio::sync::oneshot;

/// A connection of russh as the server that is asked.
pub struct On<C>(pub C);

impl<C> Far for On<C>
where
    C: Deref<Target = Connection> + Send + Sync + 'static,
{
    fn listen<'a>(&'a self, at: &'a At) -> BoxFuture<'a, Result<u32, No>> {
        Box::pin(async move {
            Ok(match at {
                At::Port(address, port) => self.0.tcpip_forward(address.as_str(), *port).await?,
                At::Path(path) => self.0.streamlocal_forward(path.as_str()).await.map(|()| 0)?,
            })
        })
    }

    fn listen_guarded<'a>(&'a self, at: &'a At, place: &'a mut dyn Place) -> BoxFuture<'a, Result<u32, No>> {
        Box::pin(async move {
            let send = self.0.reserve_global().await?;
            match at {
                At::Port(address, port) => {
                    let (tx, rx) = oneshot::channel();
                    let msg = Msg::TcpIpForward { address: address.clone(), port: *port, reply_channel: Some(tx) };
                    hand_over(place, || send(msg)).await.map_err(No::Because)?;
                    rx.await.map_err(|_| No::Lost)?.ok_or(No::Denied)
                }
                At::Path(path) => {
                    let (tx, rx) = oneshot::channel();
                    let msg = Msg::StreamLocalForward { socket_path: path.clone(), reply_channel: Some(tx) };
                    hand_over(place, || send(msg)).await.map_err(No::Because)?;
                    rx.await.map_err(|_| No::Lost)?.then_some(0).ok_or(No::Denied)
                }
            }
        })
    }

    fn cancel<'a>(&'a self, at: &'a At) -> BoxFuture<'a, Result<(), No>> {
        Box::pin(async move {
            match at {
                At::Port(address, port) => self.0.cancel_tcpip_forward(address.as_str(), *port).await?,
                At::Path(path) => self.0.cancel_streamlocal_forward(path.as_str()).await?,
            }
            Ok(())
        })
    }
}
