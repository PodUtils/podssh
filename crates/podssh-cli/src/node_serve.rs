//! `podssh serve NAME` (T-107, Approach item 5): a node of the pair NAME on
//! the relay's road whose sessions podssh's own SSH server answers in this
//! process, with no TARGET and no listener: each session is one end of a
//! pipe, and serve speaks SSH on the other end, with the keys, the host key
//! and the settings of the command line. An operator reaches it as any
//! node (`podssh ssh node://NAME`, `podssh cp`), so a host that has no
//! sshd and may not listen gives a shell and its files through the relay.
//! Also the runner of a node whose sessions are pipes in this process
//! ([`with_handler`]), which UDP's flows share. Where serve keeps shells
//! (T-159), its layer names `keep.v1`. The DERP road, the iroh road and the
//! quick tunnel, a named one of `--tunnel-token-file` too, carry its
//! sessions as well (T-1075), alone or several at once: [`pipe`] opens one
//! where a road opens its target by a closure.

use std::sync::{Arc, OnceLock};

use crate::net::door::E2e;
use podssh_relay::e2e::ends::Node;
use podssh_relay::quick::api;
use podssh_relay::reverse::{self, Exit, Handler, Layered, NodeConfig, Opening, SessionId};
use podssh_relay::session::handover::Movable;
use podssh_relay::session::pipe::{pair, Pipe};
use podssh_ssh::russh::keys::PrivateKey;
use podssh_ssh::server::{Control, Keys, Settings};

use crate::node_upgrade as upgrade;
use crate::serve_cycle::pair_runs as runs;

/// Each direction of the pipe between a session and serve.
const PIPE: usize = 256 * 1024;

/// How the first line names what the node serves.
pub(crate) const SHOWN: &str = "podssh serve, in this process";

/// What serve answers each session with.
pub(crate) struct Served {
    pub key: PrivateKey,
    pub keys: Keys,
    pub settings: Arc<Settings>,
    pub control: Control,
    /// Where the keys come from, read again on SIGHUP (T-855).
    pub sources: crate::serve_keys::Sources,
}

static SERVED: OnceLock<Served> = OnceLock::new();

/// The named tunnel of `serve NAME --tunnel-token-file` (T-1075), read
/// before the host key; the quick tunnel's road registers it in place of a
/// new quick tunnel.
static NAMED: OnceLock<api::Tunnel> = OnceLock::new();

/// Keep the named tunnel of serve's token; one for a process.
pub(crate) fn name_tunnel(tunnel: api::Tunnel) {
    let _ = NAMED.set(tunnel);
}

/// The named tunnel of serve's token, when there is one: a copy for each
/// start of the road. A process restart reads the token file anew.
pub(crate) fn named() -> Option<api::Tunnel> {
    let kept = NAMED.get()?;
    let (hostname, account_tag) = (kept.hostname.clone(), kept.account_tag.clone());
    Some(api::Tunnel { id: kept.id, hostname, account_tag, secret: kept.secret.clone() })
}

/// The server of this process's node; `false` when one was set already.
pub(crate) fn set(served: Served) -> bool {
    SERVED.set(served).is_ok()
}

/// Whether this process's node is `podssh serve NAME`.
pub(crate) fn serving() -> bool {
    SERVED.get().is_some()
}

/// Whether this process's node is `podssh serve NAME` and keeps shells
/// (T-159): its layer then names `keep.v1`, which `~d` and `--attach` need.
pub(crate) fn keeps() -> bool {
    SERVED.get().is_some_and(|s| !s.settings.keep_lease.is_zero())
}

/// The layer's settings of this process's node: `keep.v1` named where serve
/// keeps shells, else those of any node.
pub(crate) fn layer() -> podssh_relay::session::Settings {
    if keeps() {
        crate::layered::ssh_settings()
    } else {
        crate::layered::settings()
    }
}

/// SIGHUP reads serve's keys again while the guard lives (T-855), then
/// cycles each road whose pair or token changed (`serve_cycle`); nothing for
/// a node of another kind. Called in the node's runtime by each road's
/// runner (the relay's, DERP's, iroh's, a tunnel's), as an uncaught SIGHUP
/// ends the process. Once SIGHUP is caught, serve NAME holds the lock by
/// which `podssh serve reload NAME` finds it (T-1076).
pub(crate) fn hangups() -> crate::serve_keys::Hangups {
    match SERVED.get() {
        Some(s) => {
            let hangups = crate::serve_keys::Hangups::start(
                s.sources.clone(),
                s.keys.clone(),
                s.control.clone(),
                s.settings.revoke_ends_sessions,
            );
            if hangups.caught() {
                crate::serve_reload::enter();
            }
            hangups
        }
        None => crate::serve_keys::Hangups::none(),
    }
}

/// What `podssh serve NAME` says of a door that is the pair's connect
/// token alone: serve has no TARGET, no `--allow` and no `--carrier`; its
/// own logins guard each session (T-869).
const SERVE_DOOR: &str = "whoever holds the pair's connect token reaches this node's door, and podssh serve in this \
                          process answers each session there: its authorized keys alone guard each login";

/// The line of a node whose door is the pair's connect token alone:
/// serve's own where this process's node is `podssh serve NAME`, else
/// `other`, the line of a node with a TARGET.
pub(crate) fn open_door(other: &'static str) -> &'static str {
    door_of(serving(), other)
}

fn door_of(serving: bool, other: &'static str) -> &'static str {
    if serving {
        SERVE_DOOR
    } else {
        other
    }
}

/// Each session: one end of a pipe, whose other end serve answers.
pub(crate) struct Sessions;

impl Handler for Sessions {
    type Stream = Pipe;

    fn open(&self, _id: SessionId) -> Opening<Pipe> {
        let opened = served_pipe();
        Box::pin(async move { opened })
    }
}

/// One session's pipe, for a road that opens its target by a closure (the
/// DERP road's, T-1075), as [`Sessions`] opens one.
pub(crate) async fn pipe() -> Result<Pipe, String> {
    served_pipe()
}

/// One end of a new pipe, whose other end serve answers on a task of the
/// runtime that this is called in. Called while the end-to-end channel
/// opens the session's target, so that the key it proved may log in by a
/// rule `ssh` of the net's policy (T-1228); with no channel, keys alone.
fn served_pipe() -> Result<Pipe, String> {
    let Some(served) = SERVED.get() else {
        return Err("podssh serve: no server in this process".to_string());
    };
    let (near, far) = pair(PIPE);
    let (key, keys) = (served.key.clone(), served.keys.clone());
    let (settings, control) = (served.settings.clone(), served.control.clone());
    // Read here: the channel's keys are a task-local of this open, which
    // serve's spawned task would not see.
    let by_net = crate::net::login::by_channel().and_then(crate::net::login::lost);
    tokio::spawn(async move {
        let ended = match by_net {
            Some((net, lost)) => {
                let far = crate::net::door::until::Until::new(far, async move {
                    podssh_ssh::err_line!("podssh serve: {}", lost.await);
                });
                podssh_ssh::server::serve_by_channel(far, key, keys, settings, control, net).await
            }
            None => podssh_ssh::server::serve_under(far, key, keys, settings, control).await,
        };
        if let Err(why) = ended {
            podssh_ssh::err_line!("podssh serve: a session ended: {why}");
        }
    });
    Ok(near)
}

/// Run the node with `inner` opening each session's target, as the TCP
/// target's arms of `node.rs` do: at `open` with no layer, or after the
/// layer's handshake, with the channel above the layer. Its targets are
/// pipes in this process, which an upgrade cannot move (T-668). A reload
/// whose pair changed cycles the run onto the new pair (T-1076,
/// `serve_cycle`); with `--plain`, which has no layer, its sessions end.
pub(crate) async fn with_handler<H>(config: &mut NodeConfig<'_>, inner: H, plain: bool, channel: Option<Node>) -> Exit
where
    H: Handler,
    H::Stream: Movable,
{
    let settings = layer();
    let budget = reverse::layered::NODE_BUDGET;
    let (stop, deadline) = (crate::node_window::stop, settings.resume_deadline);
    match (plain, channel) {
        (true, None) => Box::pin(runs(config, Arc::new(inner), stop)).await,
        (true, Some(node)) => Box::pin(runs(config, Arc::new(E2e::new(inner, node)), stop)).await,
        (false, None) => {
            let handler = Arc::new(Layered::with_keeper(inner, settings, budget, upgrade::pipe_keeper(deadline)));
            Box::pin(runs(config, handler, stop)).await
        }
        (false, Some(node)) => {
            let keeper = upgrade::channel_keeper(&node, deadline);
            let handler = Arc::new(Layered::with_keeper(E2e::new(inner, node), settings, budget, keeper));
            Box::pin(runs(config, handler, stop)).await
        }
    }
}

/// `podssh serve NAME`'s pair, looked at before the host key is made
/// (T-1043): the node's refusal when no usable pair is stored under NAME and
/// no road that carries serve's sessions with no pair serves it: the DERP
/// road, asked or unasked (Q50), the iroh road, or a tunnel of Cloudflare's
/// (T-1075); a pair file is the node's to read. The tunnels of Q78 are not counted: they
/// dial a TARGET, which serve has not. `None` when the node may go on; a
/// check that cannot be made is the node's own to say.
pub(crate) fn no_road(node: &crate::node::NodeArgs) -> Option<crate::relay_settings::Refusal> {
    if node.derp || node.iroh || node.quick_tunnel || node.pair_file.is_some() {
        return None;
    }
    let name = node.name.as_deref()?;
    let checked = crate::pairs::check_label(name).and_then(|()| crate::pairs::stored(name).map(|_| ()));
    let refusal = checked.err()?;
    let derp = !matches!(crate::node_derp::unasked(node), Ok(None));
    (!derp).then_some(refusal)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// serve NAME's line names what it serves, and no flag that it lacks;
    /// a node with a TARGET keeps its own line.
    #[test]
    fn the_door_line_of_serve_names_serve_and_no_target() {
        let other = "warning: ... reaches TARGET ...";
        let line = door_of(true, other);
        for absent in ["TARGET", "--allow", "--carrier"] {
            assert!(!line.contains(absent), "{absent}: {line}");
        }
        assert!(line.contains("podssh serve") && line.contains("authorized keys"), "{line}");
        assert_eq!(door_of(false, other), other);
    }
}
