//! The helper itself, where the machine has podssh: `podssh mux helper` on
//! the stdin and stdout of a session. It listens and connects on loopback
//! alone, and ends with its session. `program.py` is the same for a machine
//! with python3 and no podssh.

use std::collections::HashMap;
use std::io;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

use super::wire::{kind, number, take, Mux, VERSION};

const CONNECT_LIMIT: Duration = Duration::from_secs(20);

/// What `podssh mux helper probe` prints: the mux asks for it first, as an
/// older podssh has no helper.
pub fn probe() -> String {
    format!("podssh-helper {VERSION}")
}

/// The pid, the start and the boot of this process, which name it for ever;
/// `-` where the system does not tell.
fn mark() -> String {
    let read = || {
        let stat = std::fs::read_to_string("/proc/self/stat").ok()?;
        let start = stat.rsplit_once(") ")?.1.split(' ').nth(19)?.to_string();
        let boot = std::fs::read_to_string("/proc/sys/kernel/random/boot_id").ok()?;
        Some(format!("{}:{start}:{}", std::process::id(), boot.trim()))
    };
    read().unwrap_or_else(|| "-".into())
}

/// Serve one mux on `input` and `output` until `input` ends.
pub async fn serve<R, W>(mut input: R, mut output: W)
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin + Send + 'static,
{
    let (out, mut outs) = mpsc::channel::<Vec<u8>>(64);
    let writing = tokio::spawn(async move {
        while let Some(bytes) = outs.recv().await {
            if output.write_all(&bytes).await.is_err() || output.flush().await.is_err() {
                return;
            }
        }
    });
    let mux = Mux::new(out);
    mux.say(kind::HELLO, 0, format!("{VERSION} {} podssh", mark()).as_bytes()).await;
    let mut listeners: HashMap<u32, JoinHandle<()>> = HashMap::new();
    let count = Arc::new(std::sync::atomic::AtomicU32::new(1));
    let mut buf = Vec::new();
    loop {
        let frame = match take(&mut buf) {
            Ok(Some(frame)) => frame,
            Ok(None) => {
                buf.reserve(64 * 1024);
                match input.read_buf(&mut buf).await {
                    Ok(0) | Err(_) => break,
                    Ok(_) => continue,
                }
            }
            Err(_) => break,
        };
        if writing.is_finished() {
            break;
        }
        match (frame.kind, number(&frame.data)) {
            (kind::LISTEN, Some((port, _))) => match bind(port).await {
                Ok((listener, port)) => {
                    mux.say(kind::LISTENS, frame.number, &port.to_be_bytes()).await;
                    let accepting = accept(mux.clone(), frame.number, listener, count.clone());
                    listeners.insert(frame.number, tokio::spawn(accepting));
                }
                Err(e) => refuse(&mux, frame.number, &e).await,
            },
            (kind::UNLISTEN, _) => {
                if let Some(task) = listeners.remove(&frame.number) {
                    // The port is free once the task is gone.
                    task.abort();
                    let _ = task.await;
                }
                mux.say(kind::UNLISTENED, frame.number, &[]).await;
            }
            (kind::CONNECT, Some((port, host))) => {
                let host = String::from_utf8_lossy(host).into_owned();
                tokio::spawn(connect(mux.clone(), frame.number, host, port));
            }
            _ => {
                if !mux.arrives(frame) {
                    break;
                }
            }
        }
    }
    listeners.into_values().for_each(|task| task.abort());
    mux.end();
}

async fn bind(port: u32) -> io::Result<(TcpListener, u32)> {
    let port = u16::try_from(port).map_err(|_| io::Error::other("no TCP port"))?;
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port)).await?;
    let port = listener.local_addr()?.port();
    Ok((listener, port.into()))
}

async fn accept(mux: Arc<Mux>, listener: u32, server: TcpListener, count: Arc<std::sync::atomic::AtomicU32>) {
    loop {
        let Ok((stream, from)) = server.accept().await else {
            // No room for one more descriptor passes.
            tokio::time::sleep(Duration::from_millis(50)).await;
            continue;
        };
        let number = count.fetch_add(2, std::sync::atomic::Ordering::Relaxed);
        let mux = mux.clone();
        let own = mux.open(number);
        let mut data = listener.to_be_bytes().to_vec();
        data.extend(u32::from(from.port()).to_be_bytes());
        data.extend(from.ip().to_string().into_bytes());
        mux.say(kind::CAME, number, &data).await;
        tokio::spawn(async move { local(&mux, own, stream).await });
    }
}

async fn local(mux: &Mux, own: super::wire::Stream, stream: TcpStream) {
    let _ = stream.set_nodelay(true);
    let (read, write) = stream.into_split();
    mux.carry(own, read, write).await;
}

/// The addresses of this machine alone that `host` means: a name is asked of
/// no resolver, which could lead elsewhere (`127.example.org`).
fn loopback(host: &str) -> Vec<IpAddr> {
    match host {
        "localhost" => vec![Ipv4Addr::LOCALHOST.into(), Ipv6Addr::LOCALHOST.into()],
        host => host.parse::<IpAddr>().ok().filter(IpAddr::is_loopback).into_iter().collect(),
    }
}

async fn connect(mux: Arc<Mux>, number: u32, host: String, port: u32) {
    let own = mux.open(number);
    let dialing = async {
        let port = u16::try_from(port).map_err(|_| io::Error::other("no TCP port"))?;
        let addresses: Vec<SocketAddr> = loopback(&host).into_iter().map(|ip| (ip, port).into()).collect();
        if addresses.is_empty() {
            return Err(io::Error::new(io::ErrorKind::PermissionDenied, "the helper connects to this machine only"));
        }
        TcpStream::connect(addresses.as_slice()).await
    };
    match tokio::time::timeout(CONNECT_LIMIT, dialing).await.unwrap_or_else(|_| Err(io::ErrorKind::TimedOut.into())) {
        Ok(stream) => {
            mux.say(kind::CONNECTED, number, &[]).await;
            local(&mux, own, stream).await;
        }
        Err(e) => {
            mux.forget(number);
            refuse(&mux, number, &e).await;
        }
    }
}

async fn refuse(mux: &Mux, number: u32, e: &io::Error) {
    let code = match e.kind() {
        io::ErrorKind::AddrInUse => 'u',
        io::ErrorKind::PermissionDenied => 'a',
        _ => 'o',
    };
    mux.say(kind::NO, number, format!("{code}{}", podssh_ws::text::said(e)).as_bytes()).await;
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_this_machine_is_the_loopback() {
        for (host, many) in [("localhost", 2), ("127.0.0.1", 1), ("127.9.9.9", 1), ("::1", 1)] {
            assert_eq!(super::loopback(host).len(), many, "{host}");
        }
        for host in ["127.example.org", "127.1", "10.0.0.1", "0.0.0.0", "::", "example.org", ""] {
            assert!(super::loopback(host).is_empty(), "{host}");
        }
    }
}
