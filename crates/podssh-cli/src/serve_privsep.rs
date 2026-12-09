//! The privilege separation of `podssh serve` (T-1074, GitHub #370): which
//! mode a run takes, said in one line at its start (`privsep_mode`), and
//! its helper, forked before the bind and before serve gives up its
//! privileges (`podssh_ssh::server::privsep`).
//!
//! - `exec-helper`: each session's program starts from the helper, with no
//!   `NoNewPrivs`, so `sudo`, `su` and `newuidmap` work in it; serve itself,
//!   which listens, exchanges keys, parses before authentication and serves
//!   SFTP, keeps `NoNewPrivs` and gives up its capabilities.
//! - `confined-no-shell`: `--no-shell` or `--gateway`: no session runs a
//!   program here, no helper is forked, and the process keeps `NoNewPrivs`.
//! - `confined`: no helper (`--privsep no`, or one that could not start:
//!   serve as root, or under NoNewPrivs already): each session keeps `NoNewPrivs`, as before T-1074.
//!
//! The helper is on by default, `--privsep auto` (the owner, 2026-12-09,
//! T-1227): it cannot tell a request after a login from one of a serve that
//! a fault before the login took over, which then gets, through it, an exec
//! with no `NoNewPrivs` (a set-user-ID `sudo` of a NOPASSWD rule,
//! `newuidmap` within the account's subordinate ids). `--privsep no` keeps
//! each session under `NoNewPrivs`.
//!
//! A run with no helper where one was asked for says why in the same line
//! and serves on (fail safe), unless `--privsep require` refuses it (78).
//! Other systems have no `NoNewPrivs`: nothing is said there.
//!
//! `podssh serve NAME` keeps no helper across a node's upgrade (T-668): the
//! `execve` keeps serve's `NoNewPrivs`, so the binary after it could fork
//! none. With `--privsep require` the upgrade is refused before it, and the
//! node serves on; with `auto` the node upgrades, and the line says that its
//! later sessions keep `NoNewPrivs`, as the new binary's start says too.

use std::io::Write;
#[cfg(target_os = "linux")]
use std::sync::Arc;
use std::sync::OnceLock;

use podssh_ssh::server::privsep::Helper;
#[cfg(target_os = "linux")]
use podssh_ssh::server::Say;

use crate::relay_settings::Refusal;
use crate::serve::ServeArgs;

/// Whether this process runs a helper, and whether `--privsep require`
/// asked for it, for a node's upgrade.
static RUNNING: OnceLock<bool> = OnceLock::new();

/// `--privsep MODE`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ask {
    /// A helper where it can start, else `confined`, said.
    Auto,
    /// A helper, or no start (78).
    Require,
    /// No helper: `NoNewPrivs` on each session.
    No,
}

impl Ask {
    pub fn of(value: Option<&str>) -> Result<Ask, Refusal> {
        match value {
            None | Some("auto") => Ok(Ask::Auto),
            Some("require") => Ok(Ask::Require),
            Some("no") => Ok(Ask::No),
            Some(other) => Err(Refusal::usage(format!("--privsep takes auto, require or no, not {other:?}"))),
        }
    }
}

/// The `privsep_mode` of a run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    ExecHelper,
    Confined,
    ConfinedNoShell,
}

impl Mode {
    pub fn name(self) -> &'static str {
        match self {
            Mode::ExecHelper => "exec-helper",
            Mode::Confined => "confined",
            Mode::ConfinedNoShell => "confined-no-shell",
        }
    }
}

/// What a start chose: its mode, its helper and the words of its line;
/// no mode on a system other than Linux.
#[derive(Debug, PartialEq, Eq)]
pub struct Chosen<T> {
    pub mode: Option<Mode>,
    pub helper: Option<T>,
    pub words: String,
}

impl<T> Chosen<T> {
    /// The line of the start, where there is a mode.
    pub fn line(&self) -> Option<String> {
        self.mode.map(|mode| format!("privsep_mode {}: {}", mode.name(), self.words))
    }
}

/// The mode for `ask`, with `no_shell` (`--no-shell` or `--gateway`), on
/// Linux or not; `start` forks the helper (its argument: `--privsep
/// require`), and is called only where one is wanted; `pid` names it.
pub fn choose<T>(
    ask: Ask,
    no_shell: bool,
    linux: bool,
    start: impl FnOnce(bool) -> Result<T, String>,
    pid: impl Fn(&T) -> u32,
) -> Result<Chosen<T>, Refusal> {
    let confined = |mode: Mode, words: String| Chosen { mode: Some(mode), helper: None, words };
    if !linux {
        if ask == Ask::Require && !no_shell {
            return Err(Refusal::config(
                "--privsep require: the privilege separation of serve is Linux's, whose NoNewPrivs it keeps apart; \
                 this system has none",
            ));
        }
        return Ok(Chosen { mode: None, helper: None, words: String::new() });
    }
    // `require` asks that each session's program start from a helper; where
    // none runs, it is met with no helper, also as root (T-1107, Decision).
    if no_shell {
        let words = match ask {
            Ask::Require => {
                "no session runs a program here, so --privsep require needs no helper: none is forked, and the \
                 process keeps NoNewPrivs"
            }
            _ => "no session runs a program here, no helper is forked, and the process keeps NoNewPrivs",
        };
        return Ok(confined(Mode::ConfinedNoShell, words.into()));
    }
    if ask == Ask::No {
        return Ok(confined(
            Mode::Confined,
            "each session keeps NoNewPrivs, as serve does, so sudo and su fail in it; --privsep auto starts each \
             from a helper"
                .into(),
        ));
    }
    match start(ask == Ask::Require) {
        Ok(helper) => {
            let words = format!(
                "each session starts from a helper (pid {}) forked before the drop, which holds no socket of the \
                 network and keeps no NoNewPrivs; serve itself keeps NoNewPrivs, and a fault of it could ask the \
                 helper for what a session gets",
                pid(&helper)
            );
            Ok(Chosen { mode: Some(Mode::ExecHelper), helper: Some(helper), words })
        }
        Err(why) if ask == Ask::Require => Err(Refusal::config(format!("--privsep require: no helper: {why}"))),
        Err(why) => Ok(confined(
            Mode::Confined,
            format!("no helper ({why}): each session keeps NoNewPrivs, as serve does, so sudo and su fail in it"),
        )),
    }
}

/// The mode of this run, said on `err`, and its helper where it has one.
/// Called before the bind and before `harden::give_up_at`.
pub fn start(args: &ServeArgs, err: &mut dyn Write) -> Result<Option<Helper>, Refusal> {
    let ask = Ask::of(args.privsep.as_deref())?;
    let no_shell = args.no_shell || args.gateway.is_some();
    #[cfg(target_os = "linux")]
    let chosen = {
        // The helper's end, said where serve's other lines go.
        let say = Say(Arc::new(|line: &str| {
            let _ = writeln!(std::io::stderr(), "podssh serve: {line}");
        }));
        let start = move |required| podssh_ssh::server::privsep::start(required, Some(say));
        choose(ask, no_shell, true, start, Helper::pid)?
    };
    #[cfg(not(target_os = "linux"))]
    let chosen = choose(ask, no_shell, false, |_| Err::<Helper, String>("not Linux".into()), |_| 0)?;
    if let Some(line) = chosen.line() {
        let _ = writeln!(err, "podssh serve: {line}");
    }
    #[cfg(target_os = "linux")]
    if let Some(helper) = chosen.helper.as_ref() {
        let _ = RUNNING.set(helper.required());
        if !helper.has_pidfd() {
            let _ = writeln!(
                err,
                "podssh serve: this kernel has no pidfd (Linux 5.3): a kill of a session goes to its pid, which the \
                 helper may have freed a moment before"
            );
        }
    }
    Ok(chosen.helper)
}

/// Why a node's upgrade is refused (T-668): the binary after the `execve`
/// keeps serve's `NoNewPrivs`, so it could fork no helper, which
/// `--privsep require` asked for. None where nothing stops it.
pub(crate) fn upgrade_refused() -> Option<&'static str> {
    (RUNNING.get() == Some(&true)).then_some(
        "serve runs with --privsep require, and the binary after an execve keeps serve's NoNewPrivs, so it could \
         fork no helper: restart serve to take the new binary",
    )
}

/// What a node's upgrade under `--privsep auto` loses, for its line.
pub(crate) fn upgrade_note() -> &'static str {
    match RUNNING.get() {
        Some(false) => {
            "; the sessions that start after it keep NoNewPrivs, as an execve keeps serve's: restart serve for its \
             helper"
        }
        _ => "",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // One table: each ask, with or without a shell, on Linux or not, with a
    // helper that starts or not.
    #[test]
    fn each_ask_takes_its_mode_and_says_it_in_one_line() {
        let up = |_: bool| Ok::<u32, String>(7);
        let fails = |_: bool| Err::<u32, String>("this process started with NoNewPrivs".into());
        // The ask, --no-shell, Linux, whether the helper starts, then the
        // mode or the exit code, and the words of the line.
        type Case<'a> = (Ask, bool, bool, bool, Result<Option<Mode>, i32>, &'a str);
        #[rustfmt::skip]
        let cases: Vec<Case> = vec![
            (Ask::Auto, false, true, true, Ok(Some(Mode::ExecHelper)), "privsep_mode exec-helper: each session starts from a helper (pid 7)"),
            (Ask::Require, false, true, true, Ok(Some(Mode::ExecHelper)), "(pid 7)"),
            (Ask::Auto, false, true, false, Ok(Some(Mode::Confined)), "privsep_mode confined: no helper (this process started with NoNewPrivs)"),
            (Ask::Require, false, true, false, Err(78), "--privsep require: no helper: this process started with NoNewPrivs"),
            (Ask::No, false, true, true, Ok(Some(Mode::Confined)), "privsep_mode confined: each session keeps NoNewPrivs"),
            (Ask::Auto, true, true, true, Ok(Some(Mode::ConfinedNoShell)), "privsep_mode confined-no-shell: no session runs"),
            (Ask::Require, true, true, true, Ok(Some(Mode::ConfinedNoShell)), "--privsep require needs no helper: none is forked"),
            (Ask::No, true, true, true, Ok(Some(Mode::ConfinedNoShell)), "confined-no-shell"),
            (Ask::Auto, false, false, true, Ok(None), ""),
            (Ask::Require, false, false, true, Err(78), "--privsep require: the privilege separation of serve is Linux's"),
            (Ask::Require, true, false, true, Ok(None), ""),
        ];
        for (ask, no_shell, linux, starts, want, words) in cases {
            let mut called = false;
            let start = |required: bool| {
                called = true;
                assert_eq!(required, ask == Ask::Require, "{ask:?}: the helper knows whether it is required");
                if starts {
                    up(required)
                } else {
                    fails(required)
                }
            };
            let got = choose(ask, no_shell, linux, start, |pid| *pid);
            let wanted_helper = matches!(want, Ok(Some(Mode::ExecHelper)));
            match (got, want) {
                (Ok(chosen), Ok(mode)) => {
                    assert_eq!(chosen.mode, mode, "{ask:?} {no_shell} {linux} {starts}");
                    assert_eq!(chosen.helper.is_some(), wanted_helper, "{ask:?} {no_shell} {linux} {starts}");
                    let line = chosen.line().unwrap_or_default();
                    assert!(line.contains(words), "{ask:?} {no_shell} {linux} {starts}: {line:?}");
                    assert_eq!(line.is_empty(), mode.is_none(), "a line where a mode is, none elsewhere");
                }
                (Err(refusal), Err(code)) => {
                    assert_eq!(refusal.code, code, "{ask:?} {no_shell} {linux} {starts}");
                    assert!(refusal.message.contains(words), "{:?}", refusal.message);
                }
                (got, want) => panic!("{ask:?} {no_shell} {linux} {starts}: {:?}, not {want:?}", got.map(|c| c.mode)),
            }
            // No helper is forked where no session runs, or where none is asked.
            assert_eq!(called, linux && !no_shell && ask != Ask::No, "{ask:?} {no_shell} {linux}: the start");
        }
    }

    // The default is `auto`, whichever way the helper's start goes: no flag
    // gives the same mode as `auto` (a helper, or confined and said).
    #[test]
    fn no_flag_is_auto_where_a_helper_starts_and_where_it_cannot() {
        for starts in [true, false] {
            let start = |_: bool| if starts { Ok::<u32, String>(7) } else { Err("serve runs as root".into()) };
            let got = choose(Ask::of(None).unwrap(), false, true, start, |pid| *pid).unwrap();
            let want = if starts { Mode::ExecHelper } else { Mode::Confined };
            assert_eq!(got.mode, Some(want), "starts {starts}");
            assert_eq!(got.line().unwrap().contains("no helper (serve runs as root)"), !starts);
        }
    }

    #[test]
    fn the_flag_takes_three_words() {
        assert_eq!(Ask::of(None).unwrap(), Ask::Auto, "on unless refused (the owner, 2026-12-09)");
        assert_eq!(Ask::of(Some("auto")).unwrap(), Ask::Auto);
        assert_eq!(Ask::of(Some("require")).unwrap(), Ask::Require);
        assert_eq!(Ask::of(Some("no")).unwrap(), Ask::No);
        let refused = Ask::of(Some("yes")).unwrap_err();
        assert_eq!((refused.code, refused.message.as_str()), (64, "--privsep takes auto, require or no, not \"yes\""));
    }
}
