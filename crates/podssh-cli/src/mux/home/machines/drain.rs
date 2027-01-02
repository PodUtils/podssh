//! The end of one machine, so that whoever asked for it knows what can still
//! run there: no command goes out from its first step on, and its connection
//! stays until each one that was sent is over, or the time is.

use std::sync::PoisonError;

use crate::mux::engine::gate;

use super::{Arc, Duration, Instant, Left, Machines, Sent, Served, GOODBYE};

/// How often the end of another drain is looked for.
const LOOK: Duration = Duration::from_millis(50);

/// Counts one drain of a machine while it lives.
struct Drains<'a> {
    of: &'a Machines,
    name: String,
}

impl Drop for Drains<'_> {
    fn drop(&mut self) {
        if let Some(served) = self.of.all().get_mut(&self.name) {
            served.draining -= 1;
        }
    }
}

impl Machines {
    /// End the machine `name` of the registry: what is left of its commands
    /// at `until`, or once all are over. Nothing is sent to it from the first
    /// step on.
    pub async fn drain(&self, name: &str, until: Instant) -> Left {
        let found = |served: &mut Served| {
            served.draining += 1;
            (served.sent.clone(), served.warm.clone())
        };
        // A reload can remove this name. Its snapshot must be visible
        // before a drain can find the name missing.
        let turn = self.turn.lock().await;
        let found = self.all().get_mut(name).map(found);
        drop(turn);
        let Some((sent, warm)) = found else { return Left::default() };
        self.log.say(&format!("{name}: takes nothing any more, and ends"));
        let drains = Drains { of: self, name: name.to_string() };
        sent.shut();
        if let Ok(warm) = &warm {
            warm.shut().await;
        }
        sent.settled(until).await;
        sent.written().await;
        let left = sent.left();

        let mine = |served: &Served| served.draining == 0 && Arc::ptr_eq(&served.sent, &sent);
        let turn = self.turn.lock().await;
        drop(drains);
        let ended = {
            let mut all = self.all();
            if all.get(name).is_some_and(mine) {
                all.remove(name)
            } else {
                None
            }
        };
        drop(turn);
        // A fault may have started it again since.
        if let Some(Ok(warm)) = ended.map(|served| served.warm.clone()) {
            let _ = tokio::time::timeout(GOODBYE, tokio::spawn(async move { warm.end().await })).await;
        }
        left
    }

    /// Whether a tunnel stands that is no machine's whose time is over.
    pub fn stands(&self) -> bool {
        let now = std::time::SystemTime::now();
        let ended = |served: &Served| gate::expired(served.machine.settings.valid_until, now);
        self.all().values().any(|served| !served.tunnels.is_empty() && !ended(served))
    }

    /// The commands, the streams and the clients that wait, of all.
    pub fn busy(&self) -> usize {
        self.warms().iter().map(|warm| warm.busy()).sum()
    }

    /// Wait out only the commands when the home was deleted.
    pub async fn finish(&self) {
        self.retire();
        futures_util::future::join_all(self.warms().iter().map(|warm| warm.finish())).await;
        self.end().await;
    }

    /// Until no drain waits here.
    pub async fn drained(&self) {
        while self.all().values().any(|served| served.draining > 0) {
            tokio::time::sleep(LOOK).await;
        }
    }

    /// What this process cannot say the end of, for each machine.
    pub fn left(&self) -> Vec<(String, Left)> {
        let mut all: Vec<_> = self.all().iter().map(|(name, served)| (name.clone(), served.sent.left())).collect();
        let before = self.before.lock().unwrap_or_else(PoisonError::into_inner);
        all.extend(before.iter().map(|(name, left)| (name.clone(), left.clone())));
        all.retain(|(_, left)| !left.is_empty());
        all
    }

    /// Keep what `sent` cannot say the end of, for the next drain of `name`.
    pub(super) fn keep_left(&self, name: &str, sent: &Sent) {
        let left = sent.left();
        if !left.is_empty() {
            self.inherit(name, left);
        }
    }

    /// The process before this one ended, and left `left` of `name`.
    pub fn inherit(&self, name: &str, mut left: Left) {
        // Its observer is gone. A previous acknowledgement survives, but
        // none of these connections can still vouch for a running command.
        for row in &mut left.rows {
            row.running = false;
        }
        self.before.lock().unwrap_or_else(PoisonError::into_inner).entry(name.to_string()).or_default().add(left);
    }

    /// The process before this one ended with no word of what it had sent.
    pub fn inherit_unnamed(&self) {
        let names: Vec<String> = self.all().keys().cloned().collect();
        names.iter().for_each(|name| self.inherit(name, Left::unnamed(1)));
    }

    /// What [`Machines::inherit`] kept of `name`, once.
    pub fn inherited(&self, name: &str) -> Left {
        self.before.lock().unwrap_or_else(PoisonError::into_inner).remove(name).unwrap_or_default()
    }
}
