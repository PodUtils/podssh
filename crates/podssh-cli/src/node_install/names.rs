//! The names of a service in its manager (T-1175): neutral by default, so
//! that a list of this user's units, LaunchAgents or tasks shows
//! `pod-agent`, the same word as a detached run's default process title
//! (T-1157), and `--unit-name` gives a name of one's own. The names that
//! podssh gave before are kept here too: `--install` removes a unit of the
//! old name, and of the neutral name under `--unit-name`, first, and
//! `--uninstall` removes each. The first comment of a
//! unit and the binary's path in its command still say what wrote it: a
//! neutral name hides nothing from one who reads the file.

use std::path::{Path, PathBuf};

use super::Kind;
use crate::relay_settings::Refusal;

/// The stem of each default name.
pub(crate) const STEM: &str = "pod-agent";

/// The stem that podssh gave before T-1175, which an install and a removal
/// still find.
pub(crate) const OLD_STEM: &str = "podssh";

/// The flag of a name of one's own.
pub(crate) const FLAG: &str = "--unit-name";

/// What a manager shows of a service.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Names {
    /// The unit of systemd (`UNIT.service`), the task of Windows, and the
    /// name in the comment above the lines of the crontab.
    pub unit: String,
    /// The label of launchd, and the name of its plist.
    pub label: String,
    /// The one line that a list of units shows.
    pub description: String,
}

impl Names {
    /// The names of `kind`'s service NAME: `given`, the name of
    /// `--unit-name`, for each of them; else the neutral ones.
    pub(crate) fn of(kind: Kind, name: &str, given: Option<&str>) -> Names {
        match given {
            Some(unit) => Names { unit: unit.to_string(), label: unit.to_string(), description: unit.to_string() },
            None => Names::stemmed(STEM, kind.verb(), name),
        }
    }

    /// The names that podssh gave before T-1175.
    pub(crate) fn old(kind: Kind, name: &str) -> Names {
        Names::stemmed(OLD_STEM, kind.verb(), name)
    }

    /// The names with VERB and NAME in their places, as the manual shows
    /// them.
    pub(crate) fn shown(stem: &str) -> Names {
        Names::stemmed(stem, "VERB", "NAME")
    }

    fn stemmed(stem: &str, verb: &str, name: &str) -> Names {
        Names {
            unit: format!("{stem}-{verb}-{name}"),
            label: format!("dev.{stem}.{verb}.{name}"),
            description: format!("{stem} {verb} {name}"),
        }
    }
}

/// The other names of the same service, which `--install` removes first and
/// `--uninstall` removes beside `named`: the neutral ones (a unit of them
/// and one of `--unit-name` would start the same run) and the old ones.
pub(crate) fn others(kind: Kind, name: &str, named: &Names) -> Vec<Names> {
    [Names::of(kind, name, None), Names::old(kind, name)].into_iter().filter(|other| other != named).collect()
}

/// The state directory of a system unit under `/var/lib`: always the
/// neutral name, whatever `--unit-name` says, as root makes that directory
/// the user's, and a name of one's own could name another program's.
pub(crate) fn state_name(stem: &str, kind: Kind, name: &str) -> String {
    format!("{stem}-{}", kind.stem(name))
}

/// The suffixes that each manager adds itself: a name that holds one
/// would end as `NAME.service.service`.
const SUFFIXES: &[&str] = &[".service", ".plist", ".scope", ".timer", ".socket", ".target"];

/// A name of `--unit-name`, checked before anything is read: 1 to
/// `pod_unit::Unit::NAME_MAX` of `A-Z a-z 0-9 . _ -` that starts with
/// neither `.` nor `-`, which each manager takes as a unit, a label and a
/// task, and no suffix of a manager's own (64).
pub(crate) fn check(given: &str) -> Result<(), Refusal> {
    let fine = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-');
    let max = pod_unit::Unit::NAME_MAX;
    if !(1..=max).contains(&given.len()) || !given.bytes().all(fine) || given.starts_with(['.', '-']) {
        return Err(Refusal::usage(format!(
            "{FLAG} {given:?}: give 1 to {max} of A-Z a-z 0-9 . _ - that starts with neither . nor -"
        )));
    }
    if let Some(suffix) = SUFFIXES.iter().find(|suffix| given.to_ascii_lowercase().ends_with(*suffix)) {
        return Err(Refusal::usage(format!(
            "{FLAG} {given:?}: give the name without {suffix}, which the manager adds"
        )));
    }
    Ok(())
}

/// Where systemd reads the user units of others, which a unit of this
/// user's of the same name would hide: the administrator's, the runtime's
/// and the vendor's.
pub(crate) const USER_UNIT_DIRS: &[&str] = &[
    "/etc/xdg/systemd/user",
    "/etc/systemd/user",
    "/run/systemd/user",
    "/usr/local/share/systemd/user",
    "/usr/share/systemd/user",
    "/usr/local/lib/systemd/user",
    "/usr/lib/systemd/user",
    "/lib/systemd/user",
];

/// Where systemd reads the system units that a unit in
/// `/etc/systemd/system` of the same name would hide.
#[cfg_attr(not(unix), allow(dead_code))]
pub(crate) const SYSTEM_UNIT_DIRS: &[&str] =
    &["/run/systemd/system", "/usr/local/lib/systemd/system", "/usr/lib/systemd/system", "/lib/systemd/system"];

/// Where launchd reads the agents of the system, whose label a LaunchAgent
/// of this user's would take.
pub(crate) const AGENT_DIRS: &[&str] = &["/Library/LaunchAgents", "/System/Library/LaunchAgents"];

/// The first file of another's of the name `file` in `dirs`, which a unit
/// of that name would hide or meet; `there` reads the host.
pub(crate) fn hidden(dirs: &[&str], file: &str, there: &dyn Fn(&Path) -> bool) -> Option<PathBuf> {
    dirs.iter().map(|dir| Path::new(dir).join(file)).find(|path| there(path))
}

/// [`hidden`] as a refusal (78, as `pod-unit` refuses a file of another
/// program in the unit's own place).
pub(crate) fn not_hidden(dirs: &[&str], file: &str, there: &dyn Fn(&Path) -> bool) -> Result<(), Refusal> {
    match hidden(dirs, file, there) {
        Some(path) => Err(Refusal::config(format!(
            "{} is there, and a unit of the name {file} would hide or meet it: give another {FLAG}",
            path.display()
        ))),
        None => Ok(()),
    }
}

/// Whether a file or a link is at `path`, read with no link followed.
pub(crate) fn on_host(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exit_codes::EXIT_USAGE;
    use crate::exitmap::sysexits::EX_CONFIG;

    /// Each kind's names, the old ones, and those of `--unit-name`, from
    /// one table; no default name, label or description names ssh.
    #[test]
    fn the_names_are_neutral_by_default_and_the_old_ones_are_kept() {
        #[rustfmt::skip]
        let table = [
            (Kind::Node, "pod-agent-node-lab", "dev.pod-agent.node.lab", "pod-agent node lab", "podssh-node-lab"),
            (Kind::Ssh, "pod-agent-ssh-lab", "dev.pod-agent.ssh.lab", "pod-agent ssh lab", "podssh-ssh-lab"),
            (Kind::Serve, "pod-agent-serve-lab", "dev.pod-agent.serve.lab", "pod-agent serve lab", "podssh-serve-lab"),
            (Kind::Pipe, "pod-agent-pipe-lab", "dev.pod-agent.pipe.lab", "pod-agent pipe lab", "podssh-pipe-lab"),
        ];
        for (kind, unit, label, description, old) in table {
            let names = Names::of(kind, "lab", None);
            assert_eq!((names.unit.as_str(), names.label.as_str()), (unit, label), "{kind:?}");
            assert_eq!(names.description, description, "{kind:?}");
            assert_eq!(Names::old(kind, "lab").unit, old, "{kind:?}");
            assert_eq!(Names::old(kind, "lab").label, format!("dev.podssh.{}.lab", kind.verb()), "{kind:?}");
            assert_eq!(others(kind, "lab", &names), [Names::old(kind, "lab")], "{kind:?}");
            if kind != Kind::Ssh {
                // `ssh` is that kind's own verb; the others name no ssh.
                assert!(![unit, label, description].iter().any(|n| n.contains("ssh")), "{kind:?}");
            }
            let own = Names::of(kind, "lab", Some("backup-sync"));
            assert!([&own.unit, &own.label, &own.description].iter().all(|n| *n == "backup-sync"), "{own:?}");
            // Under a name of one's own, the neutral unit goes too.
            assert_eq!(others(kind, "lab", &own), [names, Names::old(kind, "lab")], "{kind:?}");
        }
        // The old names given back remove the neutral ones alone beside them.
        assert_eq!(others(Kind::Node, "lab", &Names::old(Kind::Node, "lab")), [Names::of(Kind::Node, "lab", None)]);
        assert_eq!(Names::shown(STEM).unit, "pod-agent-VERB-NAME");
        assert_eq!(state_name(STEM, Kind::Node, "lab"), "pod-agent-node-lab");
    }

    /// A name of `--unit-name` that a manager cannot take, or that holds a
    /// suffix of a manager's own, is refused with 64; each sound one passes.
    #[test]
    fn a_name_of_one_s_own_is_checked() {
        let long = "a".repeat(pod_unit::Unit::NAME_MAX + 1);
        for bad in ["", ".hidden", "-x", "a b", "a/b", "a@b", "ünit", "x.service", "X.Plist", long.as_str()] {
            let refusal = check(bad).expect_err(bad);
            assert_eq!(refusal.code, EXIT_USAGE, "{bad:?}");
            assert!(refusal.message.starts_with(FLAG), "{bad:?}: {}", refusal.message);
        }
        let longest = "a".repeat(pod_unit::Unit::NAME_MAX);
        for good in ["backup-sync", "Agent_2", "a.b.c", "podssh-node-lab", longest.as_str()] {
            assert!(check(good).is_ok(), "{good:?}");
        }
    }

    /// A unit of a name that another's unit has in a place that it would
    /// hide is refused with 78 and that file's path; none is refused where
    /// no such file is.
    #[test]
    fn a_name_that_would_hide_another_s_unit_is_refused() {
        let there = |path: &Path| path == Path::new("/usr/lib/systemd/user/pipewire.service");
        let refusal = not_hidden(USER_UNIT_DIRS, "pipewire.service", &there).expect_err("hidden");
        assert_eq!(refusal.code, EX_CONFIG);
        // The path as this platform joins it: Windows writes its separator.
        let path = Path::new("/usr/lib/systemd/user").join("pipewire.service");
        assert!(refusal.message.starts_with(&format!("{} is there", path.display())), "{}", refusal.message);
        assert!(not_hidden(USER_UNIT_DIRS, "pod-agent-node-lab.service", &there).is_ok());
        assert!(not_hidden(SYSTEM_UNIT_DIRS, "pipewire.service", &there).is_ok());
        let agent = |path: &Path| path == Path::new("/Library/LaunchAgents/com.example.x.plist");
        assert!(not_hidden(AGENT_DIRS, "com.example.x.plist", &agent).is_err());
    }
}
