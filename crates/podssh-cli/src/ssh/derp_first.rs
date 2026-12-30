//! A fleet search normally closes the home connection on its way to the next
//! server. Keep home during a cold login so a node returning there costs no
//! second public-server login. At most one fallback connection is open.

use std::sync::Arc;
use std::time::Duration;

use super::derp::wait::Bound;
use super::road_link::Road;
use pod_core::Class;
use podssh_relay::derp::{Dialer, Server};

pub(super) struct Search {
    home: Arc<Dialer>,
    others: Arc<Dialer>,
}

impl Search {
    pub(super) fn new(
        servers: &[Server],
        make: impl Fn(&[Server]) -> Result<Dialer, String>,
    ) -> Result<Option<Self>, String> {
        let [home, tail @ ..] = servers else { return Ok(None) };
        if tail.is_empty() {
            return Ok(None);
        }
        Ok(Some(Self { home: Arc::new(make(std::slice::from_ref(home))?), others: Arc::new(make(tail)?) }))
    }

    pub(super) async fn link(&self, bound: Bound, again: bool) -> Result<Road, String> {
        let start = tokio::time::Instant::now();
        let home = match self.home.link_within(bound.limit).await {
            Ok(link) => {
                self.others.close().await;
                return Ok(Road::ColdDerp { link, _socket: Close(self.home.clone()) });
            }
            Err(e) if e.class == Class::Unavailable => podssh_ws::text::said(&e),
            Err(e) => return Err(bound.tagged(e.class, podssh_ws::text::said(&e))),
        };
        let left = bound.limit.saturating_sub(start.elapsed());
        // Only the fallback that stayed connected is needed beside home on a retry.
        let limit = if again { left.min(Duration::from_secs(5)) } else { left };
        match self.others.link_within(limit).await {
            Ok(link) => {
                self.home.close().await;
                Ok(Road::ColdDerp { link, _socket: Close(self.others.clone()) })
            }
            Err(e) if e.class == Class::Timeout => Err(bound.expired(&self.home.servers()[0])),
            Err(e) => {
                let line = podssh_ws::text::said(&e);
                match line.strip_prefix("no link to the node: ") {
                    Some(misses) => Err(format!("{home}; {misses}")),
                    None => Err(line),
                }
            }
        }
    }

    pub(super) async fn close(&self) {
        self.home.close().await;
        self.others.close().await;
    }
}

/// A cold fleet socket belongs to the first link. Release it when that link
/// retires, including on a move while another link already carries the session.
pub struct Close(Arc<Dialer>);

impl Drop for Close {
    fn drop(&mut self) {
        let dialer = self.0.clone();
        tokio::spawn(async move {
            dialer.close().await;
        });
    }
}

impl Drop for Search {
    fn drop(&mut self) {
        // Cancellation of a dial can discard the race before its orderly close.
        drop(Close(self.home.clone()));
        drop(Close(self.others.clone()));
    }
}
