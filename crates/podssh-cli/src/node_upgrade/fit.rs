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
    unfit_for(crate::settings::here(), &asker())
}

/// The words of the node that asks: its flags name the net too. None where the
/// system does not show them; the settings and the variables count alone then.
fn asker() -> Vec<String> {
    #[cfg(any(target_os = "linux", target_os = "android"))]
    if let Ok(line) = std::fs::read(format!("/proc/{}/cmdline", std::os::unix::process::parent_id())) {
        return line.split(|byte| *byte == 0).map(|word| String::from_utf8_lossy(word).into_owned()).collect();
    }
    Vec::new()
}

fn unfit_for(settings: &crate::settings::Defaults, words: &[String]) -> Option<String> {
    let has = |flag: &str| {
        words.iter().any(|word| word.strip_prefix(flag).is_some_and(|t| t.is_empty() || t.starts_with('=')))
    };
    if let Some(why) = &settings.problem {
        return Some(format!("the settings cannot be read: {}", one_line(why)));
    }
    if settings.net_url.is_some() && settings.net_owner.is_none() && !has("--net-owner") {
        return Some("the settings have NetUrl and no NetOwner".into());
    }
    // The first fetch of a URL makes a document that is not there or that is
    // damaged; one that fails ends no node that took sessions over
    // (`crate::net::remote::start_as`).
    if (settings.net_url.is_some() || has("--net-url")) && crate::net::store::lacks() {
        return None;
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

    /// The node's flags count as its settings do: an owner given as a flag, and
    /// a URL whose first fetch makes the file of the net.
    #[test]
    fn the_flags_of_the_node_count_with_its_settings() {
        let value = || Some(crate::settings::Value { text: "https://net.example/doc".into(), at: "s:1".into() });
        let by_url = crate::settings::Defaults { net_url: value(), ..Default::default() };
        let words = |list: &[&str]| list.iter().map(|word| word.to_string()).collect::<Vec<_>>();
        let gone = std::env::temp_dir().join(format!("podssh-fit-none-{}", std::process::id())).join("net.doc");
        let place = |place| crate::net::store::TEST_PLACE.with(|at| *at.borrow_mut() = place);
        place(Some(crate::net::store::Place::File(gone)));
        let (owner, joined) = (words(&["podssh", "node", "lab", "--net-owner", "K"]), words(&["--net-owner=K"]));
        assert!(unfit_for(&by_url, &[]).unwrap().contains("no NetOwner"));
        assert!(unfit_for(&by_url, &words(&["--net-owners"])).unwrap().contains("no NetOwner"));
        assert_eq!((unfit_for(&by_url, &owner), unfit_for(&by_url, &joined)), (None, None));
        let none = crate::settings::Defaults::default();
        assert!(unfit_for(&none, &owner).unwrap().contains("no such file"));
        assert_eq!(unfit_for(&none, &words(&["--net-url", "https://net.example/doc", "--net-owner", "K"])), None);
        place(None);
    }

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
