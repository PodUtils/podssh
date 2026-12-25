//! One stream of a forward: its channel and its local side joined, each way
//! on its own. A half close goes on as one. The channel's window opens as
//! the local side takes the data, so a slow program holds its own stream and
//! no other of the connection.

use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

use podssh_ssh::russh::client::Msg;
use podssh_ssh::russh::{Channel, ChannelMsg};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::sync::mpsc;

/// The size of each read of the local side.
const PIECE: usize = 32 * 1024;

/// Carry `channel` to and from the local side until both ways ended, or one
/// of the sides is gone. The channel is closed then.
pub(super) async fn carry<R, W>(channel: Channel<Msg>, mut read: R, mut write: W)
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    let window = channel.window_on_read();
    let (mut from_far, to_far) = channel.split();
    // It holds a window at the most: more comes only once `took` was told.
    let (queue, mut queued) = mpsc::unbounded_channel();
    let arrive = async move {
        while let Some(message) = from_far.wait().await {
            let piece = match message {
                ChannelMsg::Data { data } => Some(data),
                ChannelMsg::Eof => None,
                ChannelMsg::Close => return,
                _ => continue,
            };
            let _ = queue.send(piece);
        }
    };
    let down = async {
        while let Some(Some(piece)) = queued.recv().await {
            write.write_all(&piece).await?;
            window.took(piece.len());
        }
        write.shutdown().await
    };
    let local_broke = AtomicBool::new(false);
    let up = async {
        let mut buf = vec![0; PIECE];
        loop {
            match read.read(&mut buf).await {
                Ok(0) => return drop(to_far.eof().await),
                // With the channel gone, what came before that still goes down.
                Ok(n) if to_far.data_bytes(buf[..n].to_vec()).await.is_err() => return,
                Ok(_) => {}
                Err(_) => {
                    local_broke.store(true, Relaxed);
                    return;
                }
            }
        }
    };
    {
        tokio::pin!(arrive, down, up);
        let (mut arriving, mut going_down, mut going_up) = (true, true, true);
        while going_down || (going_up && arriving) {
            tokio::select! {
                () = &mut arrive, if arriving => arriving = false,
                done = &mut down, if going_down => match done {
                    Ok(()) => going_down = false,
                    Err(_) => break,
                },
                () = &mut up, if going_up => {
                    going_up = false;
                    if local_broke.load(Relaxed) {
                        break;
                    }
                }
            }
        }
    }
    let _ = to_far.close().await;
}
