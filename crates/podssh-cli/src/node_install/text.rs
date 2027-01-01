//! The text of each kind of service (T-121, T-393, T-820), built on each
//! system so that each is tested on each: the node's words with each file by
//! its absolute path, and the [`pod_unit::Unit`] from which `pod-unit`
//! renders a user unit of systemd, the lines of the crontab, a LaunchAgent
//! of launchd and a task of the Task Scheduler, each with its own quoting.
//! None holds a token: the words are the run's flags, and its variables are
//! in the file of `--env-file`. Each starts the run again whenever it ends,
//! with no limit of starts: a tunnel that stays down locks its server out.

use std::path::Path;

#[cfg(test)]
pub(super) use pod_unit::cron::WATCHDOG;
pub(super) use pod_unit::quote::{sh_word, windows_word};
#[cfg(test)]
pub(super) use pod_unit::quote::{systemd_word, xml};

use super::names::Names;
use super::{Kind, Spec};
use crate::node::NodeArgs;
use crate::relay_settings::Refusal;

/// The start of the first line of a systemd unit that older podssh wrote,
/// passed to `pod-unit` as an older mark so `--install` and `--uninstall`
/// still recognize units written before the move to `pod-unit`.
pub(super) const UNIT_MARK: &str = "# Written by podssh ";

/// The start of the comment of a LaunchAgent that older podssh wrote,
/// passed to `pod-unit` as an older mark. A comment of XML may hold no `--`.
pub(super) const PLIST_MARK: &str = "<!-- Written by podssh";

/// The node's words for its service: NAME, each TARGET and the flags of this
/// run, each file by its absolute path, as the service does not start in
/// this directory; then `--env-file`. Each field is named here with no `..`,
/// so that a new flag does not compile until somebody says what the service
/// gets of it (T-1412).
pub(super) fn service_args(args: &NodeArgs, name: &str, env_file: &Path) -> Result<Vec<String>, Refusal> {
    let NodeArgs {
        targets,
        access_hosts,
        relay_addr,
        ca_file,
        pair_file,
        key,
        allow,
        revoked,
        shares,
        iroh_key,
        iroh_allow,
        iroh_relay,
        derp_server,
        gsr_secret_file,
        frp,
        pairs,
        mint,
        publish_tls,
        acme,
        acme_directory,
        routes,
        routes_exclude,
        spares,
        resume_deadline,
        caller_line,
        net_url,
        net_owner,
        net_ttl,
        net_stale,
        plain,
        iroh,
        derp,
        opentunnel,
        pinggy,
        serveo,
        ssh_j,
        localhost_run,
        sandhole,
        srv_us,
        tunnl_gg,
        localtunnel,
        hostc,
        bore,
        gsr,
        quick_tunnel,
        warp,
        relay,
        allow_private,
        no_e2e,
        sshd,
        exit,
        verbose,
        // What the installer reads itself.
        name: _,
        install: _,
        uninstall: _,
        print_unit: _,
        system: _,
        run_as: _,
        unit_name: _,
        env_file: _,
        // What a run with --install refuses before this (`prepare`, `node_ask`,
        // `node_carrier`, the grants of `node_grant` and the detached start).
        temporary: _,
        ephemeral_key: _,
        iroh_ephemeral: _,
        ask: _,
        carrier: _,
        grant_to: _,
        grant_route: _,
        grant_for: _,
        detach: _,
        detach_name: _,
        refused: _,
        // The service's manager starts the run again by itself.
        restart: _,
    } = args;
    let mut words = vec!["node".to_string(), name.to_string()];
    words.extend(targets.iter().cloned());
    let mint = mint.as_deref().map(mint_of).transpose()?;
    let values = [
        ("--relay-addr", relay_addr),
        ("--iroh-relay", iroh_relay),
        ("--derp-server", derp_server),
        ("--resume-deadline", resume_deadline),
        // The exit's ranges (T-431).
        ("--routes", routes),
        // What `--routes auto` leaves out (T-1095): the service finds again at each start.
        ("--routes-exclude", routes_exclude),
        // The sessions that its relay readies ahead (T-650).
        ("--spares", spares),
        // The caller's line on a route to a Unix socket (T-714).
        ("--caller-line", caller_line),
        ("--mint", &mint),
        ("--publish-tls", publish_tls),
        ("--acme", acme),
        ("--acme-directory", acme_directory),
        // The net's document at a URL (T-715).
        ("--net-url", net_url),
        ("--net-owner", net_owner),
        ("--net-ttl", net_ttl),
        ("--net-stale", net_stale),
    ];
    for (flag, value) in values {
        if let Some(value) = value {
            words.extend([flag.to_string(), value.clone()]);
        }
    }
    let files = [
        ("--ca-file", ca_file),
        ("--pair-file", pair_file),
        ("--key", key),
        ("--allow", allow),
        ("--revoked", revoked),
        ("--iroh-key", iroh_key),
        ("--iroh-allow", iroh_allow),
        // The node's share file (T-433), which `podssh share` edits.
        ("--shares", shares),
        // The GSRN road's secret (T-707) and the frps' file: the path, never the text.
        ("--gsr-secret-file", gsr_secret_file),
        ("--frp", frp),
        ("--pairs", pairs),
    ];
    for (flag, value) in files {
        if let Some(value) = value {
            words.extend([flag.to_string(), whole(flag, value)?]);
        }
    }
    // The hosts of Cloudflare Access (T-718): host names alone; the
    // credentials' files go in the file of variables.
    for host in access_hosts {
        words.extend(["--access-host".to_string(), host.clone()]);
    }
    let switches = [
        ("--plain", plain),
        ("--iroh", iroh),
        ("--derp", derp),
        ("--opentunnel", opentunnel),
        ("--pinggy", pinggy),
        ("--serveo", serveo),
        ("--ssh-j", ssh_j),
        ("--localhost-run", localhost_run),
        ("--sandhole", sandhole),
        ("--srv-us", srv_us),
        ("--tunnl-gg", tunnl_gg),
        ("--localtunnel", localtunnel),
        ("--hostc", hostc),
        ("--bore", bore),
        ("--gsr", gsr),
        ("--quick-tunnel", quick_tunnel),
        ("--warp", warp),
        ("--relay", relay),
        ("--allow-private", allow_private),
        ("--no-e2e", no_e2e),
        ("--sshd", sshd),
        ("--exit", exit),
        ("--verbose", verbose),
    ];
    for (flag, on) in switches {
        if *on {
            words.push(flag.to_string());
        }
    }
    words.extend(["--env-file".to_string(), env_file.display().to_string()]);
    one_line(&words)?;
    Ok(words)
}

/// The path `value` of `flag`, whole.
fn whole(flag: &str, value: &str) -> Result<String, Refusal> {
    std::path::absolute(value)
        .map(|path| path.display().to_string())
        .map_err(|e| Refusal::config(format!("{flag} {value}: {}", podssh_ws::text::said(&e))))
}

/// The word of `--mint` with the file of its `keys:FILE` by its whole path; a
/// list at a URL, and each other word, stay.
pub(super) fn mint_of(word: &str) -> Result<String, Refusal> {
    match mint_file(word) {
        Some((head, file)) => Ok(format!("{head}{}", whole("--mint", file)?)),
        None => Ok(word.to_string()),
    }
}

/// The head and the FILE of a `--mint` that names a file: none for another
/// word and for a URL, whose scheme the relay role reads in any case.
pub(super) fn mint_file(word: &str) -> Option<(&'static str, &str)> {
    let (head, file) = ["keys:", "net,keys:"].into_iter().find_map(|head| Some((head, word.strip_prefix(head)?)))?;
    let scheme = file.get(..8).unwrap_or(file).to_ascii_lowercase();
    let url = scheme.starts_with("http://") || scheme == "https://";
    (!file.is_empty() && !url).then_some((head, file))
}

/// No word with a line break, which no service's command can hold.
pub(super) fn one_line(words: &[String]) -> Result<(), Refusal> {
    match words.iter().find(|w| w.contains(['\n', '\r', '\0'])) {
        Some(bad) => {
            Err(Refusal::usage(format!("--install: {bad:?} has a line break, which no service's command can hold")))
        }
        None => Ok(()),
    }
}

/// The `pod-unit` mark (`podssh node`, `podssh ssh`, `podssh serve`,
/// `podssh pipe`): holds no `--` even when a pair's name contains `--`.
pub(super) fn mark(kind: Kind) -> String {
    format!("podssh {}", kind.verb())
}

/// The pre-`pod-unit` crontab comment (T-393) above the two lines of `kind`'s
/// `name`, kept as an older mark so `--install` and `--uninstall` find it.
pub(super) fn cron_mark(kind: Kind, name: &str) -> String {
    let (made, removes) = (kind.install_words(name), kind.uninstall_words(name));
    format!("# podssh {made} wrote the lines below; podssh {removes} removes them")
}

/// The T-121 crontab comment above its one `@reboot` line, kept as an older
/// mark so `--install` and `--uninstall` still find it.
pub(super) fn old_cron_mark(kind: Kind, name: &str) -> String {
    let (made, removes) = (kind.install_words(name), kind.uninstall_words(name));
    format!("# podssh {made} wrote the line below; podssh {removes} removes it")
}

/// The pre-`pod-unit` Windows task description, kept as an older mark so
/// `--install` and `--uninstall` recognize tasks written by older podssh.
pub(super) fn old_task_mark(kind: Kind, name: &str) -> String {
    format!("podssh {} {name}; podssh {} removes it", kind.verb(), kind.uninstall_words(name))
}

/// The identity and older marks of a service of `kind` and `name`, under
/// `names` (T-1175), used as the base of [`pod_unit`] and for removals
/// (which have no command). The mark stays podssh's under any name: it is
/// how an install and a removal know a unit of their own.
pub(super) fn base_unit(kind: Kind, name: &str, names: &Names, program: &Path) -> pod_unit::Unit {
    let mut unit = pod_unit::Unit::new(&names.unit, program, &mark(kind))
        .older_mark(UNIT_MARK)
        .older_mark(PLIST_MARK)
        .older_mark(&cron_mark(kind, name))
        .older_mark(&old_cron_mark(kind, name))
        .older_mark(&old_task_mark(kind, name));
    unit.label = Some(names.label.clone());
    unit.description = names.description.clone();
    unit
}

/// The names of `spec`'s unit: those of `--unit-name`, else the neutral
/// ones.
pub(super) fn names_of(spec: &Spec) -> Names {
    Names::of(spec.kind, &spec.name, spec.unit_name.as_deref())
}

/// The `pod_unit::Unit` of a user service from `spec`, with podssh's
/// hardening choices (`AF_NETLINK` for `--exit`, `--routes`, `--iroh`;
/// session relaxations for `serve`).
pub(super) fn pod_unit(spec: &Spec) -> Result<pod_unit::Unit, Refusal> {
    let mut unit = base_unit(spec.kind, &spec.name, &names_of(spec), &spec.exe).args(&spec.args);
    unit.dir = spec.dir.clone();
    // T-718: keep exit 77 from looping every 5 s on bad or revoked Cloudflare
    // Access credentials; services without `--access-host` keep `64 78`.
    if spec.args.iter().any(|w| w == crate::access::HOST_FLAG || w.starts_with("--access-host=")) {
        unit.restart.prevent = vec![64, 77, 78];
    }
    super::system_text::apply_hardening(spec, &mut unit.hardening)?;
    Ok(unit)
}

/// The user unit of systemd, rendered by `pod-unit`.
pub(super) fn unit(spec: &Spec) -> Result<String, Refusal> {
    pod_unit::systemd::render(&pod_unit(spec)?).map_err(super::refusal_of)
}

/// The lines of the crontab, rendered by `pod-unit`: one at boot and the
/// watchdog each 5 minutes.
#[cfg(test)]
pub(super) fn cron_lines(spec: &Spec) -> Result<Vec<String>, Refusal> {
    pod_unit::cron::lines(&pod_unit(spec)?).map_err(super::refusal_of)
}

/// `table` without the lines of `kind`'s `name`, then with `lines` when
/// given, through `pod_unit::cron::table`.
#[cfg(test)]
pub(super) fn cron_table(table: &str, kind: Kind, name: &str, lines: Option<&[String]>) -> (String, bool) {
    let unit = base_unit(kind, name, &Names::of(kind, name, None), Path::new("/usr/bin/podssh"));
    pod_unit::cron::table(table, &unit, lines)
}

/// The XML of the Windows task at logon, rendered by `pod-unit`.
#[cfg(test)]
pub(super) fn task_xml(spec: &Spec, user: &str) -> Result<String, Refusal> {
    pod_unit::windows::task_xml(&pod_unit(spec)?, user).map_err(super::refusal_of)
}

/// The LaunchAgent plist, rendered by `pod-unit`.
#[cfg(test)]
pub(super) fn plist(spec: &Spec, label: &str, log: &Path) -> Result<String, Refusal> {
    let mut unit = pod_unit(spec)?;
    unit.label = Some(label.to_string());
    unit.log = Some(log.to_path_buf());
    pod_unit::launchd::render(&unit).map_err(super::refusal_of)
}

/// The binary, then the words.
fn command(spec: &Spec) -> impl Iterator<Item = String> + '_ {
    std::iter::once(spec.exe.display().to_string()).chain(spec.args.iter().cloned())
}

/// The command to run at login, in this system's shell.
pub(super) fn login_line(spec: &Spec) -> String {
    let words: Vec<String> =
        command(spec).map(|w| if cfg!(windows) { windows_word(&w) } else { sh_word(&w) }).collect();
    let line = words.join(" ");
    match spec.dir.as_ref().map(|dir| dir.display().to_string()) {
        Some(dir) if cfg!(windows) => format!("cd /d {} && {line}", windows_word(&dir)),
        Some(dir) => format!("cd {} && {line}", sh_word(&dir)),
        None => line,
    }
}
