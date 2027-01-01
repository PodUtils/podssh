//! The opening lines of a node (T-1377): `starting ...` at once, with the
//! roads that it tries, and `serving ...` once the first one stands, as a
//! script connects to the node after that word. Then `ready:`, each road.

use std::collections::BTreeMap;
use std::sync::MutexGuard;

use super::{Road, FALLBACKS};

/// Makes the line `serving ...` as it is said: a quick tunnel has its name
/// only then.
pub(crate) type Serving = Box<dyn FnOnce() -> String + Send>;

/// The line of a start, of what `serving` says of it and the roads it tries.
pub(crate) fn starting(serving: &str, roads: &str) -> String {
    match serving.strip_prefix("serving ") {
        Some(target) => format!("starting {target} over {roads}"),
        None => format!("starting over {roads}"),
    }
}

impl super::Start {
    /// With the line that the first road that stands says.
    pub fn with_serving(self, line: Serving) -> Self {
        self.roads().serving = Some(line);
        self
    }

    /// The server of the road `name` took the node: `serving` is said once,
    /// before the ticket and the road's own line `online`. A failure of its
    /// earlier try ends the start no more.
    pub fn serves(&self, name: &str) {
        let mut roads = self.roads();
        if let Some(road) = roads.each.get_mut(name) {
            road.failed = None;
        }
        if !roads.ready {
            self.end.send_replace(None);
        }
        self.say_serving(&mut roads);
    }

    pub(super) fn say_serving(&self, roads: &mut MutexGuard<'_, super::Roads>) {
        if let Some(line) = roads.serving.take() {
            (self.say)(line());
        }
    }
}

/// Each road and how it stands; the reasons shown count as said.
pub(super) fn snapshot(each: &mut BTreeMap<&'static str, Road>) -> String {
    let shown = each.iter_mut().filter(|(name, road)| road.up || !FALLBACKS.contains(name));
    let words = shown.map(|(name, road)| match (road.up, road.ended, &road.why) {
        (true, ..) => format!("{name} online"),
        (_, true, why) => format!("{name} ended ({})", why.as_deref().unwrap_or("no reason")),
        (_, _, Some(why)) => {
            road.told = true;
            format!("{name} connecting ({why})")
        }
        _ => format!("{name} connecting (first attempt in progress)"),
    });
    words.collect::<Vec<_>>().join(", ")
}

#[cfg(test)]
mod tests {
    use podssh_relay::reverse::Exit;

    use super::super::tests::{end, said, start};
    use crate::node_health::{DERP, PAIR, TUNNEL};

    /// A script connects after `serving`: it comes with the first road that
    /// stands, once, and never at a start that ends for want of one.
    #[tokio::test(start_paused = true)]
    async fn serving_is_said_with_the_first_road_and_never_by_a_start_that_ends() {
        let with = |roads: &[&'static str]| {
            let (start, lines) = start(roads);
            (start.with_serving(Box::new(|| "serving it".into())), lines)
        };
        let (node, lines) = with(&[PAIR, DERP]);
        node.failed(DERP, 69, "no server");
        assert_eq!(said(&lines), ["derp does not stand yet: no server"]);
        node.change(PAIR, true, "online: a");
        assert_eq!(said(&lines), ["serving it", "ready: derp connecting (no server), pair online", "online: a"]);
        node.change(PAIR, false, "cut");
        node.change(DERP, true, "online at derp");
        node.serves(DERP);
        assert_eq!(said(&lines), ["pair lost: cut", "online at derp"]);
        // The ticket goes between the two, and a pair that is late meanwhile ends nothing.
        let (node, lines) = with(&[PAIR, DERP]);
        node.failed(DERP, 69, "no server");
        node.serves(DERP);
        assert_eq!(end(&node).await, None);
        node.change(DERP, true, "online at derp");
        let all = said(&lines);
        assert_eq!((all[1].as_str(), all.last().unwrap().as_str()), ("serving it", "online at derp"), "{all:?}");
        let (node, lines) = with(&[PAIR, DERP, TUNNEL]);
        node.failed(DERP, 69, "no server");
        node.failed(TUNNEL, 75, "not now");
        node.pair_ended("lab", Exit::PairExpired);
        assert_eq!(end(&node).await.unwrap().0, 69);
        assert!(!said(&lines).iter().any(|line| line.starts_with("serving")));
    }
}
