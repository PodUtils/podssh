//! The pager of `podssh man`: `pod_manual::pager` of PodUtils/podcrates,
//! which was taken from this module (the owner's ruling "Shared code",
//! T-820). The crate's own tests hold it. What stays here is `show` under
//! its old words for `podssh man`; `Interrupts` (SIGINT and SIGQUIT held
//! while a pager or the editor of `podssh edit` runs) is the crate's.

pub use pod_manual::pager::{
    choose, find_program, page, read_key, run_program, status_words, Choice, Interrupts, Key, Paged, PagerEnv, Tty,
    PAGE_LINES,
};
use std::io::{BufRead, Write};

/// `text` through the pager that `env` chooses, as the crate's `show_with`.
/// A pager that is not there gets one line, and the text follows with no
/// pager, as for one that fails: the crate falls back to its own silently
/// (T-1234).
pub fn show(text: &str, env: &PagerEnv, keys: &mut dyn BufRead, out: &mut dyn Write, err: &mut dyn Write) {
    if let Choice::Program(cmd) = choose(env)
        && let Some(missing) = cmd.first().filter(|program| !exists(program, env.pager.is_some()))
    {
        let _ = writeln!(err, "{}", missing_words(&missing.to_string_lossy()));
        let _ = err.flush();
        let _ = out.write_all(text.as_bytes());
        let _ = out.flush();
        return;
    }
    pod_manual::pager::show_with(text, env, keys, out, err);
}

/// The line for a pager that is not there.
pub fn missing_words(program: &str) -> String {
    format!("The pager {program} was not found. The text follows with no pager.")
}

/// Whether `program` is a file that can be started: by its path where it
/// has one, else on `PATH`. `named` is whether `PAGER` named it: the `less`
/// that the environment found is there already.
fn exists(program: &std::ffi::OsStr, named: bool) -> bool {
    if !named {
        return true;
    }
    let text = program.to_string_lossy();
    if text.contains('/') || text.contains(std::path::MAIN_SEPARATOR) {
        return std::path::Path::new(program).is_file();
    }
    find_program(&text, std::env::var_os("PATH")).is_some()
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    /// A pager that does not exist, by name or by path, gets the line and the
    /// text unpaged; one that is there is left to the crate.
    #[test]
    fn a_pager_that_is_not_there_says_so_and_the_text_follows() {
        for name in ["podssh-no-such-pager", "/no/such/dir/pager --flag"] {
            let env = PagerEnv { pager: Some(name.into()), ..Default::default() };
            let (mut out, mut err) = (Vec::new(), Vec::new());
            show("the text\n", &env, &mut std::io::Cursor::new(Vec::new()), &mut out, &mut err);
            assert_eq!(out, b"the text\n", "{name}");
            let program = name.split_whitespace().next().unwrap();
            assert_eq!(String::from_utf8(err).unwrap(), format!("{}\n", missing_words(program)));
        }
        let env = PagerEnv { pager: Some("sh -c cat>/dev/null".into()), ..Default::default() };
        let (mut out, mut err) = (Vec::new(), Vec::new());
        show("the text\n", &env, &mut std::io::Cursor::new(Vec::new()), &mut out, &mut err);
        assert!(out.is_empty() && err.is_empty(), "a pager that is there takes the text");
    }
}
