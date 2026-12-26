//! `up`: a `start` that finds this mux running waits for its connection. A
//! machine that refused is asked again for it, so that a new sign-in is
//! enough and the old refusal is no answer.

use std::sync::Arc;
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncWrite};
use tokio::time::Instant;

use super::exec::{code_of, lines, saying, Gone, Inbox};
use super::pool::{self, Pool};
use crate::mux::frame::{self, Frames, Kind, Why};

/// Reply once `pool` has its connection, or with the reason of the dial that
/// this request started; `within` seconds at most.
pub(super) async fn run<R, W>(pool: &Arc<Pool>, within: Option<u64>, rd: R, frames: Frames, wr: &mut W)
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    let deadline = within.map(|seconds| Instant::now() + Duration::from_secs(seconds));
    let mut inbox = Inbox::new(rd, frames);
    let (say, lines) = lines();
    let up = saying(pool.fresh(deadline, say), lines, true, wr);
    let answer = match inbox.beside(up).await.and_then(std::convert::identity) {
        Err(Gone) => return,
        Ok(Ok(())) => frame::ok(serde_json::Map::new()),
        Ok(Err(why)) => frame::refused(code_of(&why), &Why::new(why.text, why.code, pool::word(why.kind))),
    };
    let _ = frame::write(wr, Kind::Reply, &answer).await;
}
