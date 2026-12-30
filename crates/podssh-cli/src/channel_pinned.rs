//! The check of a node's key by its label: by the net held here when it
//! names the label (T-429), else by the pin of the key first seen.

use podssh_relay::identity::{pins, PublicKey};

/// The net's word for `label` when it has one, or when its document cannot
/// be read (T-1412); else the pin's. `say` gets the line of a new pin.
pub(super) fn check(label: &str, key: &PublicKey, say: impl Fn(String)) -> Result<(), String> {
    crate::net::lookup::check_key(label, key).unwrap_or_else(|| by_pin(label, key, say))
}

fn by_pin(label: &str, key: &PublicKey, say: impl Fn(String)) -> Result<(), String> {
    match pins::check(label, key) {
        Ok(pins::Seen::Known) => Ok(()),
        Ok(pins::Seen::Pinned(path)) => {
            say(format!("the node's key {key} is pinned at its first sight, in {}", path.display()));
            Ok(())
        }
        Ok(pins::Seen::NotPinned(why)) => {
            say(format!("the node's key {key} could not be pinned: {why}"));
            Ok(())
        }
        Err(pins::PinError::Changed { pinned, path, line }) => Err(format!(
            "the node {label} has the key {key}, but line {line} of {} pins {pinned}. If the node's key \
             changed on purpose, remove that line or add one for the new key; else something on the way \
             may stand in the middle",
            path.display()
        )),
        Err(pins::PinError::Unreadable(why)) => Err(format!("the pins cannot be trusted: {why}")),
    }
}
