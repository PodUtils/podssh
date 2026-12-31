//! Whether this binary would open the door of the node that asks it by the
//! probe (T-1412). The probe runs with the node's own variables, so the
//! settings and the net's document are looked for as a start of the node
//! looks for them, by the same functions. Where that start would stop, or
//! where the net's door would be shut, this binary does not take the node:
//! the node goes on with the binary that it has, and says why.

use podssh_ws::text::one_line;

/// The line of a probe that says why not, for a node of this build or later.
pub(crate) const UNFIT_WORD: &str = "podssh-unfit ";

/// Why a start here would not open the node's door.
pub(crate) fn unfit() -> Option<String> {
    let settings = crate::settings::here();
    if let Some(why) = &settings.problem {
        return Some(format!("the settings cannot be read: {}", one_line(why)));
    }
    if settings.net_url.is_some() && settings.net_owner.is_none() {
        return Some("the settings have NetUrl and no NetOwner".into());
    }
    crate::net::store::door().err().map(|why| format!("the net's document cannot be read: {}", one_line(&why)))
}

/// The answer to a probe for `why`, in place of the handover's word: the
/// first line is all that a node of v1.1.0-beta.4 shows, before words of its
/// own, "takes no node's sessions"; so the reason and the way back are in it.
pub(crate) fn answer(version: &str, why: &str) -> String {
    let what = format!("{why}. Put that right, or go back with podssh update --rollback");
    format!("{version} would shut this node's door: {what}. Until then it\n{UNFIT_WORD}{version} would shut this node's door: {what}")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the node says: that of this build, and that of v1.1.0-beta.4,
    /// which knows no line of a reason.
    #[test]
    fn a_node_hears_why_and_the_way_back() {
        let said = answer("podssh 1.1.0 (abc1234)", "the net's document cannot be read: PODSSH_NET names /srv/net.doc");
        let why = super::super::probe::takes(&said).unwrap_err();
        for part in ["podssh 1.1.0 (abc1234)", "/srv/net.doc", "podssh update --rollback"] {
            assert!(why.contains(part), "{why}");
        }
        assert!(!why.contains("a build of before"), "{why}");
        let first = said.lines().next().unwrap();
        let before = super::super::probe::takes(first).unwrap_err();
        assert!(before.starts_with("podssh 1.1.0 (abc1234) would shut") && before.contains("/srv/net.doc"), "{before}");
        assert!(before.contains("--rollback. Until then it takes no node's sessions"), "{before}");
    }
}
