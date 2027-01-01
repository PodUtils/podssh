//! A `-R` that stands: its listener on the connection that serves now, and
//! on the next one after a break. A port that is not free is asked for again,
//! each second at first and then slower, until the tunnel is removed.

use std::sync::{Arc, Weak};
use std::time::Duration;

use podssh_ssh::remote_spec::{RemoteListen, RemoteTarget};
use podssh_ssh::russh::ChannelOpenFailure;
use podssh_ssh::warm::helper::Helper;
use podssh_ssh::warm::listeners::{At, Listener};
use podssh_ssh::warm::upstream::{Arrival, Kind, Refused, Sink};
use podssh_ssh::RemoteForward;
use podssh_ws::dial::{authority, dial, ProxyChoice};
use tokio::sync::watch;
use tokio::task::JoinHandle;

use super::carry::carry;
use super::held::Port;
use super::{side, Aim, Hub, Trouble, Tunnel, Word, FREE_LIMIT};
use crate::mux::engine::gate::LOCKED;
use crate::mux::engine::link::Conn;
use crate::mux::engine::pool::WarmConn;

/// How long the target of a connection may take.
const DIAL_LIMIT: Duration = Duration::from_secs(10);
/// How often a port that was just let go is asked for again at once.
const AT_ONCE: u32 = 3;

/// The wait before try `n` after a refusal: a second at first, up to 15 s.
pub(super) fn pace(n: u32) -> Duration {
    let slower = 1.5f64.powi(n.saturating_sub(10).min(20) as i32);
    Duration::from_secs_f64(slower.min(15.0))
}

pub(super) async fn stopped(stop: &mut watch::Receiver<bool>) {
    // With its tunnel gone it is stopped too.
    let _ = stop.wait_for(|stop| *stop).await;
}

/// Keep `tunnel` until it is stopped. It ends once the port is free, or the
/// machine cannot be asked: true only where it is sure that it is free.
pub(super) async fn keep(hub: Arc<Hub>, tunnel: Arc<Tunnel>, mut at: At) -> bool {
    let mut stop = tunnel.stop.subscribe();
    let mut link = hub.pool.link.watch();
    let mut marks = hub.marks.changed.subscribe();
    let mut leaving: Option<JoinHandle<bool>> = None;
    let mut tries = 0;
    // Somebody may have the port: a connection that did not say that it let it
    // go, or who had it at the last try.
    let mut unsure = false;
    loop {
        link.borrow_and_update();
        let conn = tokio::select! {
            conn = hub.pool.current(None, Arc::new(|_| {})) => conn,
            () = stopped(&mut stop) => break,
        };
        let conn = match conn {
            Ok(conn) => conn,
            Err(refused) => {
                let word = if refused.kind == Kind::Retry { Word::Waiting } else { Word::Refused };
                let locked = refused.code == LOCKED;
                tunnel.stands(word, Some(refused.into()), &hub.log);
                tokio::select! {
                    changed = link.changed() => if changed.is_err() { break },
                    () = hub.pool.gate.opens(), if locked => {}
                    () = stopped(&mut stop) => break,
                }
                continue;
            }
        };
        marks.borrow_and_update();
        let got = {
            let asking = ask(&hub, &tunnel, &conn, &at);
            tokio::pin!(asking);
            tokio::select! {
                got = &mut asking => got,
                () = stopped(&mut stop) => {
                    // The answer is on its way, and the port may be ours.
                    match tokio::time::timeout(FREE_LIMIT, asking).await {
                        Ok(Ok((listener, _))) => {
                            if listener.end().await {
                                return true;
                            }
                            unsure = true;
                        }
                        Ok(Err(trouble)) => unsure |= is_open(&trouble),
                        Err(_) => unsure = true,
                    }
                    break;
                }
            }
        };
        let trouble = match got {
            Ok((listener, helper)) => {
                tries = 0;
                // What it got now no connection before it has any more.
                (unsure, leaving) = (false, None);
                if let At::Port(_, port) = &mut at {
                    // One that the machine chose is asked for again by name.
                    *port = listener.port;
                    tunnel.live.send_modify(|live| live.port = listener.port);
                }
                tunnel.stands(Word::Up, None, &hub.log);
                let why = tokio::select! {
                    biased;
                    () = stopped(&mut stop) => {
                        if listener.end().await {
                            return true;
                        }
                        unsure = true;
                        break;
                    }
                    why = conn.closed() => Some(why),
                    () = hub.pool.link.moved(&conn) => None,
                    () = async { helper.as_ref().expect("it is there").closed().await }, if helper.is_some() => {
                        let text = "the helper on the machine ended, and is started again";
                        tunnel.stands(Word::Waiting, Some(Refused::new("internal", Kind::Retry, text).into()), &hub.log);
                        unsure = true;
                        continue;
                    }
                };
                let text = match why {
                    Some(why) => {
                        drop(listener);
                        unsure = true;
                        format!("the connection was lost: {why}")
                    }
                    None => {
                        // The old connection can live on with its streams;
                        // its listener is what goes.
                        leaving = Some(tokio::spawn(listener.end()));
                        "it moves to the new connection".to_string()
                    }
                };
                let lost = Refused::new("connection_lost", Kind::Retry, text);
                tunnel.stands(Word::Waiting, Some(lost.into()), &hub.log);
                if !left(&hub, &conn, &mut stop).await {
                    break;
                }
                continue;
            }
            Err(trouble) => trouble,
        };
        unsure |= is_open(&trouble);
        if trouble.code == "connection_lost" {
            // What it said of the loss before says more.
            if !tunnel.is_lost() {
                tunnel.stands(Word::Waiting, Some(trouble), &hub.log);
            }
            if !left(&hub, &conn, &mut stop).await {
                break;
            }
            continue;
        }
        let word = match trouble.held_by == Some("foreign") || trouble.kind == Kind::Refused {
            true => Word::Refused,
            false => Word::Waiting,
        };
        tunnel.stands(word, Some(trouble), &hub.log);
        tries += 1;
        tokio::select! {
            () = tokio::time::sleep(pace(tries)) => {}
            // The old connection ended or let the port go: at once.
            _ = marks.changed() => {}
            gone = async { leaving.as_mut().expect("it is there").await }, if leaving.is_some() => {
                leaving = None;
                unsure |= !matches!(gone, Ok(true));
            }
            () = hub.pool.link.moved(&conn) => {}
            () = stopped(&mut stop) => break,
        }
    }
    // Stopped while it was not up. A dead session of ours can still have the
    // port, and nobody asks for it any more after this.
    if let Some(leaving) = leaving {
        unsure |= !matches!(leaving.await, Ok(true));
    }
    let port = if let At::Port(_, port) = at { port } else { 0 };
    // Nobody waits for the answer of a client's.
    if port == 0 || !(unsure && !tunnel.is_lent() || hub.marks.left(port)) {
        return !unsure;
    }
    match tokio::time::timeout(DIAL_LIMIT, hub.pool.connected(None, Arc::new(|_| {}))).await {
        Ok(Ok(conn)) => side::look(&hub.marks, &conn, port).await == Port::Free,
        _ => false,
    }
}

/// Whether somebody may have the port after `trouble`.
fn is_open(trouble: &Trouble) -> bool {
    matches!(trouble.code, "connection_lost" | "port_held")
}

/// Until the link gives `conn` to nobody any more, which it does a moment
/// after the end of it; false once the tunnel is stopped.
async fn left(hub: &Hub, conn: &Arc<WarmConn>, stop: &mut watch::Receiver<bool>) -> bool {
    tokio::select! {
        () = hub.pool.link.moved(conn) => true,
        () = tokio::time::sleep(pace(0)) => true,
        () = stopped(stop) => false,
    }
}

/// A listener, and the helper that has it, where the server has it not.
type Got = (Listener, Option<Arc<Helper>>);

/// Ask `conn` for the listener; where the port is held, get it back from a
/// dead session of ours, or say who has it. Where the server forbids it, ask
/// the helper.
async fn ask(hub: &Arc<Hub>, tunnel: &Arc<Tunnel>, conn: &Arc<WarmConn>, at: &At) -> Result<Got, Trouble> {
    side::watch(hub, conn);
    let port = if let At::Port(_, port) = at { *port } else { 0 };
    if !tunnel.is_lent()
        && let Some(client) = hub.lent(at)
    {
        return Err(Refused::new("port_held", Kind::Retry, format!("{at} is held by {client}")).into());
    }
    let owner = tunnel.owner();
    let got = |listener: Listener, helper| {
        // One that the machine chose is known only now, and after a break the
        // dead session must be found by it.
        if port == 0 && listener.port > 0 {
            hub.marks.asks(conn.side.number, listener.port);
        }
        (listener, helper)
    };
    let (mut free, mut forbidden) = (0, false);
    loop {
        if port > 0 {
            hub.marks.asks(conn.side.number, port);
        }
        let place = Box::new(super::super::places::Listener {
            sent: hub.pool.sent.clone(),
            gate: hub.pool.gate.clone(),
            receipt: None,
        });
        let (owner, sink) = (owner.clone(), sink(tunnel, conn, hub));
        let refused = if forbidden {
            match conn.side.listen_by_helper(&hub.marks, at, owner, sink, place).await {
                Ok((listener, helper)) => return Ok(got(listener, Some(helper))),
                Err(refused) => refused,
            }
        } else {
            match conn.side.listen(at, owner, sink, place).await {
                Ok(listener) => return Ok(got(listener, None)),
                Err(refused) => refused,
            }
        };
        if refused.code == "forward_refused" && !forbidden && matches!(at, At::Port(..)) {
            forbidden = true;
            continue;
        }
        if refused.code != "port_held" || port == 0 || conn.side.listeners.holder(at).is_some() {
            return Err(refused.into());
        }
        let trouble = |held_by, held_name: Option<String>, text| Trouble {
            held_by,
            held_name,
            ..Refused::new("port_held", Kind::Retry, text).into()
        };
        return Err(match side::look(&hub.marks, conn, port).await {
            // Let go in this moment, by the old session or by us.
            Port::Free if free < AT_ONCE => {
                free += 1;
                continue;
            }
            // A server that forbids it and does not say so.
            Port::Free if !forbidden => {
                forbidden = true;
                continue;
            }
            Port::Free => refused.into(),
            Port::Held { ours: true, .. } => {
                let text = format!("port {port} is still held by our own session of a lost connection");
                trouble(Some("own_dead_session"), None, text)
            }
            Port::Held { .. } if hub.marks.lives(conn.side.number, port) => {
                let text =
                    format!("port {port} is still held by our connection before this one, which is not over yet");
                trouble(None, None, text)
            }
            Port::Held { name, .. } => {
                let who = name.as_deref().unwrap_or("another program there");
                trouble(Some("foreign"), name.clone(), format!("port {port} is held by {who}"))
            }
            Port::Unknown => refused.into(),
        });
    }
}

/// Where the connections of `tunnel` on `conn` go.
fn sink(tunnel: &Arc<Tunnel>, conn: &Arc<WarmConn>, hub: &Arc<Hub>) -> Sink {
    let (tunnel, conn, hub): (_, Weak<WarmConn>, _) = (tunnel.clone(), Arc::downgrade(conn), hub.clone());
    Arc::new(move |mut arrival: Arrival| {
        // A reply that drops refuses the channel.
        let Some(conn) = conn.upgrade() else { return };
        let (hub, tunnel) = (hub.clone(), tunnel.clone());
        tokio::spawn(async move {
            if let Err(refused) = hub.pool.gate.check_async().await {
                return tunnel.failed(refused.text);
            }
            if hub.pool.sent.is_shut() {
                return tunnel.failed(super::super::places::ending().text);
            }
            let work = conn.work();
            match tunnel.aim() {
                Aim::Give(sink) => {
                    arrival.work = Box::new(work);
                    sink(arrival);
                }
                Aim::Here(target) => {
                    let (tunnel, hub) = (tunnel.clone(), hub.clone());
                    tokio::spawn(async move {
                        let _work = work;
                        if let Err(why) = arrived(&tunnel, &hub, arrival, target).await {
                            tunnel.failed(why);
                        }
                    });
                }
                Aim::There(_) => {}
            }
        });
    })
}

/// Join a connection that came to the far port with its target here. Where
/// the target is down the channel is refused, so that the far side sees the
/// end at once.
async fn arrived(tunnel: &Arc<Tunnel>, hub: &Arc<Hub>, arrival: Arrival, target: RemoteTarget) -> Result<(), String> {
    let Arrival { channel, reply, .. } = arrival;
    match target {
        RemoteTarget::Tcp { host, port } => {
            let stream = match dial(&host, port, &ProxyChoice::FromEnvironment, DIAL_LIMIT).await {
                Ok(stream) => stream,
                Err(e) => {
                    reply.reject(ChannelOpenFailure::ConnectFailed).await;
                    let (at, said) = (authority(&host, port), podssh_ws::text::said(&e));
                    return Err(match said.contains(&at) {
                        true => said,
                        false => format!("nothing answers on {at}: {said}"),
                    });
                }
            };
            let _ = stream.set_nodelay(true);
            reply.accept().await;
            tunnel.worked();
            let _counted = tunnel.counted();
            let (read, write) = stream.into_split();
            carry(channel, read, write).await;
        }
        #[cfg(unix)]
        RemoteTarget::Socket(path) => {
            let dialing = tokio::time::timeout(DIAL_LIMIT, tokio::net::UnixStream::connect(&path)).await;
            let stream = match dialing.unwrap_or_else(|_| Err(std::io::ErrorKind::TimedOut.into())) {
                Ok(stream) => stream,
                Err(e) => {
                    reply.reject(ChannelOpenFailure::ConnectFailed).await;
                    return Err(format!("nothing answers on {path}: {}", podssh_ws::text::said(&e)));
                }
            };
            reply.accept().await;
            tunnel.worked();
            let _counted = tunnel.counted();
            let (read, write) = stream.into_split();
            carry(channel, read, write).await;
        }
        target => {
            reply.accept().await;
            let _counted = tunnel.counted();
            let listen = RemoteListen::Port { bind: None, port: 0 };
            podssh_ssh::remote::join(channel, RemoteForward { listen, target }, hub.log.clone()).await;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refused_port_is_asked_for_each_second_and_then_slower() {
        let waits: Vec<f64> = [1, 10, 11, 12, 17, 40, 4_000_000_000].map(|n| pace(n).as_secs_f64()).into();
        assert_eq!(waits, [1.0, 1.0, 1.5, 2.25, 15.0, 15.0, 15.0]);
    }
}
