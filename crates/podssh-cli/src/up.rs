//! `podssh up [NAME]` (T-1162, GitHub #396): this host as a node of the net,
//! in one command. It is `serve NAME` with the defaults of a net, in one
//! place and with no second path to the server: the node's name, the net's
//! document (`--net-url` and `--net-owner`, else `NetUrl` and `NetOwner` of
//! the settings file, else the document that this host holds), the DERP road
//! beside the pair's, and with `--service` the unit of `serve NAME
//! --install`. The member's tag is the owner's to give in the net's policy,
//! never the host's, so `up` has no `--tag`. A flag that `serve` has and
//! `up` has not stays on `serve`.

use std::io::Write;

use clap::ArgMatches;

use crate::net::{remote, store};
use crate::node::NodeArgs;
use crate::relay_settings::Refusal;
use crate::serve::ServeArgs;
use crate::settings::Defaults;

/// Every value `podssh up` accepts, as typed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UpArgs {
    /// The word NAME, and `--name NAME`.
    pub label: Option<String>,
    pub name: Option<String>,
    pub service: bool,
    pub net_url: Option<String>,
    pub net_owner: Option<String>,
    pub allow: Option<String>,
    pub print_unit: bool,
    pub system: bool,
    pub run_as: Option<String>,
    pub refused: Vec<(String, &'static str, &'static str)>,
}

impl UpArgs {
    pub fn from_matches(matches: &ArgMatches, refused: Vec<(String, &'static str, &'static str)>) -> Self {
        let get = |id: &str| matches.get_one::<String>(id).cloned();
        UpArgs {
            label: get("label"),
            name: get("name"),
            service: matches.get_flag("service"),
            net_url: get("net-url"),
            net_owner: get("net-owner"),
            allow: get("allow"),
            print_unit: matches.get_flag("print-unit"),
            system: matches.get_flag("system"),
            run_as: get("run-as"),
            refused,
        }
    }
}

/// The node's name: the word, or `--name`, never two that differ; with
/// neither, `from_key` gives the member that this host's key names (T-1181).
fn name_of(args: &UpArgs, from_key: &dyn Fn() -> Result<String, Refusal>) -> Result<String, Refusal> {
    match (&args.label, &args.name) {
        (Some(word), Some(flag)) if word != flag => {
            Err(Refusal::usage(format!("NAME {word:?} and --name {flag:?} differ: give the node's name once")))
        }
        (Some(name), _) | (None, Some(name)) => {
            crate::pairs::check_label(name)?;
            Ok(name.clone())
        }
        (None, None) => from_key(),
    }
}

/// The net that the node takes, checked before anything is read or made:
/// a URL (flag or settings) with its owner, else a document held here. With
/// neither, one line says what is missing (64).
fn net_check(args: &UpArgs, file: &Defaults, held: bool) -> Result<(), Refusal> {
    let node = NodeArgs { net_url: args.net_url.clone(), net_owner: args.net_owner.clone(), ..NodeArgs::default() };
    match remote::plan_with(&node, file)? {
        Some(_) => Ok(()),
        None if held => Ok(()),
        None => Err(Refusal::usage(
            "no net: give --net-url URL and --net-owner KEY, set NetUrl and NetOwner in the settings file, or take \
             the owner's document first (podssh net join)",
        )),
    }
}

/// The flags that go with a unit alone (64).
fn unit_flags(args: &UpArgs) -> Result<(), Refusal> {
    if (args.system || args.run_as.is_some()) && !(args.service || args.print_unit) {
        return Err(Refusal::usage("--system and --run-as go with --service or --print-unit"));
    }
    Ok(())
}

/// The words of `serve NAME` that this run stands for. `--print-unit` goes
/// with no `--install` in serve, so a run that prints makes nothing.
fn serve_of(args: &UpArgs, name: &str) -> ServeArgs {
    let mut serve = ServeArgs { name: Some(name.to_string()), ..ServeArgs::default() };
    serve.net.url = args.net_url.clone();
    serve.net.owner = args.net_owner.clone();
    // The DERP road needs no pair, so the node is reachable with no step of
    // `podssh relay pair`; a pair kept under NAME still serves beside it.
    serve.node.node.derp = true;
    serve.node.node.allow = args.allow.clone();
    serve.service.install = args.service && !args.print_unit;
    serve.print_unit = args.print_unit;
    serve.up_linger = args.service && !args.system && !args.print_unit;
    serve.system = args.system;
    serve.run_as = args.run_as.clone();
    serve
}

/// The serve that `args` stands for, after its checks.
pub(crate) fn serve_args(args: &UpArgs, file: &Defaults, held: bool) -> Result<ServeArgs, Refusal> {
    serve_args_with(args, file, held, &crate::up_name::from_net)
}

/// [`serve_args`] with the finder of a name that the host's key gives.
fn serve_args_with(
    args: &UpArgs,
    file: &Defaults,
    held: bool,
    from_key: &dyn Fn() -> Result<String, Refusal>,
) -> Result<ServeArgs, Refusal> {
    let name = name_of(args, from_key)?;
    unit_flags(args)?;
    net_check(args, file, held)?;
    Ok(serve_of(args, &name))
}

/// The roads that `up` turns on, as one line says them.
fn roads(paired: bool) -> &'static str {
    if paired {
        "the relay's pair road and the DERP road"
    } else {
        "the DERP road"
    }
}

/// The door of a node with no `--allow`, read before serve's own, so that
/// the line names `up` and what to give (T-1233). A node key that is
/// missing is made here and shown, as it is in no net yet; a net by `--net-url`
/// is read by the node later, so only a key just made is refused for it.
fn door_check(args: &UpArgs, name: &str) -> Result<(), Refusal> {
    if args.allow.is_some() {
        return Ok(());
    }
    let place = crate::channel::node_place(name, None, false)?;
    let key = crate::channel::load_node_key(&place)?;
    let me = key.identity.public();
    let kept = key.path.as_deref().map_or_else(String::new, |p| format!(" (kept in {})", p.display()));
    let why = match crate::net::admit::member_door(&me) {
        Ok(_) => return Ok(()),
        Err(_) if args.net_url.is_some() && !key.made => return Ok(()),
        Err(why) if key.made => format!("this host's node key {me}{kept} is new, and {why}"),
        Err(why) => why,
    };
    Err(Refusal::usage(format!(
        "{why}: the net's policy is the door, and no client can come in; the owner of the net runs \
         podssh net add {name} {me}, or give --allow FILE"
    )))
}

/// `podssh up`: its code.
pub fn run(args: &UpArgs, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let serve = match serve_args(args, crate::settings::here(), store::held_or_none().is_some()) {
        Ok(serve) => serve,
        Err(refusal) => return refusal.report("up", err),
    };
    let name = serve.name.clone().unwrap_or_default();
    if serve.print_unit {
        return crate::node_install::print::serve(&serve, out, err);
    }
    if let Err(refusal) = door_check(args, &name) {
        return refusal.report("up", err);
    }
    // One line each: the name, the roads, the clients; the unit's place is
    // the line of the install that follows.
    let _ = writeln!(err, "podssh up: {name}: a node of the net");
    let _ = writeln!(err, "podssh up: {name}: roads: {}", roads(crate::pairs::stored(&name).is_ok()));
    // Which key of a client the net names, and that a login is apart (T-1220).
    let _ = writeln!(err, "podssh up: {name}: {}", crate::net::member_key::NODE_LINE);
    crate::serve_service::run(&serve, out, err)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Value;

    /// A fingerprint that the settings file takes (settings_tests.rs).
    const OWNER: &str = "SHA256:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA";

    fn up(words: &[(&str, &str)]) -> UpArgs {
        let mut args = UpArgs::default();
        for (flag, value) in words {
            let value = Some(value.to_string());
            match *flag {
                "label" => args.label = value,
                "name" => args.name = value,
                "net-url" => args.net_url = value,
                "net-owner" => args.net_owner = value,
                "allow" => args.allow = value,
                "run-as" => args.run_as = value,
                other => panic!("{other}"),
            }
        }
        args
    }

    /// One rule: what `up` refuses before it reads or makes anything, and the
    /// one line that says it.
    #[test]
    fn the_checks_refuse_in_one_line_with_64() {
        let service = |args: UpArgs| UpArgs { service: true, ..args };
        let held = true;
        let none = Defaults::default();
        let table: Vec<(UpArgs, bool, &str)> = vec![
            (up(&[]), held, "stand-in: no NAME"),
            (up(&[("label", "a"), ("name", "b")]), held, "differ"),
            (up(&[("label", "Not A Label!")]), held, "label"),
            (up(&[("label", "w")]), !held, "no net: give --net-url"),
            (up(&[("label", "w"), ("net-owner", OWNER)]), held, "go with --net-url"),
            (up(&[("label", "w"), ("net-url", "http://n.example/d"), ("net-owner", OWNER)]), held, "TLS alone"),
            (up(&[("label", "w"), ("net-url", "https://n.example/d")]), !held, "--net-owner"),
            (UpArgs { system: true, ..up(&[("label", "w")]) }, held, "go with --service or --print-unit"),
            (up(&[("label", "w"), ("run-as", "u")]), held, "go with --service or --print-unit"),
            (service(up(&[])), held, "stand-in: no NAME"),
        ];
        for (args, held, says) in table {
            let no_key = || Err(Refusal::usage("stand-in: no NAME"));
            let refusal = serve_args_with(&args, &none, held, &no_key).expect_err(says);
            assert_eq!(refusal.code, crate::exit_codes::EXIT_USAGE, "{says}");
            assert!(refusal.message.contains(says), "{says}: {}", refusal.message);
            assert!(!refusal.message.contains('\n'), "one line: {}", refusal.message);
        }
    }

    /// The net may come from the settings file or from a document held, and
    /// the run is then serve NAME with the net's defaults, whatever `up` was
    /// asked to make.
    #[test]
    fn a_net_from_any_place_gives_serve_of_the_name() {
        let file = Defaults {
            net_url: Some(Value { text: "https://n.example/d".into(), at: "f:1".into() }),
            net_owner: Some(Value { text: OWNER.into(), at: "f:2".into() }),
            ..Defaults::default()
        };
        let flags = up(&[("label", "w1"), ("net-url", "https://n.example/d"), ("net-owner", OWNER), ("allow", "k")]);
        let table: Vec<(UpArgs, Defaults, bool)> = vec![
            (flags.clone(), Defaults::default(), false),
            (up(&[("name", "w1"), ("allow", "k")]), file.clone(), false),
            (up(&[("label", "w1"), ("allow", "k")]), Defaults::default(), true),
        ];
        for (args, file, held) in table {
            let serve = serve_args_with(&args, &file, held, &|| panic!("a name was given")).unwrap();
            assert_eq!(serve.name.as_deref(), Some("w1"));
            assert!(serve.node.node.derp, "a road that needs no pair");
            assert_eq!(serve.node.node.allow.as_deref(), Some("k"));
            assert_eq!((serve.net.url, serve.net.owner), (args.net_url, args.net_owner));
            assert!(!serve.service.install && !serve.print_unit, "no unit unless asked");
        }
    }

    /// `--service` installs, `--print-unit` prints and installs nothing, as
    /// serve refuses the two together.
    #[test]
    fn the_unit_flags_become_the_flags_of_serve() {
        let base = up(&[("label", "w1"), ("net-url", "https://n.example/d"), ("net-owner", OWNER)]);
        let table = [
            (UpArgs { service: true, ..base.clone() }, true, false, true),
            (UpArgs { print_unit: true, ..base.clone() }, false, true, false),
            (UpArgs { service: true, print_unit: true, ..base.clone() }, false, true, false),
        ];
        // up_linger (T-1207): only an install that makes a user unit turns lingering on.
        for (args, install, print, linger) in table {
            let serve = serve_args(&args, &Defaults::default(), false).unwrap();
            assert_eq!(
                (serve.service.install, serve.print_unit, serve.up_linger),
                (install, print, linger),
                "{args:?}"
            );
        }
        let system = UpArgs { service: true, system: true, run_as: Some("u".into()), ..base };
        let serve = serve_args(&system, &Defaults::default(), false).unwrap();
        assert!(serve.system && serve.run_as.as_deref() == Some("u") && !serve.up_linger);
    }

    /// With no NAME, the name is the finder's (T-1181); a name given is
    /// never looked up, and a finder that refuses stops the run.
    #[test]
    fn no_name_is_the_name_that_the_host_s_key_gives() {
        let base = up(&[("net-url", "https://n.example/d"), ("net-owner", OWNER)]);
        let found = serve_args_with(&base, &Defaults::default(), false, &|| Ok("w9".to_string())).unwrap();
        assert_eq!(found.name.as_deref(), Some("w9"));
        let refused = serve_args_with(&base, &Defaults::default(), false, &|| Err(Refusal::usage("none")));
        assert_eq!(refused.unwrap_err().message, "none");
        let word = UpArgs { label: Some("w1".into()), ..base };
        let given = serve_args_with(&word, &Defaults::default(), false, &|| panic!("looked up")).unwrap();
        assert_eq!(given.name.as_deref(), Some("w1"));
    }
}
