//! A node's end of the channel on a road that any key reaches: one door for
//! each such road, so that no road has a rule of its own.

use std::path::PathBuf;
use std::sync::Arc;

use podssh_relay::e2e::ends;
use podssh_relay::identity::Identity;
use podssh_relay::reverse::routes::Grant;

/// The end of the node of `label` with the key `identity`, whose lines go to
/// `say`, and which routes each key may use: the keys of `allow` and the
/// members of its net, or with no `allow` the members alone; grants used
/// once (T-226), signed by the node's key or by its door's; the person of
/// `--ask` (T-638).
pub(crate) fn of(
    label: &str,
    identity: Arc<Identity>,
    allow: Option<PathBuf>,
    say: Arc<dyn Fn(String) + Send + Sync>,
) -> (ends::Node, Arc<Grant>) {
    let me = identity.public();
    let (admit, grant) = crate::net::admit::doors(allow.clone(), me, true);
    let node = podssh_relay::e2e::node(identity, admit, say, None, crate::node_ask::gate());
    (crate::grants::with(node, label, me, allow), grant)
}
