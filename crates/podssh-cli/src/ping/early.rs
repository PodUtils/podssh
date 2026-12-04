//! The refusals of `podssh ping` that come before anything is read or
//! connects (T-1124): a road that this build lacks, and a flag of a
//! destination given with none. A flag that a run would drop in silence
//! reads as measured, so each one is refused.

use super::PingArgs;
use crate::exit_codes::EXIT_NOT_IMPLEMENTED;
use crate::relay_settings::Refusal;

/// The refusal of a run that needs the iroh road in a build without it:
/// 70, in the words of `podssh ssh` and `podssh node`, which refuse it so.
pub(super) fn unbuilt(args: &PingArgs) -> Option<Refusal> {
    unbuilt_in(args, cfg!(feature = "iroh"))
}

/// [`unbuilt`] with the build's feature as a parameter, so that a test of
/// either build reads both answers.
fn unbuilt_in(args: &PingArgs, iroh: bool) -> Option<Refusal> {
    if iroh {
        return None;
    }
    let iroh_destination = args.ssh.destination.as_deref().filter(|d| crate::ssh::iroh::is_iroh(d));
    let message = match (iroh_destination, &args.ssh.iroh_ticket) {
        (Some(destination), _) => crate::ssh::iroh::refusal(destination),
        (None, Some(_)) => crate::ssh::iroh::not_built("--iroh-ticket"),
        (None, None) => return None,
    };
    Some(Refusal { message, code: EXIT_NOT_IMPLEMENTED })
}

/// The end of each refusal of a flag of a destination: what a run with none
/// measures, so that the user sees why the flag has no use there.
const WITH_NONE: &str = "with none, ping measures the relay";

/// The flags that say how to reach a destination, each with why it needs
/// one: with none, ping measures the relay leg alone.
#[rustfmt::skip]
fn destination_flags(args: &PingArgs) -> [(bool, &'static str, &'static str); 6] {
    let ssh = &args.ssh;
    [
        (ssh.direct, "--direct", "reaches a destination without the relay: name one"),
        (ssh.iroh_ticket.is_some(), "--iroh-ticket", "is for a node://NAME destination, whose pair it races with"),
        (ssh.port.is_some(), "-p", "is the destination's port: name a destination"),
        (ssh.login.is_some(), "-l", "is the user of a destination: name one"),
        (!ssh.identity_files.is_empty(), "-i", "logs in to a destination: name one"),
        (ssh.jump.is_some(), "-J", "logs in through hosts to a destination: name one"),
    ]
}

/// The refusal (64) of the first flag of a destination given with none.
pub(super) fn without_destination(args: &PingArgs) -> Option<Refusal> {
    if args.ssh.destination.is_some() {
        return None;
    }
    let (_, flag, why) = destination_flags(args).into_iter().find(|(given, ..)| *given)?;
    Some(Refusal::usage(format!("{flag} {why}; {WITH_NONE}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A run's arguments: `destination`, then each flag that `set` gives.
    fn given(destination: Option<&str>, set: impl FnOnce(&mut PingArgs)) -> PingArgs {
        let mut args = PingArgs::default();
        args.ssh.destination = destination.map(str::to_string);
        set(&mut args);
        args
    }

    /// Each refusal before anything is read, one row for each case: the
    /// flags, the destination, the build, then the code and the words
    /// (None: the run goes on). The no-iroh build's 70 holds in either build.
    #[test]
    fn each_early_refusal_has_its_code_and_its_flag() {
        type Set = fn(&mut PingArgs);
        // The flags, the destination, the build with iroh, the refusal.
        type Row = (Set, Option<&'static str>, bool, Option<(i32, &'static str)>);
        let none: Set = |_| {};
        let ticket: Set = |a| a.ssh.iroh_ticket = Some("abc".into());
        let direct: Set = |a| a.ssh.direct = true;
        let port: Set = |a| a.ssh.port = Some("22".into());
        let login: Set = |a| a.ssh.login = Some("root".into());
        let identity: Set = |a| a.ssh.identity_files = vec!["k".into()];
        let jump: Set = |a| a.ssh.jump = Some("j".into());
        #[rustfmt::skip]
        let rows: [Row; 16] = [
            (none, None, false, None),
            (none, None, true, None),
            (none, Some("host"), false, None),
            (ticket, None, true, Some((64, "--iroh-ticket is for a node://NAME destination"))),
            (ticket, None, false, Some((70, "--iroh-ticket: the iroh road is not in this build"))),
            (ticket, Some("node://lab"), false, Some((70, "--iroh-ticket: the iroh road is not in this build"))),
            (ticket, Some("node://lab"), true, None),
            (none, Some("iroh:abc"), false, Some((70, "iroh:abc: the iroh road is not in this build"))),
            (none, Some("root@iroh:abc"), false, Some((70, "root@iroh:abc: the iroh road is not in this build"))),
            (none, Some("iroh:abc"), true, None),
            (direct, None, true, Some((64, "--direct reaches a destination without the relay"))),
            (direct, Some("host"), true, None),
            (port, None, true, Some((64, "-p is the destination's port"))),
            (login, None, false, Some((64, "-l is the user of a destination"))),
            (identity, None, true, Some((64, "-i logs in to a destination"))),
            (jump, None, true, Some((64, "-J logs in through hosts"))),
        ];
        for (set, destination, iroh, want) in rows {
            let args = given(destination, set);
            let got = unbuilt_in(&args, iroh).or_else(|| without_destination(&args));
            let got = got.as_ref().map(|r| (r.code, r.message.as_str()));
            match (got, want) {
                (None, None) => {}
                (Some((code, line)), Some((want_code, starts))) => {
                    assert_eq!(code, want_code, "{args:?} iroh={iroh}: {line}");
                    assert!(line.starts_with(starts), "{args:?} iroh={iroh}: {line}");
                    assert!(!line.contains('\n'), "{line}");
                }
                (got, want) => panic!("{args:?} iroh={iroh}: got {got:?}, want {want:?}"),
            }
        }
    }
}
