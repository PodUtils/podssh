//! Which key of a client the net names (T-1220). A member is the key of
//! the end-to-end channel: on a client, `client.key` in the cache or the
//! file of `--client-key`, which `podssh ssh` makes at its first run. It is
//! never the SSH key of `-i` or of the agent, which logs in after the
//! node's door, by the node's own `authorized_keys`. A user who added the
//! SSH key's fingerprint was refused at the door with no word of why, so
//! the owner's commands say which key this host's client has, and `add` of
//! one of this host's SSH keys says what it is.

use std::io::Write;
use std::path::Path;

use podssh_relay::identity::{allow, file, KeyName, PublicKey};

use super::doc::Doc;

/// What `podssh up` says of the clients that reach its node.
pub const NODE_LINE: &str = "a client reaches it once the net names the client's podssh key (on the client, \
                             podssh status --keys shows it, the row client; on the owner's host, podssh net add NAME \
                             KEY), and logs in by an SSH key that this user's ~/.ssh/authorized_keys lists, or \
                             with no key where a rule ssh of the net's policy lets it";

/// The words of this host's client key: `key` as `existing` read it, and
/// the member that the net names by it.
pub(super) fn client_words(key: &Result<Option<PublicKey>, String>, member: Option<&str>) -> String {
    const WHAT: &str = "client.key, the key that podssh ssh gives a node's door";
    match (key, member) {
        (Ok(Some(key)), Some(name)) => format!("this host's client key {key} ({WHAT}) is the member {name}"),
        (Ok(Some(key)), None) => format!(
            "this host's client key {key} ({WHAT}) is no member: podssh net add NAME {key} lets this host reach the \
             net's nodes"
        ),
        (Ok(None), _) => "this host has no client key yet: its first podssh ssh makes client.key, and podssh status \
                          --keys then shows the key that podssh net add NAME KEY takes"
            .to_string(),
        (Err(why), _) => format!("this host's client key cannot be read: {why}"),
    }
}

/// The line of this host's client key against `doc`; the key is read, never
/// made, as a key made here would be one that no net names.
pub(super) fn client_line(doc: &Doc) -> String {
    let key = file::existing(&file::client_place()).map(|found| found.map(|identity| identity.public()));
    let member = key.as_ref().ok().and_then(Option::as_ref).and_then(|key| doc.member_of_key(key));
    client_words(&key, member.map(|m| m.name.as_str()))
}

/// Why the KEY of `add` is likely the wrong key: one of this host's SSH
/// keys (`ssh`: each file shown, with its fingerprint), which no node's
/// door checks. `client` is this host's client key, when it has one.
pub(super) fn ssh_key_note(given: &KeyName, ssh: &[(String, String)], client: Option<&PublicKey>) -> Option<String> {
    let named = given.fingerprint();
    if client.is_some_and(|key| given.matches(key)) {
        return None;
    }
    let (shown, _) = ssh.iter().find(|(_, fingerprint)| *fingerprint == named)?;
    let mine = client.map(|key| format!(" (this host's: {key})")).unwrap_or_default();
    Some(format!(
        "{named} is the SSH key of {shown}, which no node's door checks: a member is a client's podssh key, \
         client.key or --client-key{mine}, or a node's key; an SSH key logs in by the node's authorized_keys"
    ))
}

/// Each SSH public key of `home`'s `.ssh` that podssh looks at, shown by
/// its file, with its fingerprint; a file that is missing or does not read
/// is left out.
fn ssh_keys(home: &Path) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for name in crate::status::keys::SSH_NAMES {
        let path = home.join(".ssh").join(format!("{name}.pub"));
        let Ok(text) = std::fs::read_to_string(&path) else { continue };
        if let Ok(key) = podssh_ssh::russh::keys::PublicKey::from_openssh(text.trim()) {
            out.push((path.display().to_string(), podssh_ssh::known_hosts::fingerprint(&key)));
        }
    }
    out
}

/// `add NAME KEY`'s warning when KEY is one of this host's SSH keys; the
/// owner may still mean it, so nothing is refused.
pub(super) fn warn_ssh_key(word: &str, err: &mut dyn Write) {
    let Some(given) = allow::key_name(word) else { return };
    let Some(home) = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")) else { return };
    let client = file::existing(&file::client_place()).ok().flatten().map(|identity| identity.public());
    if let Some(note) = ssh_key_note(&given, &ssh_keys(Path::new(&home)), client.as_ref()) {
        let _ = writeln!(err, "podssh net: warning: {note}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use podssh_relay::identity::Identity;

    const OWNER: &str = include_str!("testdata/owner.pub");

    /// One rule for the owner's line of this host's client key: one line
    /// that names the key, says whether the net names it, and gives the
    /// command that adds that very key, or where a key comes from.
    #[test]
    fn the_line_of_this_host_s_client_key_names_it_and_the_command_that_adds_it() {
        let key = Identity::from_seed(&[9u8; 32]).public();
        let shown = key.fingerprint();
        // (the key that this host has, the member's name, the words of its line)
        type Case<'a> = (Result<Option<PublicKey>, String>, Option<&'a str>, Vec<String>);
        let table: Vec<Case> = vec![
            (Ok(Some(key)), Some("laptop"), vec![shown.clone(), "is the member laptop".into()]),
            (Ok(Some(key)), None, vec![format!("is no member: podssh net add NAME {shown} lets")]),
            (Ok(None), None, vec!["makes client.key".into(), "podssh status --keys".into()]),
            (Err("mode 0644".into()), None, vec!["cannot be read: mode 0644".into()]),
        ];
        for (read, member, wants) in table {
            let line = client_words(&read, member);
            assert!(!line.contains('\n'), "one line: {line}");
            for want in wants {
                assert!(line.contains(&want), "{want}: {line}");
            }
        }
        assert!(NODE_LINE.contains("podssh net add NAME KEY") && NODE_LINE.contains("authorized_keys"));
        assert!(NODE_LINE.contains("a rule ssh of the net's policy"), "T-1228");
    }

    /// `add` of one of this host's SSH keys, by its line or its fingerprint,
    /// is said; a podssh key, or a key that no SSH file holds, is not.
    #[test]
    fn add_of_this_host_s_ssh_key_is_said_and_any_other_key_is_not() {
        let line = OWNER.trim();
        let ssh = podssh_ssh::russh::keys::PublicKey::from_openssh(line).expect("the owner's test key");
        let print = podssh_ssh::known_hosts::fingerprint(&ssh);
        let files = vec![("/h/.ssh/id_ed25519.pub".to_string(), print.clone())];
        let client = Identity::from_seed(&[3u8; 32]).public();
        let name = |text: &str| allow::key_name(text).expect("a key name");
        let table: Vec<(KeyName, Option<PublicKey>, bool)> = vec![
            (name(&print), Some(client), true),
            (name(line), None, true),
            (name(&client.fingerprint()), Some(client), false),
            (name(&Identity::from_seed(&[4u8; 32]).public().fingerprint()), Some(client), false),
        ];
        for (given, client, said) in table {
            let note = ssh_key_note(&given, &files, client.as_ref());
            assert_eq!(note.is_some(), said, "{given:?}: {note:?}");
            if let Some(note) = note {
                assert!(note.contains("/h/.ssh/id_ed25519.pub") && note.contains("client.key"), "{note}");
                assert!(!note.contains('\n'), "one line: {note}");
            }
        }
    }
}
