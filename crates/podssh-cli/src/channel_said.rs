//! The lines of a client whose key a node refused (T-1220): which key the
//! node checked, and the commands that let it in. A node's door, the net's
//! members and an allowlist alike, checks the end-to-end channel's key of
//! this client, never the SSH key that logs in after it; a user who added
//! the SSH key's fingerprint to the net could not tell that from a line
//! that named no key and no command.

use podssh_relay::identity::PublicKey;

/// Which of this client's keys a node checks at its door.
pub const WHICH: &str =
    "(its podssh key: client.key in the cache, or the file of --client-key; never the SSH key of -i or the agent)";

/// What lets `key` in, by its fingerprint; KEY, and where to read it, when
/// the run does not know the key.
pub fn adds(key: Option<&str>) -> String {
    match key {
        Some(key) => format!(
            "the net's owner adds it with podssh net add NAME {key}, or the node's operator adds it to the file of \
             --allow"
        ),
        None => "the net's owner adds it with podssh net add NAME KEY (podssh status --keys shows KEY, the row \
                 client), or the node's operator adds it to the file of --allow"
            .to_string(),
    }
}

/// The channel's refusal of this client's key `me` (`None`: not known
/// here): its fingerprint, which key it is, and what lets it in. A `member`
/// of the net that this host holds needs no `net add`: the refusal is the
/// node's allowlist or its policy, whose rule the node's own line names
/// (T-1252); the client is told no more than it knows.
pub fn not_allowed(me: Option<&PublicKey>, member: bool) -> String {
    let fingerprint = me.map(PublicKey::fingerprint);
    let mine = fingerprint.as_deref().map(|key| format!(" {key}")).unwrap_or_default();
    if member {
        // The document here names it a member, but the node may hold a newer
        // one without it: the client cannot tell which, so it says both.
        return format!(
            "the node refused this client's key{mine} {WHICH}: the net that this host holds names it a member, so \
             either a rule of the node's net's policy keeps it from that (the node's own line names the rule), or the \
             node holds a newer document without it, where {}; or the person at a node of --ask said no, or gave no \
             answer",
            adds(fingerprint.as_deref())
        );
    }
    format!(
        "the node refused this client's key{mine} {WHICH}: it is not in the node's allowlist for that (a line of \
         routes= alone reaches those routes, as NAME/ROUTE), nor a member that its net's policy lets reach that; {}, \
         or the owner a rule of the policy; or the person at a node of --ask said no, or gave no answer",
        adds(fingerprint.as_deref())
    )
}

/// The iroh road's refusal at its door, before the channel: the node's
/// allowlist and its net's members, with no route known yet.
pub fn not_allowed_at_door(fingerprint: &str) -> String {
    format!(
        "the node refused this client's key {fingerprint} {WHICH}: it is not in the node's allowlist, nor a member of \
         its net; {}",
        adds(Some(fingerprint))
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use podssh_relay::identity::Identity;

    /// A member's refusal names both causes that it cannot tell apart: a
    /// rule of the policy, and a newer document of the node that dropped
    /// the key, with the command that adds it for the second (T-1252).
    #[test]
    fn a_member_s_refusal_names_the_policy_and_a_newer_document() {
        let key = Identity::from_seed(&[7u8; 32]).public();
        let line = not_allowed(Some(&key), true);
        assert!(line.starts_with("the node refused this client's key"), "{line}");
        assert!(line.contains("names it a member") && line.contains("a rule of the node's net's policy"), "{line}");
        assert!(line.contains("a newer document without it"), "{line}");
        assert!(
            line.contains(&format!("podssh net add NAME {},", key.fingerprint())) && !line.contains('\n'),
            "{line}"
        );
    }

    /// One rule for each refusal of this client's key: one line that names
    /// the key it saw, says that it is the podssh key and not the SSH key,
    /// and names the command that adds that very key; with no key known,
    /// the command says where to read it.
    #[test]
    fn each_refusal_of_this_client_s_key_names_the_key_and_the_command_that_adds_it() {
        let key = Identity::from_seed(&[7u8; 32]).public();
        let shown = key.fingerprint();
        let table: Vec<(String, Option<&str>)> = vec![
            (not_allowed(Some(&key), false), Some(shown.as_str())),
            (not_allowed_at_door(&shown), Some(shown.as_str())),
            (not_allowed(None, false), None),
        ];
        for (line, key) in table {
            assert!(!line.contains('\n'), "one line: {line}");
            // doctor's exit and the tests of the roads find the refusal by these words.
            assert!(line.starts_with("the node refused this client's key"), "{line}");
            assert!(line.contains("client.key") && line.contains("never the SSH key of -i"), "{line}");
            assert!(line.contains("the file of --allow"), "{line}");
            match key {
                Some(key) => {
                    assert!(line.contains(&format!("this client's key {key} (")), "{line}");
                    assert!(line.contains(&format!("podssh net add NAME {key},")), "{line}");
                }
                None => assert!(line.contains("podssh net add NAME KEY (podssh status --keys"), "{line}"),
            }
        }
    }
}
