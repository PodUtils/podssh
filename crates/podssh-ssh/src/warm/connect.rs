//! The copy of stdin and stdout to the local stream of a mux: what stock
//! OpenSSH runs as its `ProxyCommand`. Each piece goes as soon as it came,
//! and nothing goes to stdout but the stream's bytes.
//!
//! stdin and stdout are read and written on threads of their own: a pipe of
//! Windows cannot be waited on, and a stdout that ssh does not read must not
//! stop the other way.

use std::fs::File;
use std::io::{self, Read, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::sync::mpsc;

/// The largest piece: a packet of SSH and some.
const CHUNK: usize = 64 * 1024;

/// The pieces that wait each way.
const PIECES: usize = 4;

/// How long the stream may still give bytes after stdin ended. A named pipe
/// has no half-close, so its far end cannot answer the end of stdin; and
/// whoever reads the stderr that ssh gave this process waits for its exit.
const LINGER: Duration = if cfg!(windows) { Duration::ZERO } else { Duration::from_secs(1) };

/// A client that leaves ends stdin and, by its last word, the stream too, in
/// either order: for so long the end of the stream waits for that of stdin.
const LEAVES: Duration = Duration::from_secs(1);

/// Which side ended the copy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    /// stdin ended, or stdout was closed: ssh is gone.
    Client,
    /// The stream ended: the mux closed it.
    Stream,
    /// stdout took no more, and not because its reader left: a full disk.
    Unwritten(io::ErrorKind),
}

/// Whether a byte went either way.
static MOVED: AtomicBool = AtomicBool::new(false);

/// Whether a byte of stdin was read, or one went to stdout.
pub fn moved() -> bool {
    MOVED.load(Ordering::SeqCst)
}

/// What a write to stdout that failed with `e` ended.
fn unwritten(e: &io::Error) -> End {
    match gone(e) {
        true => End::Client,
        false => End::Unwritten(e.kind()),
    }
}

/// Copy this process's stdin and stdout to `stream`. The thread that reads
/// stdin can still wait in its read at the return: the process ends then.
pub async fn stdio<S: AsyncRead + AsyncWrite>(stream: S) -> io::Result<End> {
    copy(stream, own_stdin()?, own_stdout()?).await
}

/// [`stdio`] on a Unix socket, by two threads and with no runtime: this
/// process lives for one `ssh`, and its start is a part of each command.
#[cfg(unix)]
pub fn threads(stream: std::os::unix::net::UnixStream) -> io::Result<End> {
    join(stream, own_stdin()?, own_stdout()?)
}

#[cfg(unix)]
fn join(
    stream: std::os::unix::net::UnixStream,
    mut input: impl Read + Send + 'static,
    mut output: impl Write,
) -> io::Result<End> {
    use std::net::Shutdown;

    let mut to_stream = stream.try_clone()?;
    let client_left = Arc::new(AtomicBool::new(false));
    let left = client_left.clone();
    let send = move || {
        let mut piece = vec![0; CHUNK];
        loop {
            match input.read(&mut piece) {
                Ok(n @ 1..) => {
                    MOVED.store(true, Ordering::SeqCst);
                    // The stream takes no more: its end is read below.
                    if to_stream.write_all(&piece[..n]).is_err() {
                        return;
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Ok(0) | Err(_) => break,
            }
        }
        left.store(true, Ordering::SeqCst);
        let _ = to_stream.shutdown(Shutdown::Write);
        // A stream that does not end by itself holds nobody whose ssh left.
        std::thread::sleep(LINGER);
        let _ = to_stream.shutdown(Shutdown::Both);
    };
    std::thread::Builder::new().name("mux-stdin".into()).spawn(send)?;
    let mut from_stream = &stream;
    let mut piece = vec![0; CHUNK];
    let mut end = End::Stream;
    loop {
        match from_stream.read(&mut piece) {
            Ok(0) => break,
            Ok(n) => {
                MOVED.store(true, Ordering::SeqCst);
                if let Err(e) = output.write_all(&piece[..n]).and_then(|()| output.flush()) {
                    end = unwritten(&e);
                    break;
                }
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) if gone(&e) => break,
            Err(e) => return Err(e),
        }
    }
    let until = Instant::now() + LEAVES;
    while end == End::Stream && Instant::now() < until {
        if client_left.load(Ordering::SeqCst) {
            end = End::Client;
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    Ok(end)
}

/// The descriptors themselves: std's `Stdin` and `Stdout` keep buffers of
/// their own, and `Stdout` writes a piece in two at its last line's end.
#[cfg(unix)]
fn own_stdin() -> io::Result<File> {
    use std::os::fd::AsFd;
    Ok(io::stdin().as_fd().try_clone_to_owned()?.into())
}

#[cfg(unix)]
fn own_stdout() -> io::Result<File> {
    use std::os::fd::AsFd;
    Ok(io::stdout().as_fd().try_clone_to_owned()?.into())
}

#[cfg(windows)]
fn own_stdin() -> io::Result<File> {
    use std::os::windows::io::AsHandle;
    Ok(io::stdin().as_handle().try_clone_to_owned()?.into())
}

#[cfg(windows)]
fn own_stdout() -> io::Result<File> {
    use std::os::windows::io::AsHandle;
    Ok(io::stdout().as_handle().try_clone_to_owned()?.into())
}

/// Copy `input` to `stream` and `stream` to `output` until either side ends.
/// The end of the stream is passed on once `output` has each byte of it.
pub async fn copy<S, R, W>(stream: S, input: R, output: W) -> io::Result<End>
where
    S: AsyncRead + AsyncWrite,
    R: Read + Send + 'static,
    W: Write + Send + 'static,
{
    let (mut from_stream, mut to_stream) = tokio::io::split(stream);
    let client_left = Arc::new(AtomicBool::new(false));
    let mut input = reader(input, client_left.clone())?;
    let (output, mut written) = writer(output)?;
    let up = async {
        while let Some(piece) = input.recv().await {
            to_stream.write_all(&piece?).await?;
            to_stream.flush().await?;
        }
        // Where the stream has no half-close (a named pipe) this does
        // nothing, and the return ends it.
        let _ = to_stream.shutdown().await;
        Ok::<_, io::Error>(())
    };
    let down = async {
        let mut piece = vec![0; CHUNK];
        loop {
            match from_stream.read(&mut piece).await {
                Ok(0) => return Ok(End::Stream),
                Ok(n) => {
                    if output.send(piece[..n].to_vec()).await.is_err() {
                        return Ok(End::Client);
                    }
                }
                // How a pipe of Windows, and a socket whose other end was
                // dropped with bytes unread, say that it ended.
                Err(e) if gone(&e) => return Ok(End::Stream),
                Err(e) => return Err(e),
            }
        }
    };
    let end = {
        tokio::pin!(up, down);
        tokio::select! {
            end = &mut written => return Ok(end.unwrap_or(End::Client)),
            end = &mut down => end,
            sent = &mut up => match sent {
                // ssh is gone. What the stream still gives is let go to
                // stdout for a moment, for a client that closed its stdin
                // alone.
                Ok(()) => match tokio::time::timeout(LINGER, &mut down).await {
                    Ok(Err(e)) => Err(e),
                    _ => Ok(End::Client),
                },
                // The stream takes no more: what it gave before its end,
                // still on its way, says why.
                Err(e) if gone(&e) => down.await,
                Err(e) => Err(e),
            },
        }
    };
    drop(output);
    let Ok(mut end) = end else { return end };
    if let Ok(why @ End::Unwritten(_)) = written.await {
        return Ok(why);
    }
    let until = Instant::now() + LEAVES;
    while end == End::Stream && Instant::now() < until {
        if client_left.load(Ordering::SeqCst) {
            end = End::Client;
            break;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    Ok(end)
}

fn gone(e: &io::Error) -> bool {
    use io::ErrorKind::{BrokenPipe, ConnectionAborted, ConnectionReset, NotConnected, UnexpectedEof};
    matches!(e.kind(), BrokenPipe | ConnectionReset | ConnectionAborted | NotConnected | UnexpectedEof)
}

/// The pieces of `input`, read on a thread; the channel ends with it, and
/// `ended` says so.
fn reader<R: Read + Send + 'static>(
    mut input: R,
    ended: Arc<AtomicBool>,
) -> io::Result<mpsc::Receiver<io::Result<Vec<u8>>>> {
    let (tx, rx) = mpsc::channel(PIECES);
    let read = move || {
        let mut piece = vec![0; CHUNK];
        loop {
            let got = match input.read(&mut piece) {
                Ok(0) => return ended.store(true, Ordering::SeqCst),
                Ok(n) => {
                    MOVED.store(true, Ordering::SeqCst);
                    Ok(piece[..n].to_vec())
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) if gone(&e) => return ended.store(true, Ordering::SeqCst),
                Err(e) => Err(e),
            };
            let failed = got.is_err();
            if tx.blocking_send(got).is_err() || failed {
                return;
            }
        }
    };
    std::thread::Builder::new().name("mux-stdin".into()).spawn(read)?;
    Ok(rx)
}

/// Where the pieces of `output` go, and what ends once each was written, or at
/// the first write that failed, with what that ended: a thread.
fn writer<W: Write + Send + 'static>(
    mut output: W,
) -> io::Result<(mpsc::Sender<Vec<u8>>, tokio::sync::oneshot::Receiver<End>)> {
    let (tx, mut rx) = mpsc::channel::<Vec<u8>>(PIECES);
    let (done, written) = tokio::sync::oneshot::channel();
    let write = move || {
        let mut end = End::Client;
        while let Some(piece) = rx.blocking_recv() {
            MOVED.store(true, Ordering::SeqCst);
            if let Err(e) = output.write_all(&piece).and_then(|()| output.flush()) {
                end = unwritten(&e);
                break;
            }
        }
        drop(output);
        let _ = done.send(end);
    };
    std::thread::Builder::new().name("mux-stdout".into()).spawn(write)?;
    Ok((tx, written))
}

#[cfg(test)]
#[path = "connect_tests.rs"]
mod tests;
