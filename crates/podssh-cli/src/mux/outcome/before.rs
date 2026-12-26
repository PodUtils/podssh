//! `--result FILE` of a run that ends before `podssh mux` itself runs: a
//! command line that the parser refuses, a variable that a release stopped
//! reading. No file means that the client was killed, so these write one too.

use std::ffi::OsString;
use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};

/// `podssh mux` runs, and answers for its file itself.
static TAKEN: AtomicBool = AtomicBool::new(false);

pub(in crate::mux) fn taken() {
    TAKEN.store(true, Ordering::SeqCst);
}

/// The file that a command line of `mux exec` names.
pub(crate) struct Before(String);

impl Before {
    /// Read the flags of `mux exec` up to its command, whose words can look
    /// like flags too.
    pub(crate) fn of(argv: &[OsString]) -> Option<Before> {
        if argv.first()? != "mux" {
            return None;
        }
        let mut words = argv[1..].iter().map(|word| word.to_str().unwrap_or_default());
        let (mut plain, mut file) = (0, None);
        while let Some(word) = words.next() {
            if let Some(long) = word.strip_prefix("--").filter(|long| !long.is_empty()) {
                let (name, mut value) = long.split_once('=').map_or((long, None), |(name, value)| (name, Some(value)));
                if value.is_none() && takes_value(|row| row.long == name) {
                    value = words.next();
                }
                if name == "result" {
                    file = value.map(str::to_string);
                }
            } else if word.len() > 1 && word.starts_with('-') && word != "--" {
                // The value is the rest of the word, or the next one.
                let at = word.char_indices().skip(1).find(|(_, c)| takes_value(|row| row.short == Some(*c)));
                if at.is_some_and(|(at, c)| at + c.len_utf8() == word.len()) {
                    words.next();
                }
            } else if word != "--" {
                plain += 1;
                if plain == 1 && word != "exec" {
                    return None;
                }
                // `exec`, the host, and the first word of the command.
                if plain == 3 {
                    break;
                }
            }
        }
        (plain > 0).then_some(file).flatten().map(Before)
    }

    /// The run ended with `code`, and said `why` where the parser refused it.
    pub(crate) fn ended(self, code: i32, why: Option<&str>, err: &mut dyn Write) -> i32 {
        if code == 0 || TAKEN.load(Ordering::SeqCst) {
            return code;
        }
        if let Err(why) = super::prepare(&self.0) {
            let _ = writeln!(err, "podssh mux: {why}");
            return crate::exitmap::sysexits::EX_CANTCREAT;
        }
        let why = why.and_then(|why| why.lines().find(|line| !line.trim().is_empty()));
        super::refused(&self.0, code, why.unwrap_or("the command line was refused; stderr says why"), err);
        code
    }
}

fn takes_value(is: impl Fn(&crate::flags::FlagRow) -> bool) -> bool {
    crate::flags::MUX_FLAGS.iter().any(|row| row.arg.is_some() && is(row))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_is_read_as_the_parser_reads_it() {
        for (line, want) in [
            ("mux exec --result F box true", Some("F")),
            ("mux exec --result=F box true", Some("F")),
            ("mux exec box --result F true", Some("F")),
            ("mux --home exec --result F exec box true", Some("F")),
            ("mux exec -no ConnectTimeout=3 --nonsense --result F box", Some("F")),
            ("mux exec -oConnectTimeout=3 --result F", Some("F")),
            ("mux exec box true --result F", None),
            ("mux exec --home --result F box true", None),
            ("mux exec --result", None),
            ("mux stop --result F box", None),
            ("ssh --result F box", None),
            ("mux --result F", None),
        ] {
            let argv: Vec<OsString> = line.split(' ').map(OsString::from).collect();
            assert_eq!(Before::of(&argv).map(|before| before.0).as_deref(), want, "{line}");
        }
    }
}
