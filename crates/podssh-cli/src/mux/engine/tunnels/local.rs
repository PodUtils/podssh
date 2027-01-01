//! A `-L` or `-D` that stands: its listener here lives longer than each
//! connection, and each client goes over the one that serves when it comes.
//! A port of this host that another program has is asked for again, as a far
//! one is.

use std::sync::Arc;
use std::time::Duration;

use futures_util::stream::{FuturesUnordered, StreamExt};
use podssh_ssh::local::{self, Accepted, LocalForward, Target};
use podssh_ssh::russh::ChannelOpenFailure;
use podssh_ssh::socks;
use podssh_ssh::warm::upstream::{Kind, Refused, Upstream};
use podssh_ssh::Log;
use tokio::sync::Semaphore;

use super::carry::carry;
use super::remote::{pace, stopped};
use super::{Aim, Bind, Hub, Place, Tunnel, Word};
use crate::ssh::local_bind::{listeners, loopback_held};
use crate::ssh::local_spec::{Listen, LocalSpec};

/// How long a SOCKS client may take to say where it goes.
const SOCKS_LIMIT: Duration = Duration::from_secs(30);
/// The clients of one tunnel at once: what a stock `ssh -L` has files for. A
/// program that opens without end takes neither the memory nor the files of
/// each other tunnel here.
const CLIENTS: usize = 1024;

/// The listeners of a place here; the line of the failure.
pub(super) async fn bind(place: &Place, aim: &Aim, bind: Bind, log: &Arc<Log>) -> Result<LocalForward, String> {
    let (Place::Near(listen), Aim::There(target)) = (place, aim) else { return Err("not a place here".into()) };
    let flag = if *target == Target::Socks { "-D" } else { "-L" };
    let shown = match listen {
        Listen::Port { port, .. } => format!("{flag} {port}"),
        Listen::Path(path) => format!("{flag} {path}"),
    };
    // A tunnel that is up has each client of its port: with one loopback
    // address another program's, it waits until that one is free.
    if let Listen::Port { bind: near, port } = listen
        && *port > 0
        && matches!(near.as_deref(), None | Some("localhost"))
        && !(near.is_none() && bind.gateway_ports)
        && let Some(why) = loopback_held(*port)
    {
        return Err(format!("{shown}: {why}"));
    }
    let spec = LocalSpec { listen: listen.clone(), target: target.clone(), shown };
    let bound = listeners(&[spec], bind.gateway_ports, bind.unlink, log).await.map_err(|(_, line)| line)?;
    bound.into_iter().next().ok_or_else(|| "no listener was made".into())
}

/// Keep `tunnel` until it is stopped; `bound` where its caller bound it. True:
/// its listeners are closed then.
pub(super) async fn keep(hub: Arc<Hub>, tunnel: Arc<Tunnel>, mut bound: Option<LocalForward>) -> bool {
    let room = Arc::new(Semaphore::new(CLIENTS));
    let mut stop = tunnel.stop.subscribe();
    let mut tries = 0;
    loop {
        let made = match bound.take() {
            Some(bound) => Ok(bound),
            None => bind(&tunnel.place, &tunnel.aim(), hub.bind, &hub.log).await,
        };
        match made {
            Ok(forward) => {
                tries = 0;
                tunnel.stands(Word::Up, None, &hub.log);
                tokio::select! {
                    () = serve(&hub, &tunnel, &forward, &room) => {}
                    () = stopped(&mut stop) => return true,
                }
                let ended = Refused::new("internal", Kind::Retry, "its listener on this host failed");
                tunnel.stands(Word::Waiting, Some(ended.into()), &hub.log);
            }
            Err(line) => {
                let refused = Refused::new("port_held", Kind::Retry, line);
                tunnel.stands(Word::Refused, Some(refused.into()), &hub.log);
            }
        }
        tries += 1;
        tokio::select! {
            () = tokio::time::sleep(pace(tries)) => {}
            () = stopped(&mut stop) => return true,
        }
    }
}

type Listener = Arc<dyn local::Listen>;

/// Each connection of the listeners, until none is left; one that finds no
/// `room` is closed at once.
pub(super) async fn serve(hub: &Arc<Hub>, tunnel: &Arc<Tunnel>, forward: &LocalForward, room: &Arc<Semaphore>) {
    let mut full = false;
    let next = |listener: Listener| async move { (listener.accept().await, listener) };
    let mut accepting: FuturesUnordered<_> = forward.listeners.iter().cloned().map(next).collect();
    while let Some((accepted, listener)) = accepting.next().await {
        match accepted {
            Ok(conn) => {
                accepting.push(next(listener));
                let Ok(place) = room.clone().try_acquire_owned() else {
                    if !std::mem::replace(&mut full, true) {
                        let name = tunnel.name();
                        hub.log.info(&format!("mux: {name}: too many clients at once; a new one is closed"));
                    }
                    continue;
                };
                full = false;
                let serving = client(hub.clone(), tunnel.clone(), conn);
                tokio::spawn(async move {
                    serving.await;
                    drop(place);
                });
            }
            Err(e) => {
                hub.log.info(&format!("mux: {}: a listener failed: {}", tunnel.name(), podssh_ws::text::said(&e)))
            }
        }
    }
}

/// One client of the listener, carried to the machine.
async fn client(hub: Arc<Hub>, tunnel: Arc<Tunnel>, conn: Accepted) {
    let Accepted { mut read, mut write, from } = conn;
    let Aim::There(target) = tunnel.aim() else { return };
    let (target, version) = match target {
        Target::Socks => {
            let asked = tokio::time::timeout(SOCKS_LIMIT, socks::read_request(&mut read, &mut write)).await;
            let Ok(Ok(request)) = asked else { return };
            (Target::Tcp { host: request.host, port: request.port }, Some(request.version))
        }
        target => (target, None),
    };
    let from = from.map_or(("127.0.0.1".to_string(), 0), |a| (a.ip().to_string(), u32::from(a.port())));
    let opened = match target {
        Target::Tcp { host, port } => hub.pool.direct((host, u32::from(port)), from).await,
        Target::Socket(path) => hub.pool.direct_path(path).await,
        Target::Socks => return,
    };
    match (async { opened?.take_checked().await }).await {
        Ok((channel, place)) => {
            if let Some(version) = version
                && socks::answer(&mut write, version, Ok(())).await.is_err()
            {
                return drop(channel.close().await);
            }
            tunnel.worked();
            let _counted = tunnel.counted();
            carry(channel, read, write).await;
            drop(place);
        }
        Err(refused) => {
            if let Some(version) = version {
                let why = match refused.open {
                    Some(ChannelOpenFailure::AdministrativelyProhibited) => socks::Refusal::NotAllowed,
                    Some(ChannelOpenFailure::ConnectFailed) => socks::Refusal::Refused,
                    _ => socks::Refusal::General,
                };
                let _ = socks::answer(&mut write, version, Err(why)).await;
            }
            tunnel.failed(refused.text);
        }
    }
}
