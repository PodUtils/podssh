//! `podssh serve NAME --install` and `--uninstall` (T-1076, GitHub #371):
//! serve NAME as a service of the host, through the installer of
//! `podssh node` and `pod-unit`, with no second installer. A user's service
//! is the first way that a probe finds (a user unit of systemd, a
//! LaunchAgent, the crontab); with `--system --run-as USER`, a system unit
//! of systemd that runs as USER, with USER's numeric UID written out where
//! the unit names the runtime directory. The unit runs serve NAME with the
//! flags of this run, each file by its absolute path, and `--env-file`: the
//! variables that serve reads (the proxy, the relay, the places of podssh's
//! files) go into a private file, so that no token is in a unit. A run with
//! `--env-file` holds a lock beside that file, so that a second start of the
//! same service ends at once.

use std::io::Write;
use std::path::{Path, PathBuf};

use super::system::{self, Probes};
use super::{env, lock, text, Kind, Spec};
use crate::relay_settings::Refusal;
use crate::serve::ServeArgs;

/// `podssh serve NAME --install`, `--uninstall`, each with or without
/// `--system`, and a `--system` or `--run-as` that goes with neither.
pub(crate) fn dispatch(args: &ServeArgs, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let flags = &args.service;
    let (installing, removing) = (flags.install, flags.uninstall);
    if let Err(refusal) = system::flags(installing, removing, false, args.system, args.run_as.as_deref()) {
        return refusal.report("serve", err);
    }
    match (installing, removing) {
        (true, true) => Refusal::usage("--install and --uninstall: give one").report("serve", err),
        (false, true) => match label(args, "--uninstall") {
            Ok(name) if args.system => {
                system::uninstall(Kind::Serve, &name, flags.unit_name.as_deref(), &Probes::host(), err)
            }
            Ok(name) => super::uninstall(Kind::Serve, &name, flags.unit_name.as_deref(), err),
            Err(refusal) => refusal.report("serve", err),
        },
        (true, false) if args.system => system::install_serve(args, err),
        (true, false) => match user_service(args) {
            Ok((spec, notes)) => super::install_with(&spec, &notes, args.up_linger, out, err),
            Err(refusal) => refusal.report("serve", err),
        },
        // system::flags refuses a --system or a --run-as with neither.
        (false, false) => {
            Refusal::usage("--system goes with --install, --uninstall or --print-unit").report("serve", err)
        }
    }
}

/// The label of a unit's serve NAME, checked: a unit runs serve NAME in the
/// foreground, so the flags of a run of another kind are refused (64).
pub(super) fn label(args: &ServeArgs, flag: &str) -> Result<String, Refusal> {
    if args.stdio {
        return Err(Refusal::usage(format!(
            "{flag} with --stdio: a unit runs serve NAME, the node of a pair; --stdio serves one ProxyCommand"
        )));
    }
    if !args.listen.is_empty() {
        return Err(Refusal::usage(format!(
            "{flag} with --listen: a unit runs serve NAME, the node of a pair, which listens on nothing"
        )));
    }
    let service = &args.service;
    let refused = [
        (service.detach, "--detach", "a service runs serve in the foreground, and its manager starts it again"),
        (
            service.env_file.is_some(),
            "--env-file",
            "it is the file that --install writes for the service: give it to serve alone",
        ),
        (service.reap, "--reap", "the service's manager reaps the orphans of its sessions"),
    ];
    if let Some((_, named, why)) = refused.iter().find(|(given, ..)| *given) {
        return Err(Refusal::usage(format!("{flag} with {named}: {why}")));
    }
    let name = args.name.clone().ok_or_else(|| Refusal::usage(format!("{flag} needs NAME, the label of a pair")))?;
    crate::pairs::check_label(&name)?;
    if let Some(unit) = &service.unit_name {
        super::names::check(unit)?;
    }
    if !service.uninstall {
        // The words that a run of serve NAME refuses, before a service of them.
        crate::serve_service::usage(args)?;
    }
    Ok(name)
}

/// The service's command: serve NAME and the flags of this run, then
/// `--env-file FILE`.
pub(super) fn spec(args: &ServeArgs, name: &str, env_file: PathBuf) -> Result<Spec, Refusal> {
    let mut words = super::print::serve_words(args, name)?;
    words.extend(["--env-file".to_string(), env_file.display().to_string()]);
    text::one_line(&words)?;
    let exe = super::this_binary()?;
    let unit_name = args.service.unit_name.clone();
    Ok(Spec {
        kind: Kind::Serve,
        name: name.to_string(),
        exe,
        args: words,
        dir: None,
        env_file,
        unit_name,
        named: Vec::new(),
    })
}

/// This user's service: the pair is read first, as a pair that is missing
/// makes a service that fails at each start (T-1024); then the file of the
/// variables is written.
fn user_service(args: &ServeArgs) -> Result<(Spec, Vec<String>), Refusal> {
    let name = label(args, "--install")?;
    unit_checks(args, &name)?;
    let mut notes = Vec::new();
    let node = crate::serve_node::node_of(args, &name);
    super::door::sources(&node, &super::Target::User, &mut notes)?;
    super::door::of_serve(&node, &name, &super::Target::User, &mut notes)?;
    if let Ok(pair) = crate::pairs::stored(&name) {
        notes.push(format!(
            "the pair expires at {}: then serve exits with 77, and the service starts it again, in vain until a new \
             pair (podssh relay pair {name}), which its next start takes",
            crate::pairs::utc(pair.expires_ms)
        ));
    }
    let pin = super::door::pin(node.net_url.is_some());
    // The words are refused before the file is written.
    super::print::serve_words(args, &name)?;
    let env_file = super::env_file(Kind::Serve, &name, pin, &mut notes)?;
    Ok((spec(args, &name, env_file)?, notes))
}

/// The checks of this user's unit of serve NAME that read no host, made
/// alike by `--install` and `--print-unit` (T-1107): the token of
/// `--tunnel-token-file` through the reader of secret files (78 for a file
/// that is missing, a link, or one that others can read), then a road that
/// carries serve's sessions, the pair kept under NAME or another (78,
/// T-1024). A system unit is not judged here: its USER reads both, from
/// USER's own files, which this user may not read.
pub(super) fn unit_checks(args: &ServeArgs, name: &str) -> Result<(), Refusal> {
    if let Some(path) = args.node.tunnel_token_file.as_deref() {
        // Read to be judged, and dropped: the unit names the file alone.
        crate::funnel::read_token(path)?;
    }
    match crate::node_serve::no_road(&crate::serve_node::node_of(args, name)) {
        Some(refusal) => Err(refusal),
        None => Ok(()),
    }
}

/// `--env-file FILE` of a run of serve NAME: its variables set in this
/// process before anything else, then, when `hold` (not the parent of
/// `--detach`, not the run that a reaper started), the lock beside FILE.
/// `Some(code)` ends the run: a file that is refused, or a second start of
/// the same service, which ends with 0.
pub(crate) fn env_file(args: &ServeArgs, hold: bool, err: &mut dyn Write) -> Option<i32> {
    let file = args.service.env_file.as_deref()?;
    if args.name.is_none() {
        let why = "--env-file is the file of a service of serve NAME: give NAME";
        return Some(Refusal::usage(why).report("serve", err));
    }
    if let Err(refusal) = env::apply(Path::new(file)) {
        return Some(refusal.report("serve", err));
    }
    if hold {
        return lock::enter("serve", Some(file), err);
    }
    None
}
