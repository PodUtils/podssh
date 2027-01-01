//! What `--install` checks of who may come in, before it writes anything
//! (T-1412): the service must have the door that this run would have. A
//! file that the door is read from and that the service would not find, and
//! a road that needs a door where the node has none, refuse the install in
//! the words of the run; the notes say the door that the service has.

use std::path::{Path, PathBuf};

use super::system::Account;
use super::{env, Target};
use crate::net::latch;
use crate::net::store::{self, Place};
use crate::node::NodeArgs;
use crate::relay_settings::Refusal;
use crate::settings::{Defaults, SETTINGS_ENV};

/// The settings and the variables that name the net, as the service of
/// `target` will read them. `flags` holds the net's flags: with a URL, the
/// first fetch makes the file of `PODSSH_NET`.
pub(super) fn sources(flags: &NodeArgs, target: &Target, notes: &mut Vec<String>) -> Result<(), Refusal> {
    let settings = crate::settings::here();
    settings.check()?;
    env::fits()?;
    let by_url = flags.net_url.is_some() || settings.net_url.is_some();
    match store::place().map_err(Refusal::config)? {
        Place::File(path) if !by_url && std::fs::symlink_metadata(&path).is_err() => {
            return Err(Refusal::config(format!("{} names {}, and no such file is here", store::ENV, path.display())));
        }
        _ => {}
    }
    let Target::System(account) = target else {
        // Read as the service will read it: one that fails now shuts it.
        return match store::door() {
            Err(why) if !by_url => Err(Refusal::config(format!("the net's document: {why}"))),
            _ => Ok(()),
        };
    };
    for (name, path) in env::files_here() {
        if path.starts_with("/root") && !account.home.starts_with("/root") {
            let (path, user) = (path.display(), &account.user);
            return Err(Refusal::config(format!("{name} names {path}, in the home of root, which {user} cannot read")));
        }
    }
    if let Ok(Place::File(path)) = store::place() {
        if std::fs::metadata(&path).is_ok() && !owns(account, &path) {
            let (path, user) = (path.display(), &account.user);
            let why = format!("{} names {path}, which is not {user}'s: podssh reads a net of its own user", store::ENV);
            return Err(Refusal::config(format!("{why}, so give {user} the file")));
        }
        if let Some(dir) = path.parent().filter(|dir| !owns(account, dir)) {
            if by_url {
                let (name, dir, user) = (store::ENV, dir.display(), &account.user);
                let why = format!("{name}: {dir} is not {user}'s, who keeps the document of --net-url there");
                return Err(Refusal::config(why));
            }
            notes.push(format!(
                "{} is not {}'s, so this node reads the net there and keeps no newer document that a member brings: \
                 replace the file yourself (podssh net take)",
                dir.display(),
                account.user
            ));
        }
    }
    let given = settings_given();
    match others_settings(settings, account, given, flags.net_url.is_some()) {
        Some(Ok(note)) => notes.push(note),
        Some(Err(refusal)) => return Err(refusal),
        None => {}
    }
    Ok(())
}

/// The settings that this shell's user keeps at a usual place, which a unit
/// that runs as `account` does not read: a note, or a refusal when they name
/// the net of the node and no flag does. `given`: a variable names them,
/// which the unit keeps.
pub(super) fn others_settings(
    settings: &Defaults,
    account: &Account,
    given: bool,
    by_flag: bool,
) -> Option<Result<String, Refusal>> {
    let path = settings.path.as_deref().filter(|_| !given)?;
    let theirs = account.config_dir().join("settings");
    // The file beside the binary is each user's.
    if path == theirs || path.file_name().is_some_and(|name| name == crate::settings::BESIDE_BINARY) {
        return None;
    }
    let (path, user, theirs) = (path.display(), &account.user, theirs.display());
    if settings.net_url.is_some() && !by_flag {
        return Some(Err(Refusal::config(format!(
            "NetUrl of {path} names this node's net, and the unit reads the settings of {user}, {theirs}: give \
             --net-url and --net-owner, or put NetUrl and NetOwner there and run this with {SETTINGS_ENV}=none"
        ))));
    }
    Some(Ok(format!("the settings of {path} are not {user}'s: the unit reads {theirs}")))
}

/// Whether a variable of this run names the settings.
fn settings_given() -> bool {
    std::env::var_os(SETTINGS_ENV).is_some_and(|v| !v.is_empty())
}

/// [`pinned_settings`] of this process; `by_flag`: a flag names the net.
pub(super) fn pin(by_flag: bool) -> Option<PathBuf> {
    pinned_settings(crate::settings::here(), by_flag, settings_given())
}

/// The settings file that names this node's net, for the file of variables
/// of this user's service: named there, a file that goes later is a fault of
/// the service's start, never a node with no net.
pub(super) fn pinned_settings(settings: &Defaults, by_flag: bool, given: bool) -> Option<PathBuf> {
    (settings.net_url.is_some() && !by_flag && !given).then(|| settings.path.clone()).flatten()
}

/// The flag of the road of `args` that lets in by the node's own door
/// alone: `--allow`, or the net's members (`node_derp::door_of`).
pub(super) fn guarded_road(args: &NodeArgs, frp: bool) -> Option<&'static str> {
    [
        (args.derp, "--derp"),
        (args.gsr, "--gsr"),
        (args.quick_tunnel, "--quick-tunnel"),
        (frp, "--frp"),
        (args.tunnel_asked(), "the tunnel's road"),
    ]
    .into_iter()
    .find_map(|(on, flag)| on.then_some(flag))
}

/// The door of the service of NAME: said in `notes`, or refused where its
/// road needs one and the run would end with 64 at each start.
pub(super) fn check(
    args: &NodeArgs,
    name: &str,
    frp: bool,
    target: &Target,
    notes: &mut Vec<String>,
) -> Result<(), Refusal> {
    // A visitor of a published site has no key; with no channel there is none.
    // The iroh road says its own as it starts: with neither, nobody comes in.
    if args.publish_tls.is_some() || args.no_e2e || args.iroh {
        return Ok(());
    }
    let flags = crate::node::key_flags(args)?;
    if flags.allow.is_some() {
        return Ok(());
    }
    let road = guarded_road(args, frp);
    if args.net_url.is_some() || crate::settings::here().net_url.is_some() {
        notes.push("its door is the net of its URL: with no copy of it, nobody comes in".to_string());
        return Ok(());
    }
    if let Target::System(account) = target {
        // The key and the net are USER's, which root does not read.
        let named = matches!(store::place(), Ok(Place::File(_)));
        let there = |file: &Path| std::fs::symlink_metadata(file).is_ok();
        let kept = match &flags.key {
            Some(key) => format!("{key}{}", latch::SUFFIX),
            None => format!("{}{}", podssh_relay::identity::file::node_file(name), latch::SUFFIX),
        };
        // `join` of a whole path is that path.
        let held = [store::FILE, &kept].iter().any(|file| there(&account.cache_dir().join(file)));
        match (road, named || held) {
            (Some(flag), false) => return Err(no_door(flag, &format!("{} holds no net", account.user))),
            (Some(_), true) => notes.push("its door is the net's members alone, once the net names its key".into()),
            (None, false) => notes.push(crate::channel::who_may(None)),
            (None, true) => notes.push(format!(
                "its door is the net's members alone, when the net names its key; else {}",
                crate::channel::who_may(None)
            )),
        }
        return Ok(());
    }
    let place = crate::channel::node_place(name, flags.key.as_deref(), flags.ephemeral)?;
    let why = "whoever reaches the road reaches the node";
    match (crate::node_derp::door_of(road.unwrap_or("--install"), why, None, &place), road) {
        (Ok(crate::node_derp::Door::Net(net)), _) => {
            notes.push(format!("its door is the net {net}: its members alone"))
        }
        (Err(refusal), Some(_)) => return Err(refusal),
        _ => notes.push(crate::channel::who_may(None)),
    }
    Ok(())
}

/// [`check`] of the node of serve NAME: serve's login guards the pair's road
/// alone, and each other road needs the node's door as `podssh node` does.
pub(super) fn of_serve(node: &NodeArgs, name: &str, target: &Target, notes: &mut Vec<String>) -> Result<(), Refusal> {
    match guarded_road(node, false) {
        Some(_) => check(node, name, false, target, notes),
        None => Ok(()),
    }
}

fn no_door(flag: &str, why: &str) -> Refusal {
    Refusal::usage(format!("{flag} needs --allow FILE, the client keys that may come in, or a net ({why})"))
}

/// Whether `dir`, or a file, is `account`'s: where its node can replace the
/// net's file. One that this host does not have is judged by its place.
pub(super) fn owns(account: &Account, dir: &Path) -> bool {
    #[cfg(unix)]
    if let Ok(meta) = std::fs::metadata(dir) {
        return std::os::unix::fs::MetadataExt::uid(&meta) == account.uid;
    }
    dir.starts_with(&account.home)
}

/// Whether the frp road is asked, by `--frp` or its variable.
pub(super) fn frp(args: &NodeArgs) -> bool {
    args.frp.is_some() || std::env::var(crate::frp_file::ENV).is_ok_and(|path| !path.trim().is_empty())
}

/// The settings file beside the binary `exe`, when it is there.
pub(super) fn beside(exe: &Path) -> Option<PathBuf> {
    Some(exe.with_file_name(crate::settings::BESIDE_BINARY)).filter(|path| std::fs::symlink_metadata(path).is_ok())
}
