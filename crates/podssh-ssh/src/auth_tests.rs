use super::*;

fn keys() -> Vec<String> {
    vec!["no key was offered: no agent answered and none of these could be used: id; use -i FILE".into()]
}

/// `NumberOfPasswordPrompts` (T-1237): as many questions as it says, none
/// with 0 as OpenSSH; and one call with 0 still, which asks nobody.
#[test]
fn password_prompts_bound_the_questions_and_zero_asks_none() {
    for (prompts, calls, questions) in [(0, 1, 0), (1, 1, 1), (2, 2, 2), (3, 3, 3)] {
        let turns: Vec<bool> = (1..=10).map_while(|n| turn(n, prompts)).collect();
        assert_eq!(turns.len(), calls, "NumberOfPasswordPrompts={prompts}: calls");
        assert_eq!(turns.iter().filter(|ask| **ask).count(), questions, "NumberOfPasswordPrompts={prompts}");
    }
    assert!(refused_typed(1).contains("the password typed"));
    assert!(refused_typed(3).contains("none of the 3 passwords typed"));
}

#[test]
fn denial_notes_name_keys_only_when_keys_were_tried() {
    let all = [Method::PublicKey, Method::KeyboardInteractive, Method::Password];
    let server = [MethodKind::PublicKey, MethodKind::Password];
    // Keys were tried and failed: the note about them stays.
    assert_eq!(key_notes(&all, &server, None, keys()), keys());
    // The user turned keys off: one true note, no -i FILE.
    let off = key_notes(&all[1..], &server, Some("-o PubkeyAuthentication=no"), keys());
    assert_eq!(off, vec!["publickey was not tried: -o PubkeyAuthentication=no".to_string()]);
    // The server does not take keys: nothing about them.
    assert!(key_notes(&all, &[MethodKind::Password], None, keys()).is_empty());
}
