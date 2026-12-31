//! `podssh serve NAME` as a service (T-1076, GitHub #371): the steps of a
//! run of serve before the server's own start (`serve::run`), apart from it
//! so that `serve.rs` stays short.
//!
//! - `serve reload NAME` sends SIGHUP to the serve NAME that runs
//!   (`serve_reload`).
//! - `--install` and `--uninstall`, with or without `--system`, go to the
//!   installer of `podssh node` (`node_install::serve`).
//! - `--env-file FILE` sets the service's variables first, and holds the
//!   lock beside FILE.
//! - `--detach`, with `--restart` and `--detach-name`, sends serve NAME into
//!   the background as `podssh node --detach` does (`detach`): this binary
//!   started again at the user's request, no helper (Q61).
//! - As PID 1, or with `--reap`, this process starts serve as its child and
//!   reaps each orphan (`serve_reap`).

use std::io::Write;

use clap::ArgMatches;

use crate::node_install::names::FLAG as NAME_FLAG;
use crate::relay_settings::Refusal;
use crate::serve::ServeArgs;

/// The flags of serve NAME as a service, as typed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ServiceFlags {
    pub install: bool,
    pub uninstall: bool,
    pub env_file: Option<String>,
    pub detach: bool,
    pub restart: bool,
    pub detach_name: Option<String>,
    pub reap: bool,
    /// The word after NAME: the label of `podssh serve reload NAME`.
    pub of: Option<String>,
    /// `--unit-name UNIT`: the service's name in its manager (T-1175).
    pub unit_name: Option<String>,
}

impl ServiceFlags {
    pub fn of(matches: &ArgMatches) -> ServiceFlags {
        let one = |id: &str| matches.get_one::<String>(id).cloned();
        ServiceFlags {
            install: matches.get_flag("install"),
            uninstall: matches.get_flag("uninstall"),
            env_file: one("env-file"),
            detach: matches.get_flag("detach"),
            restart: matches.get_flag("restart"),
            detach_name: one("detach-name"),
            reap: matches.get_flag("reap"),
            of: one("of"),
            unit_name: one("unit-name"),
        }
    }
}

/// A run of `podssh serve` after its other answers (`--print-unit`,
/// `--audit-verify`, `--totp-new`): its code.
pub fn run(args: &ServeArgs, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let code = ran(args, out, err);
    crate::node_install::later::code("serve", code, err)
}

fn ran(args: &ServeArgs, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let service = &args.service;
    if args.name.as_deref() == Some(crate::serve_reload::WORD) {
        return crate::serve_reload::send(args, err);
    }
    if let Some(word) = &service.of {
        let why = format!(
            "{word:?} after NAME: serve takes one NAME; podssh serve reload NAME sends SIGHUP to the serve NAME that runs"
        );
        return Refusal::usage(why).report("serve", err);
    }
    if let Err(refusal) = check(args, crate::detach::is_child()) {
        return refusal.report("serve", err);
    }
    if service.install || service.uninstall || args.system || args.run_as.is_some() {
        return crate::node_install::serve::dispatch(args, out, err);
    }
    // Each word of the run, before a lock, a child of --detach or a reaper
    // (T-1107): a run of the wrong words starts nothing.
    if let Err(refusal) = usage(args) {
        return refusal.report("serve", err);
    }
    let reaps = crate::serve_reap::wanted(service.reap);
    // The parent of --detach holds no lock: its child takes it. The run that
    // a reaper started neither: the reaper holds it for serve's life.
    let parent = service.detach && !crate::detach::is_child();
    let hold = !parent && !crate::serve_reap::started_by_reaper();
    if let Some(code) = crate::node_install::serve::env_file(args, hold, err) {
        return code;
    }
    if parent {
        return crate::detach::start("serve", service.restart, service.detach_name.as_deref(), err);
    }
    if let Some(name) = &args.name {
        crate::serve_reload::named(name);
    }
    if reaps {
        return crate::serve_reap::run(err);
    }
    // One serve NAME of this user at a time, before any road dials. The
    // reaper (above) holds none, and neither does the next binary of an
    // upgrade on Windows, whose parent holds it.
    if let Some(name) = args.name.as_deref().filter(|_| !crate::node_upgrade::handed_by_parent()) {
        if let Err(refusal) = crate::serve_reload::claim(name, err) {
            return refusal.report("serve", err);
        }
    }
    crate::serve::run(args, err)
}

/// The checks of serve's own words that read nothing (64, or 78 for
/// `PODSSH_LISTEN=no`), as `serve::run` makes them again: here they come
/// before the reaper's child, the child of `--detach` and the lock of
/// `--env-file`, so that a run that serve would refuse starts none of them.
pub(crate) fn usage(args: &ServeArgs) -> Result<(), Refusal> {
    crate::serve::one_mode(args).and_then(|()| crate::serve_node::check(args))?;
    let caps = crate::serve_listen::Caps {
        max_connections: args.max_connections.as_deref(),
        pending_max: args.pending_max.as_deref(),
        login_timeout: args.login_timeout.as_deref(),
    };
    crate::serve_listen::Plan::of(&args.listen, &caps)?;
    if let Some(value) = args.pty.as_deref().filter(|v| podssh_ssh::server::PtyMode::parse(v).is_none()) {
        return Err(Refusal::usage(format!("--pty takes auto, notify, line, kernel or no, not {value:?}")));
    }
    crate::serve_keep::lease(args.keep_lease.as_deref(), args.name.is_some())?;
    if args.no_shell && args.shell.is_some() {
        return Err(Refusal::usage("--shell and --no-shell: give one of them"));
    }
    crate::serve_privsep::Ask::of(args.privsep.as_deref())?;
    Ok(())
}

/// The flags of a service that go with no other, before anything is read
/// (64). `child`: this run is the detached child of `--detach`.
fn check(args: &ServeArgs, child: bool) -> Result<(), Refusal> {
    let service = &args.service;
    let mode = if args.stdio {
        Some("--stdio")
    } else if !args.listen.is_empty() {
        Some("--listen")
    } else {
        None
    };
    let why = if (service.restart || service.detach_name.is_some()) && !service.detach {
        "--restart and --detach-name are for a detached serve NAME; give --detach too".to_string()
    } else if service.detach && (service.install || service.uninstall || args.print_unit) {
        "--detach sends this run into the background: it goes with no --install, --uninstall or --print-unit"
            .to_string()
    } else if service.unit_name.is_some() && !(service.install || service.uninstall || args.print_unit) {
        format!("{NAME_FLAG} names the service of --install, --uninstall or --print-unit: give one")
    } else if service.env_file.is_some() && (service.install || service.uninstall) {
        "--env-file is the file that --install writes for the service: give it to serve NAME alone".to_string()
    } else if service.detach && service.reap {
        // A reaper in the background would hold the detached run's ready.
        "--detach and --reap: give one; a detached serve NAME has --restart, and a container's PID 1 reaps by itself"
            .to_string()
    } else if let (true, Some(mode)) = (service.detach && !child, mode) {
        format!("--detach is for serve NAME, whose node says when it is online; {mode} runs in the foreground")
    } else {
        return Ok(());
    };
    Err(Refusal::usage(why))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(name: Option<&str>, service: ServiceFlags) -> ServeArgs {
        ServeArgs { name: name.map(str::to_string), service, ..Default::default() }
    }

    /// Each flag of a service that goes with no other is refused with its
    /// words; each sound mix passes.
    #[test]
    fn the_flags_of_a_service_that_go_with_no_other_are_refused() {
        let on = ServiceFlags::default;
        let refused = [
            (ServiceFlags { restart: true, ..on() }, "give --detach too"),
            (ServiceFlags { detach_name: Some("x".into()), ..on() }, "give --detach too"),
            (ServiceFlags { detach: true, install: true, ..on() }, "--detach sends"),
            (ServiceFlags { env_file: Some("f".into()), uninstall: true, ..on() }, "--env-file is the file"),
            (ServiceFlags { detach: true, reap: true, ..on() }, "--detach and --reap"),
            (ServiceFlags { unit_name: Some("x".into()), ..on() }, "--unit-name names the service"),
        ];
        for (flags, says) in refused {
            let refusal = check(&args(Some("lab"), flags.clone()), false).expect_err("refused");
            assert_eq!(refusal.code, crate::exit_codes::EXIT_USAGE, "{flags:?}");
            assert!(refusal.message.contains(says), "{flags:?}: {}", refusal.message);
        }
        let stdio = ServeArgs { stdio: true, service: ServiceFlags { detach: true, ..on() }, ..Default::default() };
        assert!(check(&stdio, false).expect_err("refused").message.contains("--stdio runs in the foreground"));
        for flags in [
            on(),
            ServiceFlags { detach: true, restart: true, detach_name: Some("x".into()), ..on() },
            ServiceFlags { install: true, ..on() },
            ServiceFlags { env_file: Some("f".into()), detach: true, ..on() },
            ServiceFlags { reap: true, ..on() },
            ServiceFlags { unit_name: Some("x".into()), uninstall: true, ..on() },
        ] {
            assert!(check(&args(Some("lab"), flags.clone()), false).is_ok(), "{flags:?}");
        }
        let reap = ServeArgs { stdio: true, service: ServiceFlags { reap: true, ..on() }, ..Default::default() };
        assert!(check(&reap, false).is_ok(), "--reap goes with --stdio");
    }
}
