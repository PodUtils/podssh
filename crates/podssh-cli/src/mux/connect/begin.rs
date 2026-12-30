//! The start of the mux of one host by `connect --start`, for an `ssh` that
//! finds none. Of many at once one starts it; the others wait for that start
//! and take its mux, or its reason. It asks nobody anything: the terminal and
//! the streams are those of ssh, and an editor has no one at them.

use std::ffi::OsString;
use std::io::Write;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use podssh_ssh::EXIT_FAILURE;

use super::carried;
use crate::detach::apart::{self, Came};
use crate::exitmap::sysexits::{EX_CONFIG, EX_NOPERM, EX_SOFTWARE, EX_TEMPFAIL};
use crate::mux::beside::Beside;
use crate::mux::client::{self, Failed};
use crate::mux::engine::gate;
use crate::mux::frame::Why;
use crate::mux::home::answer::Fail;
use crate::mux::home::place::Home as Owned;
use crate::mux::local::{self, Home, Site};
use crate::mux::turn::{self, Turn};
use crate::mux::MuxArgs;

/// How long a start may take where the block has no `--wait`: a client of ssh
/// that waits for ever looks like one that hangs.
const WAIT: Duration = Duration::from_secs(60);
/// How much longer the others wait, for the reason of the one that starts.
const GRACE: Duration = Duration::from_secs(5);

/// Where the muxes of `args` are; a home is made where it is missing, as
/// `mux start` makes it.
pub(super) fn site(args: &MuxArgs) -> Result<Site, Failed> {
    let Some(dir) = args.home() else { return Ok(Site::Own) };
    Owned::check_owner(&dir).map_err(Failed::of_home)?;
    let made = Home::make(&dir).map_err(|e| {
        let why = format!("the home {}: {}", dir.display(), podssh_ws::text::said(&e));
        Failed::of(why, EX_CONFIG)
    })?;
    Ok(Site::Home(made))
}

/// The path that the lock of a start stands beside.
fn place(site: &Site, args: &MuxArgs) -> Result<PathBuf, Failed> {
    local::turn_place(site, &local::key(args.host())).map_err(|why| Failed::of(why, EX_CONFIG))
}

/// Whether a start of this mux goes on just now.
pub(super) fn goes_on(args: &MuxArgs) -> bool {
    let place = client::site(args).and_then(|site| place(&site, args));
    place.is_ok_and(|place| turn::is_taken(&place))
}

fn late(line: String) -> Failed {
    Failed { code: EX_TEMPFAIL, why: Why::new(line.clone(), "no_answer", "retry"), line }
}

fn stopped(host: &str) -> Failed {
    let line = format!("the mux of {host} was stopped; podssh mux start {host} starts it");
    Failed { why: Why::new(line.clone(), "not_running", "refused"), line, ..Failed::none(host, "") }
}

/// See that the mux of `args` runs and is connected, within its `--wait`.
pub(super) fn begin(args: &MuxArgs, err: &mut dyn Write) -> Result<(), Failed> {
    crate::pipe::listen::allowed().map_err(|refusal| Failed::of(refusal.message, refusal.code))?;
    let (host, began) = (args.host(), Instant::now());
    let wait = args.wait.map_or(WAIT, Duration::from_secs);
    let left = || wait.saturating_sub(began.elapsed());
    let site = site(args)?;
    let place = place(&site, args)?;
    let beside = Beside::of(&place);
    let before = beside.failed();
    if beside.is_stopped() {
        return Err(stopped(host));
    }
    // With no lock to be had each starts its own, and the bind lets one live.
    let held = match turn::take(&place, wait + GRACE) {
        Turn::Busy(pid) => {
            let by = pid.map_or_else(String::new, |pid| format!(" (pid {pid})"));
            let waited = began.elapsed().as_secs();
            return Err(late(format!("another start of {host}{by} was not over after {waited} s")));
        }
        Turn::Held(held) => Some(held),
        Turn::Unlocked(_) => None,
    };
    if beside.is_stopped() {
        return Err(stopped(host));
    }
    if client::serves(args, left())? {
        return Ok(());
    }
    // Nothing would go over it: no login for that.
    if let Some(why) = args.lock_file.as_deref().and_then(|file| gate::locked(file.as_ref())) {
        return Err(Failed::of_home(Fail::locked(&why)));
    }
    // The start that this one waited for has its reason: no second dial.
    if let Some(failure) = beside.failed().filter(|failure| before.as_ref() != Some(failure)) {
        return Err(Failed::of(failure.line, failure.code));
    }
    if left().is_zero() {
        return Err(late(format!("no mux of {host} was there within {} s", wait.as_secs())));
    }
    if let Site::Home(home) = &site {
        crate::detach::log_in(home.log());
    }
    let words = start_words(args, &site)?;
    let env = [(client::LEFT, left().as_millis().to_string())];
    let came = apart::start(&words, &env, left() + GRACE).map_err(|why| Failed::of(why, EX_SOFTWARE))?;
    let failed = match came {
        Came::Ready(notes) => {
            for note in notes {
                let _ = writeln!(err, "podssh mux: {note}");
            }
            if !beside.ready() {
                return Err(stopped(host));
            }
            return Ok(());
        }
        Came::Ended(..) if beside.is_stopped() => return Err(stopped(host)),
        // Another one took the place where no lock keeps them apart.
        Came::Ended(..) if held.is_none() && client::serves(args, left())? => return Ok(()),
        Came::Ended(code, said) => (code, reason(host, code, &said)),
        Came::Late => (EX_TEMPFAIL, format!("the mux of {host} was not ready after {} s", began.elapsed().as_secs())),
    };
    let (code, line) = failed;
    beside.keep_failure(code, &line);
    Err(Failed::of(line, code))
}

/// `podssh mux start` for `args`, with nobody to ask.
fn start_words(args: &MuxArgs, site: &Site) -> Result<Vec<OsString>, Failed> {
    let mut flags = carried::words(args).map_err(|refusal| Failed::of(refusal.message, refusal.code))?;
    let host = flags.pop().unwrap_or_default();
    let mut words: Vec<OsString> = ["mux", "start"].map(OsString::from).to_vec();
    if let Site::Home(home) = site {
        words.extend(["--home".into(), home.dir().into()]);
    }
    words.extend(flags.into_iter().map(OsString::from));
    // After the user's own options, the first of which holds.
    words.extend(["-o", "BatchMode=yes"].map(OsString::from));
    words.push(host.into());
    Ok(words)
}

/// The one line of a start that failed, from what it said: its last word is
/// the reason.
fn reason(host: &str, code: i32, said: &[String]) -> String {
    let told = said.iter().rev().map(|line| line.trim()).find(|line| !line.is_empty());
    let told = told.unwrap_or("it ended and said nothing");
    let told =
        ["podssh mux: ", "podssh: mux: ", "podssh: "].iter().find_map(|own| told.strip_prefix(own)).unwrap_or(told);
    // A refusal may be a question that nobody was there to answer.
    let hand = match code {
        EX_NOPERM | EXIT_FAILURE => format!("; a podssh mux start of {host} by hand can ask you"),
        _ => String::new(),
    };
    format!("the mux of {host} did not start: {}{hand}", told.trim_end_matches('.'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_reason_is_the_last_word_of_the_start() {
        let said = |lines: &[&str]| lines.iter().map(|line| line.to_string()).collect::<Vec<_>>();
        for (code, lines, want) in [
            (78, said(&["podssh mux: /f: no such file"]), "the mux of b did not start: /f: no such file"),
            (75, said(&["podssh: x", "podssh: mux: late", " "]), "the mux of b did not start: late"),
            (70, said(&[]), "the mux of b did not start: it ended and said nothing"),
            (77, said(&["podssh: no."]), "the mux of b did not start: no; a podssh mux start of b by hand can ask you"),
        ] {
            assert_eq!(reason("b", code, &lines), want);
        }
    }
}
