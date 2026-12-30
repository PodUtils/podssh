//! Synchronous process output with a bounded wait for the reader.
use std::io::{self, Write};
use std::sync::mpsc::{self, Sender};
use std::time::{Duration, Instant};

type Piece = (Vec<u8>, Sender<io::Result<()>>);

pub struct Writer {
    pieces: Option<Sender<Piece>>,
    limit: Duration,
    until: Option<Instant>,
}

impl Writer {
    pub fn new(mut sink: impl Write + Send + 'static, limit: Duration, until: Option<Instant>) -> io::Result<Self> {
        let (pieces, receive) = mpsc::channel::<Piece>();
        std::thread::Builder::new().name("mux-output".into()).spawn(move || {
            for (bytes, answer) in receive {
                let result = sink.write_all(&bytes).and_then(|()| sink.flush());
                if answer.send(result).is_err() {
                    break;
                }
            }
        })?;
        Ok(Self { pieces: Some(pieces), limit, until })
    }
}

impl Write for Writer {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let wait = self.until.map_or(self.limit, |end| end.saturating_duration_since(Instant::now()));
        let late = || io::Error::from(io::ErrorKind::TimedOut);
        if wait.is_zero() {
            return Err(late());
        }
        let (answer, ack) = mpsc::channel();
        let sender = self.pieces.take().ok_or_else(late)?;
        sender.send((bytes.to_vec(), answer)).map_err(|_| io::ErrorKind::BrokenPipe)?;
        let result = ack.recv_timeout(wait).map_err(|err| match err {
            mpsc::RecvTimeoutError::Timeout => io::ErrorKind::TimedOut,
            mpsc::RecvTimeoutError::Disconnected => io::ErrorKind::BrokenPipe,
        })?;
        self.pieces = Some(sender);
        result.map(|()| bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_blocked_output_obeys_its_limit() {
        struct Stalled(mpsc::Receiver<()>);
        impl Write for Stalled {
            fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
                let _ = self.0.recv_timeout(Duration::from_secs(2));
                Ok(bytes.len())
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        let (release, wait) = mpsc::channel();
        let mut out = Writer::new(Stalled(wait), Duration::from_millis(20), None).unwrap();
        assert_eq!(out.write(b"output").unwrap_err().kind(), io::ErrorKind::TimedOut);
        drop(release);
    }
}
