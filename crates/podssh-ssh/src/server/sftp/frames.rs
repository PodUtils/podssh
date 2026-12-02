//! The packets of the client's input, one at a time, read so that a wait
//! for the next one can be dropped and taken up again with nothing lost:
//! the queue (T-1083) waits for a packet and for a reply in one `select!`.

use bytes::{Buf, Bytes, BytesMut};
use tokio::io::{AsyncRead, AsyncReadExt};

use super::MAX_PACKET;

/// What a read asks of the input at most: one packet's room past what is
/// kept, so the buffer stays near one packet.
const READ: usize = 64 * 1024;

/// The bytes read and not yet a whole packet.
pub(super) struct Frames {
    buf: BytesMut,
}

impl Frames {
    pub(super) fn new() -> Frames {
        Frames { buf: BytesMut::new() }
    }

    /// One packet's body (its type and its fields), or None at the end of
    /// the input between two packets. Each wait is a `read_buf`, which reads
    /// nothing when it is dropped, and what was read stays in `self`: so a
    /// dropped call loses nothing.
    pub(super) async fn next<R: AsyncRead + Unpin>(&mut self, input: &mut R) -> Result<Option<Bytes>, String> {
        loop {
            if let Some(body) = self.take()? {
                return Ok(Some(body));
            }
            let want = self.wanted().clamp(1, READ);
            self.buf.reserve(want);
            let n = input
                .read_buf(&mut self.buf)
                .await
                .map_err(|e| format!("the channel failed: {}", podssh_ws::text::said(&e)))?;
            if n == 0 {
                if self.buf.is_empty() {
                    return Ok(None);
                }
                return Err("the input ended inside a packet".into());
            }
        }
    }

    /// The bytes that the next packet still needs.
    fn wanted(&self) -> usize {
        if self.buf.len() < 4 {
            return 4 - self.buf.len();
        }
        let len = u32::from_be_bytes([self.buf[0], self.buf[1], self.buf[2], self.buf[3]]) as usize;
        (4 + len).saturating_sub(self.buf.len())
    }

    /// The next whole packet, if it is here. A length past the limit leaves
    /// no packet boundary to read on from, and ends the session.
    fn take(&mut self) -> Result<Option<Bytes>, String> {
        if self.buf.len() < 4 {
            return Ok(None);
        }
        let len = u32::from_be_bytes([self.buf[0], self.buf[1], self.buf[2], self.buf[3]]);
        if len == 0 || len > MAX_PACKET {
            return Err(format!("a packet of {len} bytes, where {MAX_PACKET} is the most"));
        }
        let end = 4 + len as usize;
        if self.buf.len() < end {
            return Ok(None);
        }
        // A copy: a packet held in the queue keeps no part of the buffer.
        let body = Bytes::copy_from_slice(&self.buf[4..end]);
        self.buf.advance(end);
        Ok(Some(body))
    }
}

#[cfg(test)]
mod tests {
    use tokio::io::AsyncWriteExt;

    use super::*;

    fn packet(body: &[u8]) -> Vec<u8> {
        let mut bytes = (body.len() as u32).to_be_bytes().to_vec();
        bytes.extend_from_slice(body);
        bytes
    }

    /// Packets cut anywhere, a wait dropped in the middle of one, and the
    /// end: each packet whole and in order.
    #[tokio::test]
    async fn packets_come_whole_across_reads_and_dropped_waits() {
        let (mut near, mut far) = tokio::io::duplex(1 << 16);
        let mut all = packet(b"\x01one");
        all.extend(packet(&vec![7u8; 70_000]));
        all.extend(packet(b"\x03three"));
        let mut frames = Frames::new();
        near.write_all(&all[..3]).await.unwrap();
        // A wait dropped with three bytes of a length read.
        let dropped = tokio::time::timeout(std::time::Duration::from_millis(50), frames.next(&mut far)).await;
        assert!(dropped.is_err(), "no whole packet yet");
        let writer = tokio::spawn(async move {
            for piece in all[3..].chunks(1000) {
                near.write_all(piece).await.unwrap();
            }
        });
        assert_eq!(&frames.next(&mut far).await.unwrap().unwrap()[..], b"\x01one");
        assert_eq!(frames.next(&mut far).await.unwrap().unwrap().len(), 70_000);
        assert_eq!(&frames.next(&mut far).await.unwrap().unwrap()[..], b"\x03three");
        writer.await.unwrap();
        assert_eq!(frames.next(&mut far).await.unwrap(), None);
    }

    #[tokio::test]
    async fn a_length_past_the_limit_and_an_end_inside_a_packet_are_errors() {
        let (mut near, mut far) = tokio::io::duplex(1 << 16);
        near.write_all(&(MAX_PACKET + 1).to_be_bytes()).await.unwrap();
        let err = Frames::new().next(&mut far).await.unwrap_err();
        assert!(err.contains("the most"), "{err}");
        let (mut near, mut far) = tokio::io::duplex(1 << 16);
        near.write_all(&packet(b"\x01abc")[..6]).await.unwrap();
        drop(near);
        let err = Frames::new().next(&mut far).await.unwrap_err();
        assert!(err.contains("inside a packet"), "{err}");
    }
}
