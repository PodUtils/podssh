//! The ends of the copy, each side first, with readers and writers that a
//! test holds.

use std::sync::mpsc as std_mpsc;
use std::sync::{Arc, Mutex};

use super::*;

const LIMIT: Duration = Duration::from_secs(20);

/// An input that gives what the test sends, and ends when the test drops it.
struct Fed(std_mpsc::Receiver<Vec<u8>>, Vec<u8>);

impl Read for Fed {
    fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
        if self.1.is_empty() {
            self.1 = self.0.recv().unwrap_or_default();
        }
        let n = self.1.len().min(into.len());
        into[..n].copy_from_slice(&self.1[..n]);
        self.1.drain(..n);
        Ok(n)
    }
}

fn fed() -> (std_mpsc::Sender<Vec<u8>>, Fed) {
    let (tx, rx) = std_mpsc::channel();
    (tx, Fed(rx, Vec::new()))
}

#[derive(Clone, Default)]
struct Kept(Arc<Mutex<Vec<u8>>>);

impl Write for Kept {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// An output on a full disk.
struct Full;

impl Write for Full {
    fn write(&mut self, _: &[u8]) -> io::Result<usize> {
        Err(io::ErrorKind::StorageFull.into())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// An output that takes nothing until the test lets it.
struct Stuck(std_mpsc::Receiver<()>);

impl Write for Stuck {
    fn write(&mut self, _: &[u8]) -> io::Result<usize> {
        let _ = self.0.recv();
        Err(io::ErrorKind::BrokenPipe.into())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

async fn ended(copy: tokio::task::JoinHandle<io::Result<End>>) -> End {
    tokio::time::timeout(LIMIT, copy).await.expect("the copy ends").expect("no panic").expect("no error")
}

#[tokio::test]
async fn the_streams_end_ends_the_copy_with_each_byte_written_while_stdin_waits() {
    let (near, mut far) = tokio::io::duplex(1 << 16);
    let (_stdin, input) = fed();
    let out = Kept::default();
    let copy = tokio::spawn(copy(near, input, out.clone()));
    let bytes: Vec<u8> = (0..3 << 20).map(|n: u32| (n % 251) as u8).collect();
    far.write_all(&bytes).await.unwrap();
    drop(far);
    assert_eq!(ended(copy).await, End::Stream);
    assert!(*out.0.lock().unwrap() == bytes, "each byte came, in order");
}

#[cfg(unix)]
#[tokio::test]
async fn the_end_of_stdin_reaches_the_stream_and_its_last_words_come_back() {
    let (near, mut far) = tokio::io::duplex(1 << 16);
    let (stdin, input) = fed();
    let out = Kept::default();
    let copy = tokio::spawn(copy(near, input, out.clone()));
    stdin.send(b"asked".to_vec()).unwrap();
    drop(stdin);
    let mut got = Vec::new();
    far.read_to_end(&mut got).await.unwrap();
    assert_eq!(got, b"asked");
    far.write_all(b"answered").await.unwrap();
    drop(far);
    assert_eq!(ended(copy).await, End::Client);
    assert_eq!(*out.0.lock().unwrap(), b"answered");
}

#[tokio::test]
async fn a_stream_that_never_ends_holds_no_copy_whose_stdin_ended() {
    let (near, _far) = tokio::io::duplex(1 << 16);
    let (stdin, input) = fed();
    let copy = tokio::spawn(copy(near, input, Kept::default()));
    drop(stdin);
    assert_eq!(ended(copy).await, End::Client);
}

#[tokio::test]
async fn an_output_that_takes_nothing_stops_no_input() {
    let (near, far) = tokio::io::duplex(1 << 16);
    let (stdin, input) = fed();
    let (let_go, stuck) = std_mpsc::channel();
    let copy = tokio::spawn(copy(near, input, Stuck(stuck)));
    let (mut far_read, mut far_write) = tokio::io::split(far);
    let flood = tokio::spawn(async move { while far_write.write_all(&[0; 4096]).await.is_ok() {} });
    stdin.send(vec![7; 3 << 20]).unwrap();
    let mut got = vec![0; 3 << 20];
    tokio::time::timeout(LIMIT, far_read.read_exact(&mut got)).await.expect("the input goes on").unwrap();
    // The output fails: ssh is gone, whatever stdin does.
    let_go.send(()).unwrap();
    assert_eq!(ended(copy).await, End::Client);
    flood.abort();
}

/// A client that leaves ends the stream by its last word and then stdin: it is
/// the one that left.
#[tokio::test]
async fn a_client_whose_last_word_ended_the_stream_is_the_one_that_left() {
    let (near, far) = tokio::io::duplex(1 << 16);
    let (stdin, input) = fed();
    let copy = tokio::spawn(copy(near, input, Kept::default()));
    drop(far);
    tokio::time::sleep(Duration::from_millis(30)).await;
    drop(stdin);
    assert_eq!(ended(copy).await, End::Client);
}

#[tokio::test]
async fn an_output_on_a_full_disk_is_no_reader_that_left() {
    let (near, mut far) = tokio::io::duplex(1 << 16);
    let (_stdin, input) = fed();
    let copy = tokio::spawn(copy(near, input, Full));
    far.write_all(b"a word").await.unwrap();
    assert_eq!(ended(copy).await, End::Unwritten(io::ErrorKind::StorageFull));
    assert!(moved());
}

/// The two threads, with each side's end first.
#[cfg(unix)]
mod threads {
    use std::os::unix::net::UnixStream;
    use std::thread::spawn;

    use super::*;

    #[test]
    fn the_streams_end_comes_after_each_byte_while_stdin_waits() {
        let (near, mut far) = UnixStream::pair().unwrap();
        let (_stdin, input) = fed();
        let out = Kept::default();
        let kept = out.clone();
        let copy = spawn(move || join(near, input, kept).unwrap());
        let bytes: Vec<u8> = (0..3 << 20).map(|n: u32| (n % 251) as u8).collect();
        far.write_all(&bytes).unwrap();
        drop(far);
        assert_eq!(copy.join().unwrap(), End::Stream);
        assert!(*out.0.lock().unwrap() == bytes, "each byte came, in order");
    }

    #[test]
    fn the_end_of_stdin_reaches_the_stream_and_its_last_words_come_back() {
        let (near, mut far) = UnixStream::pair().unwrap();
        let (stdin, input) = fed();
        let out = Kept::default();
        let kept = out.clone();
        let copy = spawn(move || join(near, input, kept).unwrap());
        stdin.send(b"asked".to_vec()).unwrap();
        drop(stdin);
        let mut got = Vec::new();
        far.read_to_end(&mut got).unwrap();
        assert_eq!(got, b"asked");
        far.write_all(b"answered").unwrap();
        drop(far);
        assert_eq!(copy.join().unwrap(), End::Client);
        assert_eq!(*out.0.lock().unwrap(), b"answered");
    }

    #[test]
    fn a_stream_that_never_ends_holds_no_copy_whose_stdin_ended() {
        let (near, _far) = UnixStream::pair().unwrap();
        let (stdin, input) = fed();
        drop(stdin);
        assert_eq!(join(near, input, Kept::default()).unwrap(), End::Client);
    }

    #[test]
    fn who_ended_it_is_said_as_it_was() {
        let (near, far) = UnixStream::pair().unwrap();
        let (stdin, input) = fed();
        let copy = spawn(move || join(near, input, Kept::default()).unwrap());
        drop(far);
        std::thread::sleep(Duration::from_millis(30));
        drop(stdin);
        assert_eq!(copy.join().unwrap(), End::Client);

        let (near, mut far) = UnixStream::pair().unwrap();
        let (_stdin, input) = fed();
        far.write_all(b"a word").unwrap();
        assert_eq!(join(near, input, Full).unwrap(), End::Unwritten(io::ErrorKind::StorageFull));
    }
}
