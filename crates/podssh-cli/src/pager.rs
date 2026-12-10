//! The pager of `podssh man`: `pod_manual::pager` of PodUtils/podcrates,
//! which was taken from this module (the owner's ruling "Shared code",
//! T-820). The crate's own tests hold it. `show` is the crate's `show_with`,
//! which says one line for a pager that cannot start (T-1264);
//! `Interrupts` (SIGINT and SIGQUIT held while a pager or the editor of
//! `podssh edit` runs) is the crate's too.

pub use pod_manual::pager::{
    choose, find_program, not_started_words, page, read_key, run_program, show_with as show, status_words, Choice,
    Interrupts, Key, Paged, PagerEnv, Tty, PAGE_LINES,
};

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    /// A pager that does not exist, by name or by path, gets the crate's one
    /// line and the text unpaged; one that is there takes the text (T-1264).
    #[test]
    fn a_pager_that_is_not_there_says_so_and_the_text_follows() {
        for name in ["podssh-no-such-pager", "/no/such/dir/pager --flag"] {
            let env = PagerEnv { pager: Some(name.into()), ..Default::default() };
            let (mut out, mut err) = (Vec::new(), Vec::new());
            show("the text\n", &env, &mut std::io::Cursor::new(Vec::new()), &mut out, &mut err);
            assert_eq!(out, b"the text\n", "{name}");
            let program = name.split_whitespace().next().unwrap();
            assert_eq!(
                String::from_utf8(err).unwrap(),
                format!("The pager {program} was not found. The text follows with no pager.\n")
            );
        }
        let env = PagerEnv { pager: Some("sh -c cat>/dev/null".into()), ..Default::default() };
        let (mut out, mut err) = (Vec::new(), Vec::new());
        show("the text\n", &env, &mut std::io::Cursor::new(Vec::new()), &mut out, &mut err);
        assert!(out.is_empty() && err.is_empty(), "a pager that is there takes the text");
    }

    /// The `less` that the environment's probe found is a program, not a
    /// built-in: it is started, and a failure of it is said (T-1264).
    #[test]
    fn a_pager_found_by_the_probe_is_started() {
        let env = PagerEnv { less: Some("/no/such/less".into()), term: Some("xterm".into()), ..Default::default() };
        assert!(matches!(choose(&env), Choice::Program(_)));
        let (mut out, mut err) = (Vec::new(), Vec::new());
        show("the text\n", &env, &mut std::io::Cursor::new(Vec::new()), &mut out, &mut err);
        assert_eq!(out, b"the text\n");
        assert!(String::from_utf8(err).unwrap().contains("/no/such/less was not found"));
    }
}
