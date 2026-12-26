//! A link in this process whose server's bytes come late, for the tests that
//! count the answers that a login waits for.

use std::time::Duration;

/// The server's end of a link whose bytes to the client each come `late`
/// after the server wrote them.
pub fn link_late(late: Duration) -> (tokio::io::DuplexStream, tokio::io::DuplexStream) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let (client_end, near) = tokio::io::duplex(1 << 16);
    let (far, server_end) = tokio::io::duplex(1 << 16);
    let (mut near_read, mut near_write) = tokio::io::split(near);
    let (mut far_read, mut far_write) = tokio::io::split(far);
    tokio::spawn(async move {
        let _ = tokio::io::copy(&mut near_read, &mut far_write).await;
    });
    let (due, mut queue) = tokio::sync::mpsc::unbounded_channel::<(tokio::time::Instant, Vec<u8>)>();
    tokio::spawn(async move {
        let mut buf = vec![0u8; 1 << 16];
        while let Ok(n) = far_read.read(&mut buf).await {
            if n == 0 || due.send((tokio::time::Instant::now() + late, buf[..n].to_vec())).is_err() {
                break;
            }
        }
    });
    tokio::spawn(async move {
        while let Some((at, chunk)) = queue.recv().await {
            tokio::time::sleep_until(at).await;
            if near_write.write_all(&chunk).await.is_err() {
                break;
            }
        }
        let _ = near_write.shutdown().await;
    });
    (client_end, server_end)
}
