//! What the tests of `ssh -R` through `podssh serve --gateway` share
//! (T-1091): the client's target, an echo of each line on the loopback; a
//! port that nobody holds; a round trip through a port that the upstream
//! bound, which is on this host's loopback too; and a port let go.

// Each test file uses a part of the kit.
#![allow(dead_code)]

use std::io::{BufRead, BufReader, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::time::{Duration, Instant};

/// How long a forward may take to listen, or to be let go.
const WAIT: Duration = Duration::from_secs(30);

/// A listener on the loopback that answers each line with `echo LINE`,
/// each connection on a thread of its own; its port. It lives as long as
/// the test's process.
pub fn echo() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            std::thread::spawn(move || {
                let _ = stream.set_read_timeout(Some(WAIT));
                let Ok(read) = stream.try_clone() else { return };
                let (mut reader, mut stream) = (BufReader::new(read), stream);
                let mut line = String::new();
                while reader.read_line(&mut line).unwrap_or(0) > 0 {
                    if stream.write_all(format!("echo {line}").as_bytes()).is_err() {
                        return;
                    }
                    line.clear();
                }
            });
        }
    });
    port
}

/// A port of the loopback that nobody holds now.
pub fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

/// `word` sent to `port` of the loopback, and its echo read back: the
/// connection is tried again until the forward listens and carries, within
/// [`WAIT`]; `Err` is the last failure.
pub fn round_trip(port: u16, word: &str) -> Result<(), String> {
    let deadline = Instant::now() + WAIT;
    loop {
        let why = match once(port, word) {
            Ok(()) => return Ok(()),
            Err(why) => why,
        };
        if Instant::now() > deadline {
            return Err(format!("no echo on port {port} within {WAIT:?}: {why}"));
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

fn once(port: u16, word: &str) -> Result<(), String> {
    let at = SocketAddr::from(([127, 0, 0, 1], port));
    let stream = TcpStream::connect_timeout(&at, Duration::from_secs(5)).map_err(|e| format!("connect: {e}"))?;
    stream.set_read_timeout(Some(Duration::from_secs(20))).map_err(|e| e.to_string())?;
    let mut writer = stream.try_clone().map_err(|e| e.to_string())?;
    writer.write_all(format!("{word}\n").as_bytes()).map_err(|e| format!("write: {e}"))?;
    let mut line = String::new();
    BufReader::new(stream).read_line(&mut line).map_err(|e| format!("read: {e}"))?;
    if line == format!("echo {word}\n") {
        Ok(())
    } else {
        Err(format!("read {line:?}"))
    }
}

/// Whether nobody listens on `port` of the loopback within [`WAIT`]: a
/// forward that ended at the upstream.
pub fn freed(port: u16) -> bool {
    let deadline = Instant::now() + WAIT;
    let at = SocketAddr::from(([127, 0, 0, 1], port));
    while Instant::now() < deadline {
        if TcpStream::connect_timeout(&at, Duration::from_secs(2)).is_err() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    false
}
