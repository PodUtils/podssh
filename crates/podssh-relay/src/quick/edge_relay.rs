//! The quick tunnel's relay leg (T-1158): for a node whose egress is TCP 80
//! and 443 alone, the edge's TCP port 7844 through the relay's forward road,
//! a road of the race after the others. The road is a dial (pod-core's
//! `Dial`: podssh-cli opens a forward session of the relay client to each
//! region, with its hosts, its token and its failover), then the edge's TLS
//! of [`super::edge`] over that stream, and the client of T-300 on it, as
//! the WARP leg does (`edge_warp`, feature `warp`).
//!
//! The relay ends a session at its caps (64 MiB both ways and 12 h on the
//! default relay), so the leg counts its bytes below the edge's TLS and its
//! age, under the budget of a forward session, and asks the node for a new
//! connection before a cap: the old one drains meanwhile (`keep`). The
//! relay's idle cut does not come: the node's HTTP/2 PING each 30 s is
//! payload to the relay.

use std::sync::Arc;
use std::time::Duration;

use pod_core::{Dial, Metered, Target};
use podssh_ws::Trust;
use tokio::sync::Notify;

use super::edge::{self, server_name, Edge, DIAL_LIMIT};
use super::roads::{Link, Road, Spend, Spent};
use super::serve::DRAIN;

/// The road's words, as the node's lines name it.
pub const ROAD: &str = "HTTP/2 through the relay";

/// How long the relay has to open its session to one region: a mint and the
/// failover of its hosts can come first, longer than a dial of TCP.
pub const OPEN_LIMIT: Duration = Duration::from_secs(30);

/// When the leg asks for its successor: at `bytes` both ways, or at `age`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Budget {
    pub bytes: u64,
    pub age: Duration,
}

impl Budget {
    /// The budget of a forward session at the relay that the process uses
    /// now, read once the dial's open took that relay's limits: 60 MiB and
    /// 11 h 30 min on the default relay, less under a smaller cap, more at
    /// the user's own relay that publishes more; `PODSSH_SESSION_BUDGET`
    /// lowers the bytes.
    pub fn of_the_process() -> Budget {
        let env = std::env::var(crate::relay::SESSION_BUDGET_ENV).ok();
        let bytes = crate::relay::byte_budget(env.as_deref());
        Budget { bytes, age: crate::relay::time_budget(&crate::pool::in_use()) }
    }

    /// The line of a spent budget: which of the two was spent, and its size.
    pub fn spent_words(&self, by_bytes: bool) -> String {
        match by_bytes {
            true => format!("the relay leg carried {} MiB, near the relay's cap of a session", self.bytes >> 20),
            false => format!("the relay leg was open {}, near the relay's cap of a session", hours(self.age)),
        }
    }
}

/// `age` in hours and minutes, as a line says it.
fn hours(age: Duration) -> String {
    let minutes = age.as_secs() / 60;
    match (minutes / 60, minutes % 60) {
        (0, m) => format!("{m} min"),
        (h, 0) => format!("{h} h"),
        (h, m) => format!("{h} h {m} min"),
    }
}

/// The spend of a leg of `budget`: at the notice of its bytes, or at its
/// age, whichever comes first; its connection then drains for [`DRAIN`], as
/// after the edge's GOAWAY.
pub fn spent(budget: Budget, bytes: Arc<Notify>) -> Spent {
    Box::pin(async move {
        let by_bytes = tokio::select! {
            () = bytes.notified() => true,
            () = tokio::time::sleep(budget.age) => false,
        };
        Spend { why: budget.spent_words(by_bytes), drain: DRAIN }
    })
}

/// A TLS connection to `edge` through `relay`, each region in turn, its
/// bytes counted against the budget that `budget` gives once the relay
/// opened; the failure of each region when none answers. The relay resolves
/// the region's name, as it dials it.
pub async fn connect(
    relay: &dyn Dial,
    edge: &Edge,
    trust: &Trust,
    budget: impl Fn() -> Budget,
) -> Result<Link, String> {
    let (mut failed, port) = (Vec::new(), edge.port);
    for region in &edge.regions {
        let deadline = tokio::time::Instant::now() + OPEN_LIMIT;
        let stream = match relay.dial(&Target::new(region, port), deadline).await {
            Ok(connected) => connected.io,
            Err(e) => {
                failed.push(format!("{region}:{port}: {}", e.chain()));
                continue;
            }
        };
        // Below the edge's TLS: the relay counts the bytes of its frames'
        // payload, which TLS's records are.
        let (budget, notice) = (budget(), Arc::new(Notify::new()));
        let metered = Metered::new(stream, budget.bytes, notice.clone());
        match podssh_ws::tls::connect_over(metered, server_name(), trust, DIAL_LIMIT).await {
            Ok(tls) => return Ok(Link::Bounded { io: Box::new(tls), spent: spent(budget, notice) }),
            Err(e) => failed.push(format!("{region}:{port}: {}", podssh_ws::text::said(&e))),
        }
    }
    Err(format!("no region of the edge answered through the relay: {}", failed.join("; ")))
}

/// The relay leg to `found` through `relay`: a road of the node's race, the
/// edge's trust read at its dial, the budget of the process's relay.
pub fn road(relay: Arc<dyn Dial>, found: Edge) -> Road {
    let dial = async move {
        let trust = edge::trust()?;
        connect(&*relay, &found, &trust, Budget::of_the_process).await
    };
    Road { name: ROAD, dial: Box::pin(dial) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::AsyncWriteExt;

    /// Each budget says what was spent, in a size that a reader takes in.
    #[test]
    fn the_words_of_a_spent_budget_name_what_was_spent() {
        let budget = |mib: u64, minutes: u64| Budget { bytes: mib << 20, age: Duration::from_secs(minutes * 60) };
        let cases = [
            (budget(60, 690), true, "carried 60 MiB"),
            (budget(28, 690), true, "carried 28 MiB"),
            (budget(60, 690), false, "open 11 h 30 min"),
            (budget(60, 720), false, "open 12 h"),
            (budget(60, 45), false, "open 45 min"),
        ];
        for (budget, by_bytes, said) in cases {
            let words = budget.spent_words(by_bytes);
            assert!(words.contains(said) && words.ends_with("near the relay's cap of a session"), "{words}");
        }
    }

    /// The leg is spent at its bytes, both ways together, before its age.
    #[tokio::test]
    async fn a_leg_is_spent_at_its_bytes() {
        let budget = Budget { bytes: 10, age: Duration::from_secs(3600) };
        let notice = Arc::new(Notify::new());
        let mut io = Metered::new(tokio::io::sink(), budget.bytes, notice.clone());
        let mut spend = spent(budget, notice);
        io.write_all(b"123456789").await.unwrap();
        let early = tokio::time::timeout(Duration::from_millis(50), &mut spend).await;
        assert!(early.is_err(), "spent at 9 of 10 bytes");
        io.write_all(b"0").await.unwrap();
        let spend = tokio::time::timeout(Duration::from_secs(5), spend).await.expect("spent at 10 bytes");
        assert!(spend.why.contains("carried 0 MiB") && spend.drain == DRAIN, "{spend:?}");
    }

    /// With no byte spent, the leg is spent at its age, on tokio's clock.
    #[tokio::test(start_paused = true)]
    async fn a_leg_is_spent_at_its_age() {
        let budget = Budget { bytes: 60 << 20, age: Duration::from_secs(690 * 60) };
        let mut spend = spent(budget, Arc::new(Notify::new()));
        let early = tokio::time::timeout(budget.age - Duration::from_secs(1), &mut spend).await;
        assert!(early.is_err(), "spent before its age");
        let spend = tokio::time::timeout(Duration::from_secs(2), spend).await.expect("spent at its age");
        assert!(spend.why.contains("open 11 h 30 min"), "{spend:?}");
    }
}
