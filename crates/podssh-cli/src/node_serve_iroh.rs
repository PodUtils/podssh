//! `podssh serve NAME --iroh` (T-1075): the node of `node_iroh` with no
//! TARGET, whose sessions podssh serve answers in this process on each of
//! its roads: the iroh road, the pair stored under NAME (or the one of
//! `--pair-file`) and, with `--derp`, the DERP road, under one keeper, so
//! that a session made on one road resumes on another. The roads' layer
//! names `keep.v1` where serve keeps shells (T-159), as on the other roads
//! of serve.

use std::io::Write;

use podssh_relay::session::{Settings, KEEP};

/// The iroh road's features with `keep.v1`, for serve NAME where it keeps
/// shells: the road's own, `pod_iroh::FEATURES`, then the one more.
const IROH_SHELL: &[&str] = &["replay.v1", "heartbeat.v1", KEEP];

/// The layer of the iroh road: with `keep.v1` where serve NAME keeps
/// shells, else the road's own features, as for any node and for chat.
pub(crate) fn settings() -> Settings {
    let features = match crate::node_serve::keeps() {
        true => IROH_SHELL,
        false => pod_iroh::FEATURES,
    };
    Settings { features, ..crate::layered::settings().off_the_pair() }
}

/// Serve NAME's roads until Ctrl-C or an upgrade (T-679), each session a
/// pipe to serve in this process.
pub(crate) async fn serve(ready: crate::node_iroh::Ready, err: &mut dyn Write) -> i32 {
    // serve's keys and roads read again on SIGHUP, which `serve reload NAME`
    // finds by the lock taken here (T-855, T-1076).
    let _hangups = crate::node_serve::hangups();
    let roads = crate::node_iroh::Roads {
        verb: "node",
        serving: format!("serving {}", crate::node_serve::SHOWN),
        after: " until Ctrl-C",
        handler: crate::node_serve::Sessions,
        open: crate::node_serve::pipe,
        routes: None,
    };
    let code = Box::pin(crate::node_iroh::serve(ready, roads, crate::node_upgrade::stop(), err)).await;
    crate::node_upgrade::or_finish(|| code).await
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The iroh road's layer of serve names each feature of the road and
    /// `keep.v1`, and nothing else.
    #[test]
    fn the_iroh_layer_of_serve_is_the_road_s_features_and_keep() {
        assert_eq!(&IROH_SHELL[..pod_iroh::FEATURES.len()], pod_iroh::FEATURES);
        assert_eq!(IROH_SHELL.len(), pod_iroh::FEATURES.len() + 1);
    }
}
