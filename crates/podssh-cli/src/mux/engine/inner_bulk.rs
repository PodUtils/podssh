//! Commands beside a large upload to a Windows server (T-1340). Its `sshd`
//! notices the end of a command late while the same connection brings it
//! data as fast as it can take them: a second and more, 3.6 s at worst. A
//! connection of its own has its own process there, and notices at once. So
//! an upload stays where it is, one more connection is made when it begins,
//! and new commands go where no upload is. Other servers have no such delay,
//! and nothing of this.

use std::sync::{Arc, Weak};
use std::time::Duration;

use podssh_ssh::Log;

use super::super::link::ssh::{SshConn, BULK};
use super::super::link::Conn;
use super::super::pool::WarmConn;
use super::{Inner, Way, ELSEWHERE, PER_CONNECTION};

/// How often it is looked at again while it goes on.
const LOOK: Duration = Duration::from_secs(1);

/// Whether the server of `ssh` is the `sshd` of Windows, by its own word.
pub(in crate::mux::engine) fn is_windows(ssh: &SshConn) -> bool {
    ssh.scope().record().facts.server_version.is_some_and(|version| version.contains("OpenSSH_for_Windows"))
}

impl WarmConn {
    /// Whether an upload of its own keeps the outer connection, then each of
    /// `inners`. The bytes of the inner ones go over the outer one too. With
    /// no session it is over: the next upload has its place.
    pub(super) fn bulk(&self, inners: &[Arc<Inner>]) -> Vec<bool> {
        if !self.windows {
            return vec![false; 1 + inners.len()];
        }
        let each: Vec<u64> = inners.iter().map(|inner| inner.ssh.0.rate()).collect();
        let held = std::iter::once(&self.sessions).chain(inners.iter().map(|i| &i.sessions)).map(|s| s.counts().held);
        heavy(self.ssh.0.rate(), &each).into_iter().zip(held).map(|(heavy, held)| heavy && held > 0).collect()
    }

    pub(super) fn prefer_light(&self, inners: &[Arc<Inner>], ways: &mut Vec<Way<'_>>) -> bool {
        let bulk = self.bulk(inners);
        bulk.contains(&true)
            && prefer(ways, |(sessions, inner)| {
                let at = inner.map_or(0, |i| 1 + inners.iter().position(|other| Arc::ptr_eq(other, i)).unwrap());
                let counts = sessions.counts();
                !bulk[at] && counts.held + counts.waiting < counts.most.unwrap_or(PER_CONNECTION)
            })
    }

    /// An answer of the server before a command goes out, on the connection
    /// that the command takes: that of an upload answers behind its bytes. One
    /// of an inner connection comes over the outer one, and speaks for both.
    pub(in crate::mux::engine) async fn answer(&self) -> Result<Duration, ()> {
        if !self.windows {
            return self.probe().await;
        }
        let inners = self.inners.up();
        let bulk = self.bulk(&inners);
        let light = inners.iter().zip(&bulk[1..]).find(|(_, heavy)| bulk[0] && !**heavy);
        if let Some((inner, _)) = light {
            if let Ok(Ok(took)) = tokio::time::timeout(ELSEWHERE, inner.ssh.0.probe()).await {
                return Ok(took);
            }
        }
        self.probe().await
    }

    /// The places for sessions that no command should take, as an upload is
    /// beside them.
    pub(super) fn beside_bulk(&self) -> usize {
        if !self.windows {
            return 0;
        }
        let inners = self.inners.up();
        let counts = std::iter::once(&self.sessions).chain(inners.iter().map(|i| &i.sessions)).map(|s| s.counts());
        let free = counts.map(|counts| counts.most.unwrap_or(PER_CONNECTION).saturating_sub(counts.held));
        free.zip(self.bulk(&inners)).filter(|(_, bulk)| *bulk).map(|(free, _)| free).sum()
    }
}

/// Which of the outer connection, with `outer` bytes, and the inner ones have
/// a large upload of their own. Each counts its time for itself, so a part of
/// what an inner one sent can seem to be the outer one's.
fn heavy(outer: u64, inners: &[u64]) -> Vec<bool> {
    let own = inners.iter().fold(outer, |left, inner| left.saturating_sub(*inner));
    let own = if own >= outer / 4 { own } else { 0 };
    std::iter::once(own).chain(inners.iter().copied()).map(|bytes| bytes >= BULK).collect()
}

/// Prefer places with capacity, keeping every candidate if none is available.
pub(super) fn prefer<T: Copy>(ways: &mut Vec<T>, free: impl FnMut(&T) -> bool) -> bool {
    let preferred: Vec<_> = ways.iter().copied().filter(free).collect();
    if preferred.is_empty() {
        return false;
    }
    *ways = preferred;
    true
}

/// Has one more connection ready for the commands beside each large upload,
/// until `conn` ends.
pub(in crate::mux::engine) async fn beside(conn: Weak<WarmConn>, log: Arc<Log>) {
    loop {
        let Some(begins) = conn.upgrade().map(|conn| conn.ssh.0.upload()) else { return };
        if !begins.await {
            return;
        }
        while let Some(conn) = conn.upgrade().filter(|conn| conn.ssh.0.rate() >= BULK) {
            conn.demand(0, &log);
            drop(conn);
            tokio::time::sleep(LOOK).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capacity_is_sampled_once_per_candidate() {
        let mut ways = vec![0, 1];
        let mut free = [false, true];
        assert!(prefer(&mut ways, |i| std::mem::take(&mut free[*i])));
        assert_eq!(ways, [1]);
        assert!(!prefer(&mut ways, |_| false));
        assert_eq!(ways, [1]);
    }

    /// The bytes of an inner connection are counted on the outer one as well,
    /// and are no upload of that one.
    #[test]
    fn an_upload_belongs_to_one_connection() {
        let (much, little) = (40 * BULK, BULK / 2);
        let rows: [(u64, &[u64], &[bool]); 7] = [
            (little, &[], &[false]),
            (much, &[], &[true]),
            (much, &[little, 0], &[true, false, false]),
            (much + little, &[much], &[false, true]),
            (2 * much, &[much, 0], &[true, true, false]),
            // Counted a moment apart.
            (much - 1, &[much], &[false, true]),
            (much + much / 10, &[much], &[false, true]),
        ];
        for (outer, inners, want) in rows {
            assert_eq!(heavy(outer, inners), want, "{outer} {inners:?}");
        }
    }
}
