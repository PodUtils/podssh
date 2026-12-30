//! A last fallback's link at a resume (T-1378), with an ear for the far
//! end's first two records. Who answers there may be the wrong process: a
//! second one of the same pair that waits for the pair's slot at the relay
//! (`crate::node_conflict`), a node in the middle of an upgrade, a cloned
//! host. Its refusal would end a session that the node on the session's own
//! road still keeps, as `pod-session` takes each refusal for the node's word.
//! So here a refusal, or an answer that is no greeting, is an error of the
//! link, and the session goes on waiting. The one who hears the refusals can
//! let one through, which then ends the session as the node's word.

use std::io;
use std::pin::Pin;
use std::task::{ready, Context, Poll};

use podssh_relay::session::{Decoder, Record};
use podssh_ws::text::said;
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};

use super::Road;

/// Hears why the far end does not take the session, and says whether that
/// word passes and ends the session.
pub type Refused = Box<dyn Fn(&str) -> bool + Send>;

/// The link, and its ear until the far end took the session.
pub struct Judged {
    road: Road,
    ear: Option<Ear>,
}

struct Ear {
    decoder: Decoder,
    greeted: bool,
    refused: Refused,
}

impl Road {
    /// This link, whose far end's refusal is an error that `refused` hears.
    pub fn judged(self, refused: Refused) -> Road {
        Road::Fallback(Box::new(Judged {
            road: self,
            ear: Some(Ear { decoder: Decoder::new(), greeted: false, refused }),
        }))
    }
}

impl Ear {
    /// Whether the far end took the session, with `bytes` more of it; else
    /// why it does not.
    fn took(&mut self, bytes: &[u8]) -> Result<bool, String> {
        self.decoder.push(bytes);
        loop {
            match self.decoder.next() {
                Ok(None) => return Ok(false),
                Ok(Some(Record::Greeting(_))) if !self.greeted => self.greeted = true,
                Ok(Some(Record::Refuse { code, reason })) => return Err(said(&format!("{code}: {reason}"))),
                Ok(Some(_)) if self.greeted => return Ok(true),
                Ok(Some(_)) | Err(_) => return Err("it does not speak the resumable layer".to_string()),
            }
        }
    }
}

impl AsyncRead for Judged {
    fn poll_read(self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        let Judged { road, ear } = self.get_mut();
        let before = buf.filled().len();
        ready!(Pin::new(road).poll_read(cx, buf))?;
        let Some(hears) = ear else { return Poll::Ready(Ok(())) };
        match hears.took(&buf.filled()[before..]) {
            Ok(false) => {}
            Ok(true) => *ear = None,
            Err(why) if (hears.refused)(&why) => *ear = None,
            Err(why) => {
                buf.set_filled(before);
                let why = format!("the far end of a last fallback does not take the session ({why})");
                return Poll::Ready(Err(io::Error::other(why)));
            }
        }
        Poll::Ready(Ok(()))
    }
}

impl AsyncWrite for Judged {
    fn poll_write(self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &[u8]) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.get_mut().road).poll_write(cx, buf)
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.get_mut().road).poll_flush(cx)
    }

    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.get_mut().road).poll_shutdown(cx)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use podssh_relay::session::{Acceptance, Hello, OsEntropy, Proof, RefuseCode, Role};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    use super::*;

    /// What a client reads of a far end that sends `bytes`, one at a time,
    /// and what the ear heard.
    async fn read(bytes: Vec<u8>, passes: bool) -> (io::Result<usize>, Vec<u8>, Vec<String>) {
        let (near, mut far) = tokio::io::duplex(1);
        tokio::spawn(async move { far.write_all(&bytes).await });
        let heard = Arc::new(Mutex::new(Vec::new()));
        let hears = heard.clone();
        let mut road = Road::Pair(near).judged(Box::new(move |why| {
            hears.lock().unwrap().push(why.to_string());
            passes
        }));
        let mut got = Vec::new();
        let ended = road.read_to_end(&mut got).await;
        let heard = heard.lock().unwrap().clone();
        (ended, got, heard)
    }

    #[tokio::test]
    async fn a_refusal_or_no_greeting_is_an_error_of_the_link_and_a_session_that_is_taken_passes_whole() {
        let nonce = podssh_relay::session::Nonce::fresh(&mut OsEntropy).unwrap();
        let hello = Hello { version: 1, role: Role::NODE, nonce, features: Vec::new() };
        let greeting = Record::Greeting(hello).to_bytes().unwrap();
        let refuse = Record::Refuse { code: RefuseCode::UNKNOWN_SESSION, reason: "not here".into() };
        let accept = Record::Accept(Acceptance::Resume { offset: 7, proof: Proof([1; 32]) });
        let accept = accept.to_bytes().unwrap();

        let (ended, got, heard) = read([greeting.clone(), refuse.to_bytes().unwrap()].concat(), false).await;
        assert!(ended.unwrap_err().to_string().contains("does not take the session (unknown session: not here)"));
        assert!(got.starts_with(&greeting) && heard == ["unknown session: not here"], "{heard:?}");

        // The refusal that ends the session passes, whole.
        let all = [greeting.clone(), refuse.to_bytes().unwrap()].concat();
        let (ended, got, heard) = read(all.clone(), true).await;
        assert!(ended.is_ok() && got == all && heard.len() == 1, "{heard:?}");

        for other in [b"SSH-2.0-other\r\n".to_vec(), accept.clone()] {
            let (ended, _, heard) = read(other, false).await;
            assert!(ended.is_err() && heard == ["it does not speak the resumable layer"], "{heard:?}");
        }

        // What follows an ACCEPT is the session's, a REFUSE of its own too.
        let all = [greeting, accept, refuse.to_bytes().unwrap(), b"any bytes".to_vec()].concat();
        let (ended, got, heard) = read(all.clone(), false).await;
        assert!(ended.is_ok() && got == all && heard.is_empty(), "{heard:?}");
    }
}
