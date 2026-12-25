//! What the tests of the tunnels need beside the kit: a line in front of
//! sshd that can be late or lose everything, programs on this host that a
//! tunnel leads to, and the requests on the mux's local stream.

use std::io::{Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::os::unix::net::UnixStream;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::kit::Kit;

/// A line to `to`, each byte `delay` late each way.
pub struct Line {
    pub port: u16,
    /// Connections made before this number carry nothing any more, and
    /// neither of their ends is told.
    lost: Arc<AtomicU64>,
    made: Arc<AtomicU64>,
}

impl Line {
    pub fn new(to: u16, delay: Duration) -> Line {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let (lost, made) = (Arc::new(AtomicU64::new(0)), Arc::new(AtomicU64::new(0)));
        let (gone, count) = (lost.clone(), made.clone());
        std::thread::spawn(move || {
            for near in listener.incoming() {
                let (Ok(near), Ok(far)) = (near, TcpStream::connect(("127.0.0.1", to))) else { continue };
                let number = count.fetch_add(1, Ordering::SeqCst);
                for (from, into) in [(&near, &far), (&far, &near)] {
                    let _ = from.set_nodelay(true);
                    one_way(from.try_clone().unwrap(), into.try_clone().unwrap(), delay, number, gone.clone());
                }
            }
        });
        Line { port, lost, made }
    }

    /// From now on each packet is dropped, of new connections too, until
    /// [`Line::lose`] lets new ones through.
    pub fn close(&self) {
        self.lost.store(u64::MAX, Ordering::SeqCst);
    }

    /// From now on each packet of the connections that exist is dropped.
    pub fn lose(&self) {
        self.lost.store(self.made.load(Ordering::SeqCst), Ordering::SeqCst);
    }
}

fn one_way(mut from: TcpStream, mut into: TcpStream, delay: Duration, number: u64, lost: Arc<AtomicU64>) {
    let (give, take) = mpsc::channel::<(Instant, Vec<u8>)>();
    let is_lost = move || number < lost.load(Ordering::SeqCst);
    let reads = is_lost.clone();
    std::thread::spawn(move || {
        let mut buf = vec![0; 256 * 1024];
        loop {
            let n = from.read(&mut buf).unwrap_or(0);
            // A lost connection is held open, with its two ends, to the end
            // of the test.
            if reads() {
                std::thread::sleep(Duration::from_secs(3600));
            }
            if give.send((Instant::now() + delay, buf[..n].to_vec())).is_err() || n == 0 {
                return;
            }
        }
    });
    std::thread::spawn(move || {
        while let Ok((at, bytes)) = take.recv() {
            std::thread::sleep(at.saturating_duration_since(Instant::now()));
            if is_lost() {
                std::thread::sleep(Duration::from_secs(3600));
            }
            if bytes.is_empty() || into.write_all(&bytes).is_err() {
                let _ = into.shutdown(Shutdown::Both);
                return;
            }
        }
    });
}

pub fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

/// A program here that answers each connection with `word`, then what it
/// gets, to its end.
pub fn echo(word: &'static str) -> u16 {
    program(move |mut stream| {
        let _ = stream.write_all(word.as_bytes());
        let mut read = stream.try_clone().unwrap();
        let _ = std::io::copy(&mut read, &mut stream);
        let _ = stream.shutdown(Shutdown::Write);
    })
}

/// A program here that does `each` for each connection; its port.
pub fn program(each: impl Fn(TcpStream) + Send + Sync + 'static) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let each = Arc::new(each);
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let each = each.clone();
            std::thread::spawn(move || each(stream));
        }
    });
    port
}

/// A connection on the machine to its port, as a program there makes one.
pub fn far(port: u16) -> std::io::Result<TcpStream> {
    let at = SocketAddr::from(([127, 0, 0, 1], port));
    let stream = TcpStream::connect_timeout(&at, Duration::from_secs(10))?;
    stream.set_read_timeout(Some(Duration::from_secs(30)))?;
    Ok(stream)
}

/// What comes back for `text`, with the half close after it.
pub fn says(port: u16, text: &str) -> std::io::Result<String> {
    let mut stream = far(port)?;
    stream.write_all(text.as_bytes())?;
    stream.shutdown(Shutdown::Write)?;
    let mut got = String::new();
    stream.read_to_string(&mut got)?;
    Ok(got)
}

/// Whether something on this host listens on `port` of the loopback, read
/// and not tried: a try can be in the way of who binds it next.
pub fn listens(port: u16) -> bool {
    let table = std::fs::read_to_string("/proc/net/tcp").unwrap();
    table.contains(&format!(" 0100007F:{port:04X} 00000000:0000 0A"))
}

pub fn bound(port: u16) -> bool {
    TcpListener::bind(("127.0.0.1", port)).is_err()
}

/// `request` on the mux's local stream, and the reply.
pub fn ask(k: &Kit, request: Value) -> Value {
    let mut stream = UnixStream::connect(k.socket()).unwrap();
    stream.set_read_timeout(Some(Duration::from_secs(40))).unwrap();
    let body = request.to_string();
    let mut frame = vec![1];
    frame.extend((body.len() as u32).to_be_bytes());
    frame.extend(body.as_bytes());
    stream.write_all(&frame).unwrap();
    let mut head = [0; 5];
    stream.read_exact(&mut head).unwrap();
    let mut body = vec![0; u32::from_be_bytes(head[1..].try_into().unwrap()) as usize];
    stream.read_exact(&mut body).unwrap();
    serde_json::from_slice(&body).unwrap()
}

pub fn add(k: &Kit, flag: &str, spec: &str) -> Value {
    ask(k, json!({"schema": 1, "op": "tunnel-add", "flag": flag, "spec": spec}))
}

pub fn remove(k: &Kit, flag: &str, spec: &str) -> Value {
    ask(k, json!({"schema": 1, "op": "tunnel-remove", "flag": flag, "spec": spec}))
}

/// The rows of the tunnels.
pub fn rows(k: &Kit) -> Vec<Value> {
    ask(k, json!({"schema": 1, "op": "tunnels"}))["tunnels"].as_array().unwrap().clone()
}

/// The row of the tunnel of the far port `port`.
pub fn row(k: &Kit, port: u16) -> Value {
    rows(k).into_iter().find(|row| row["remote_port"] == port).unwrap_or(Value::Null)
}

/// The machine's row.
pub fn status(k: &Kit) -> Value {
    ask(k, json!({"schema": 1, "op": "status"}))
}
