//! The door of a node of the iroh road (T-163): its key, and who may
//! connect, said as the node starts and read again for each connection. In
//! a file of its own, so that `node_iroh` stays short.

use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use iroh::{PublicKey, SecretKey};
use pod_iroh::keys::{self, Place};
use podssh_relay::identity::allow;
use podssh_relay::identity::PublicKey as IdentityKey;
use podssh_relay::session::OsEntropy;

use crate::net::door;
use crate::net::stays::Stays;
use crate::relay_settings::Refusal;

/// The node's key at `place`. A node's key for this run only is the same
/// across its upgrade in place, as its ticket names it (T-679); `podssh chat`
/// loads its own as before.
pub(crate) fn key(place: &Place, node: bool) -> Result<keys::Key, Refusal> {
    if !node {
        let key = crate::iroh_way::load_key(place, &mut OsEntropy)
            .map_err(|why| Refusal::config(format!("the node's key: {why}")))?;
        if let Some(path) = &key.path {
            crate::net::latch::know(&key.identity.public(), path);
        }
        return Ok(key);
    }
    let key = crate::node_upgrade::parts::node_key(place)?;
    let secret = SecretKey::from_bytes(&key.identity.seed());
    Ok(keys::Key { secret, identity: key.identity, path: key.path, made: key.made })
}

/// Who may connect, as the node starts.
pub(crate) fn who_may(allow: Option<&std::path::Path>) -> String {
    let Some(path) = allow else {
        return "no client may connect over the iroh road: --allow FILE names the client keys that may, one on each line".into();
    };
    // podssh's grammar of a key, as the relay's road reads the same file
    // (T-938): pod-iroh's list reads a key in one word.
    match allow::read(path) {
        Ok(list) if list.bad_lines().is_empty() => {
            format!("{} client keys may connect ({})", list.len(), path.display())
        }
        Ok(list) => format!(
            "{} client keys may connect ({}); {}",
            list.len(),
            path.display(),
            crate::allow_said::marked(path, list.bad_lines())
        ),
        Err(why) => format!("no client may connect yet: {why}"),
    }
}

/// How long after a change of the door a question about a key that is in is
/// one about its open sessions.
const AFTER: Duration = Duration::from_secs(1);
/// The connections of a key that the door remembers, so that each is said once.
const TASKS: usize = 64;

/// Who may connect over the iroh road. The road asks for each connection, for
/// each stream on it, and again when a list changed (T-1319), and does not say
/// which: a question of a task that was not heard yet is a new connection.
pub(crate) struct Gate {
    allow: Option<PathBuf>,
    me: IdentityKey,
    /// The end-to-end channel asks for each session after this door.
    channel: bool,
    stays: Stays,
    say: Box<dyn Fn(String) + Send + Sync>,
    /// The keys that are in, and the tasks that asked for each.
    known: Mutex<HashMap<PublicKey, VecDeque<Option<tokio::task::Id>>>>,
    /// The change of the door whose end of sessions was said, for each key.
    ended: Mutex<HashMap<PublicKey, Instant>>,
}

impl Gate {
    pub(crate) fn new(
        allow: Option<PathBuf>,
        me: IdentityKey,
        channel: bool,
        say: impl Fn(String) + Send + Sync + 'static,
    ) -> Gate {
        let stays = Stays::new(me, allow.clone());
        Gate { allow, me, channel, stays, say: Box::new(say), known: Mutex::default(), ended: Mutex::default() }
    }

    /// Whether the client `key` may connect: the allowlist is read again for
    /// each connection, so a key added counts at once. A refusal is said with
    /// the key, which is the line to add.
    pub(crate) fn admits(&self, key: &PublicKey) -> bool {
        let shown = keys::fingerprint(key);
        let changed = door::changed_at().filter(|at| at.elapsed() < AFTER);
        // Read before the lock: a slow file holds no other key's question.
        let open = changed.is_some() && self.known().contains_key(key);
        let judged = self.judge(key, open);
        let mut known = self.known();
        match judged {
            Ok(by) => {
                let (task, was) = (tokio::task::try_id(), known.contains_key(key));
                let tasks = known.entry(*key).or_default();
                if tasks.contains(&task) {
                    return true;
                }
                tasks.push_back(task);
                if tasks.len() > TASKS {
                    tasks.pop_front();
                }
                if !(was && changed.is_some()) {
                    (self.say)(format!("the client key {shown} connected{by}"));
                }
                true
            }
            Err(why) => {
                match changed.filter(|_| known.contains_key(key)) {
                    // The channel says the end of each session itself.
                    Some(_) if self.channel => {}
                    Some(at) => {
                        let mut ended = self.ended.lock().unwrap_or_else(PoisonError::into_inner);
                        if ended.insert(*key, at) != Some(at) {
                            (self.say)(format!("ended the open sessions of the client key {shown}: {why}"));
                        }
                    }
                    None => {
                        known.remove(key);
                        (self.say)(format!("refused the client key {shown}: {why}"));
                    }
                }
                false
            }
        }
    }

    fn known(&self) -> MutexGuard<'_, HashMap<PublicKey, VecDeque<Option<tokio::task::Id>>>> {
        self.known.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// By what `key` may connect, for the line, or why not. A list that
    /// cannot be read now ends no connection of a key on the last good one;
    /// the channel, or [`Gate::opens`], lets no new session in by that. For
    /// what is `open`, a net that only lets nobody new in ends nothing either.
    fn judge(&self, key: &PublicKey, open: bool) -> Result<&'static str, String> {
        let peer = keys::identity_key(key);
        if crate::net::admit::lets_in(&self.me, &peer) {
            return Ok(", a member of the net");
        }
        let why = match self.allow.as_deref().map(|path| (path, allow::read(path))) {
            None => "no --allow file".to_string(),
            Some((path, Ok(list))) => {
                // A re-read that finds new lines that are not keys says them (T-1025).
                if let Some(line) = crate::allow_said::seen(path, list.bad_lines()) {
                    (self.say)(line);
                }
                if list.admits(&peer) {
                    door::saw_allow(path);
                    return Ok("");
                }
                format!("it is not in {}", path.display())
            }
            Some((_, Err(why))) => why,
        };
        match (self.channel || self.fault() || (open && net_shut())) && self.stays.names(&peer) {
            true => Ok(""),
            false => Err(why),
        }
    }

    /// Whether a list that was read in this run does not read now.
    fn fault(&self) -> bool {
        let allow = self.allow.as_deref().is_some_and(|path| !matches!(door::keys(path), Ok(Some(_))));
        let net = door::net_was().is_some() && !matches!(crate::net::store::door_of(&self.me), Ok(Some(_)));
        allow || net
    }

    /// Whether a new session may open where no channel asks for its key.
    pub(crate) fn opens(&self) -> Result<(), String> {
        match self.channel || !self.fault() {
            true => Ok(()),
            false => Err("the node cannot read a list of its door now, so it takes no new session".into()),
        }
    }
}

/// Whether the net lets nobody new in though its document reads: it ended, or
/// the copy of `--net-url` is too old. Its members' open sessions go on.
fn net_shut() -> bool {
    let ended = |held: &crate::net::store::Held| held.signed.doc.expires <= crate::net::now();
    crate::net::remote::door_closed().is_some() || door::net_was().is_some_and(|held| ended(&held))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each key of this road, a node's and that of `podssh chat`, has its file
    /// of the net beside it.
    #[test]
    fn each_key_of_the_road_keeps_its_net() {
        for (node, seed) in [(true, "e1"), (false, "e2")] {
            let dir = std::env::temp_dir().join(format!("podssh-iroh-net-{seed}-{}", std::process::id()));
            podssh_relay::cache::private_dir(&dir).unwrap();
            let file = dir.join("lab.key");
            assert!(podssh_relay::cache::create_private(&file, format!("{}\n", seed.repeat(32)).as_bytes()).unwrap());
            let key = key(&Place::File(file), node).unwrap();
            crate::net::latch::note_some(&key.identity.public());
            assert!(dir.join("lab.key.net").exists(), "node: {node}");
            let _ = std::fs::remove_dir_all(&dir);
        }
    }
}
