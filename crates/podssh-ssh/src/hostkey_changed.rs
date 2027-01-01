//! The refusal of a changed host key: OpenSSH's warning, with the key sent,
//! the line that records the other, and who could be in the middle. A relay
//! is named only where the road has one: with the direct road it would send
//! the reader after a party that is not there (T-1132).

use std::path::Path;

use russh::keys::ssh_key::PublicKey;

use crate::known_hosts;

/// Who could stand between the ends, by the road of the connection.
fn middle(direct_road: bool) -> &'static str {
    if direct_road {
        "Anything between you and the server could be the one doing it."
    } else {
        "The relay, or anything between you and the server, could be the one doing it."
    }
}

pub(crate) fn changed_message(
    name: &str,
    kind: &str,
    fp: &str,
    recorded: &PublicKey,
    path: &Path,
    line: usize,
    direct_road: bool,
) -> String {
    let repair = match crate::hostkey::command::is_told(path) {
        true => "If the change is expected, the program must give the new key.".to_string(),
        false => format!("If the change is expected, delete line {line} of that file and connect again."),
    };
    format!(
        "the host key for '{name}' has changed.\n\
         @@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@\n\
         @    WARNING: REMOTE HOST IDENTIFICATION HAS CHANGED!     @\n\
         @@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@\n\
         IT IS POSSIBLE THAT SOMEONE IS DOING SOMETHING NASTY!\n\
         Someone could be eavesdropping on you right now (man-in-the-middle attack)!\n\
         {}\n\
         It is also possible that the host key has just been changed.\n\
         The {kind} key sent by '{name}' is {fp}.\n\
         The key recorded at {}:{line} is {}.\n\
         {repair}\n\
         Host key verification failed.",
        middle(direct_road),
        path.display(),
        known_hosts::fingerprint(recorded),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const RECORDED: &str = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIFrY8o/Gih84gTH1Xe3+dWQIj69CTwHrBaBcbYacBdYS";

    /// The relay is named on a road that has one, and on the direct road
    /// only "anything between" stays; the rest of the warning is the same.
    #[test]
    fn the_warning_names_a_relay_only_on_a_road_that_has_one() {
        let recorded = PublicKey::from_openssh(RECORDED).unwrap();
        let path = Path::new("/home/u/.ssh/known_hosts");
        let said = |direct| changed_message("h.example", "ED25519", "SHA256:sent", &recorded, path, 3, direct);
        let (relayed, direct) = (said(false), said(true));
        for (text, relay) in [(&relayed, true), (&direct, false)] {
            assert_eq!(text.contains("The relay"), relay, "{text}");
            assert!(text.contains("between you and the server, could be") || !relay, "{text}");
            assert!(text.contains("Anything between you and the server could be") || relay, "{text}");
            for words in ["REMOTE HOST IDENTIFICATION HAS CHANGED", "SHA256:sent", "known_hosts:3", "delete line 3"] {
                assert!(text.contains(words), "{words}: {text}");
            }
            assert!(text.ends_with("Host key verification failed."), "{text}");
        }
        assert_eq!(relayed.lines().count(), direct.lines().count());
    }
}
