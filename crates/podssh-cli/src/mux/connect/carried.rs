//! The words of a start, as a block of `mux ssh-config` carries them to the
//! `mux connect` that finds no mux: the flags that were given, then the host.
//! ssh runs that line in any directory, so each path is a whole one. The block
//! is a file that people copy, so no word with a password goes into it.

use crate::mux::home;
use crate::mux::MuxArgs;
use crate::relay_settings::Refusal;
use crate::ssh::args::SshArgs;

/// The words for the block of `args`; None where a start of a mux of this host
/// is no help: a machine of the home, which `connect` starts anyhow, and a
/// name of a home with machines that is no machine and has no flags, most often
/// a slip.
pub(super) fn start(args: &MuxArgs) -> Result<Option<Vec<String>>, Refusal> {
    let (host, flags) = (args.host(), words(args)?);
    if args.no_start {
        return match flags.len() > 1 {
            true => Err(Refusal::usage("--no-start: nothing starts the mux, so no flag of a start goes with it")),
            false => Ok(None),
        };
    }
    if let Some(dir) = args.home() {
        let given = flags.len() > 1;
        if home::client::machine_of(&dir, host).is_some() {
            return match given {
                true => Err(Refusal::usage(format!(
                    "{host} is a machine of this home, which has its flags: podssh mux change {host} changes them"
                ))),
                false => Ok(None),
            };
        }
        if !given && home::no_such(&dir, host).is_err() {
            return Ok(None);
        }
    }
    Ok(Some(flags))
}

/// The flags of a start in `args`, and its host as the last word.
pub(super) fn words(args: &MuxArgs) -> Result<Vec<String>, Refusal> {
    let here = std::env::current_dir().unwrap_or_default();
    let mut words = Vec::new();
    let mut add = |flag: &str, value: Option<&str>| -> Result<(), Refusal> {
        if value.is_some_and(holds_a_password) {
            return Err(Refusal::usage(format!(
                "{flag}: a password in a URL cannot stand in the block, which others may read"
            )));
        }
        words.extend([flag].into_iter().chain(value).map(String::from));
        Ok(())
    };
    let SshArgs { port, login, identity_files, options, long_options, config, jump, .. } = &args.ssh;
    let ssh = &args.ssh;
    let path = |path: &str| crate::detach::cwd::from_anywhere(path, &here);
    let ahead = args.ahead.map(|n| n.to_string());
    for (flag, value) in [
        ("--mux-key", &args.mux_key),
        ("--control-persist", &args.control_persist),
        ("--ahead", &ahead),
        ("-p", port),
        ("-l", login),
        ("-J", jump),
        ("--jump-proxy", &ssh.jump_proxy),
        ("--jump-host-key", &ssh.jump_host_key),
        ("--jump-login", &ssh.jump_login),
        ("--login-method", &ssh.login_method),
        ("--dial-env-file", &ssh.dial_env_file),
        ("--relay-host", &ssh.relay_host),
        ("--relay-failover", &ssh.relay_failover),
        ("--relay-addr", &ssh.relay_addr),
        ("--node-key", &ssh.node_key),
    ] {
        if let Some(value) = value {
            add(flag, Some(value))?;
        }
    }
    for (flag, value) in [
        ("--lock-file", &args.lock_file),
        ("-F", config),
        ("--ca-file", &ssh.ca_file),
        ("--pair-file", &ssh.pair_file),
        ("--client-key", &ssh.client_key),
    ] {
        if let Some(value) = value {
            add(flag, Some(&path(value)))?;
        }
    }
    for entry in &ssh.dial_env {
        add("--dial-env", Some(entry))?;
    }
    for file in identity_files {
        add("-i", Some(&path(file)))?;
    }
    for option in options.iter().chain(long_options) {
        if option.trim_start().to_ascii_lowercase().starts_with("setenv") {
            return Err(Refusal::usage("-o SetEnv: a mux sends no variable of its own; give it to ssh"));
        }
        add("-o", Some(&crate::detach::cwd::option_from_anywhere(option, &here)))?;
    }
    for (flag, given) in [
        ("--share-carrier", ssh.share_carrier),
        ("--direct", ssh.direct),
        ("--no-e2e", ssh.no_e2e),
        ("--no-resume", ssh.no_resume),
        ("--no-reconnect", args.no_reconnect),
    ] {
        if given {
            add(flag, None)?;
        }
    }
    let host = ssh.destination.as_deref().unwrap_or_default();
    if holds_a_password(host) {
        return Err(Refusal::usage("the host holds a password, which cannot stand in the block"));
    }
    words.push(host.to_string());
    Ok(words)
}

/// `scheme://user:password@...` anywhere in `text`.
fn holds_a_password(text: &str) -> bool {
    text.match_indices("://").any(|(at, sign)| {
        let authority = text[at + sign.len()..].split(['/', '?', '#', ' ']).next().unwrap_or_default();
        authority.rsplit_once('@').is_some_and(|(user, _)| user.contains(':'))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree::{parse, Parsed};

    fn given(line: &[&str]) -> MuxArgs {
        let argv: Vec<&str> = ["mux", "ssh-config", "--home", "/none"].iter().chain(line).copied().collect();
        let Parsed::Mux(mut args) = parse(argv) else { panic!("{line:?}") };
        crate::mux::check(&mut args).unwrap();
        *args
    }

    /// Each flag of a start that `mux` takes is in the block, or it is refused:
    /// one that vanished would start another mux than was asked for.
    #[test]
    fn a_block_carries_each_flag_of_a_start() {
        use crate::flags::MUX_FLAGS;
        let own = [
            "home",
            "wait",
            "result",
            "id",
            "verbose",
            "quiet",
            "json",
            "all",
            "start",
            "no-start",
            "force-tty",
            "stdin-null",
            "disable-tty",
            "escape-char",
            "record",
            "allow-proxy-command",
        ];
        let machines = [
            "drain",
            "processes",
            "dials",
            "env-keep",
            "host-key",
            "each",
            "prune",
            "replace",
            "while-pid",
            "until-idle",
            "idle-limit",
            "valid-until",
            "silent-limit",
            "dial-limit",
            "answer-limit",
            "fallback",
            "alias",
        ];
        let forwards = ["forward-local", "dynamic-forward", "forward-remote"];
        let others = [&own[..], &machines, &forwards].concat();
        for row in MUX_FLAGS.iter().filter(|row| !others.contains(&row.long)) {
            let value = match row.long {
                "option" => Some("Port=7"),
                "port" | "ahead" => Some("7"),
                "relay-failover" => Some("serial"),
                "control-persist" => Some("10m"),
                "lock-file" | "identity-file" | "config" | "ca-file" | "pair-file" | "client-key" => {
                    Some(if cfg!(windows) { r"C:\f" } else { "/f" })
                }
                _ => row.arg.map(|_| "x"),
            };
            let flag = row.short.map_or_else(|| format!("--{}", row.long), |c| format!("-{c}"));
            let line: Vec<&str> = [flag.as_str()].into_iter().chain(value).collect();
            let got = words(&given(&[&line[..], &["box"]].concat())).unwrap();
            assert_eq!(got, [&line[..], &["box"]].concat(), "{flag}");
        }
    }

    #[test]
    fn a_path_is_whole_and_a_password_is_refused() {
        let here = std::env::current_dir().unwrap();
        let there = |name: &str| here.join(name).display().to_string();
        let got = words(&given(&["-i", "k", "-F", "none", "-o", "UserKnownHostsFile=a ~/b", "box"])).unwrap();
        let known = format!("UserKnownHostsFile={} ~/b", there("a"));
        assert_eq!(got, ["-F", "none", "-i", &there("k"), "-o", &known, "box"]);
        for (line, refused) in [
            (&["--relay-host", "wss://a:b@relay", "box"][..], true),
            (&["-o", "ProxyCommand=exec:/p --proxy http://a:b@h:1", "box"], true),
            (&["-o", "SetEnv=TOKEN=x", "box"], true),
            (&["-o", "ProxyCommand=exec:/p --url http://h:1/a@b:c", "box"], false),
            (&["ssh://ann@box:22"], false),
        ] {
            assert_eq!(words(&given(line)).is_err(), refused, "{line:?}");
        }
    }
}
