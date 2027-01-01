//! The command-line exec road. Split words before substituting a host so it
//! cannot introduce a new argument. The executable itself is always literal.
use super::args::SshArgs;
use super::control::{Mode, Plan};
use super::dial_program::LIMIT;
use super::options::Settings;
use super::resolve::Transport;
use super::tokens::Tokens;
use super::transport_kind::Program;
use crate::relay_settings::Refusal;

pub(super) fn road(
    cmd: &str,
    args: &SshArgs,
    settings: &Settings,
    tokens: &Tokens,
    other: bool,
    control: &Plan,
) -> Result<Transport, Refusal> {
    admit(args, settings, other, control)?;
    program(cmd, args, settings, &tokens.original, &tokens.host, tokens.port)
}

fn admit(args: &SshArgs, settings: &Settings, other: bool, control: &Plan) -> Result<(), Refusal> {
    if other
        || args.direct
        || args.relay_host.is_some()
        || args.relay_addr.is_some()
        || args.relay_failover.is_some()
        || args.lease_file.is_some()
        || args.ca_file.is_some()
    {
        return Err("ProxyCommand exec: needs one plain SSH destination and no other road or address family".into());
    }
    if control.path.is_some() && (control.mode != Mode::Yes || control.command.is_some()) {
        return Err("ProxyCommand exec: cannot use a preexisting ControlPath; use mux start for this lease".into());
    }
    let user_pin = matches!(settings.user_known_hosts.as_deref(), Some([file]) if !file.is_empty() && !file.eq_ignore_ascii_case("none"));
    let no_global = matches!(settings.global_known_hosts.as_deref(), Some([word]) if word.eq_ignore_ascii_case("none"));
    let strict = settings.strict == Some(podssh_ssh::StrictHostKeyChecking::Yes);
    if !args.pinned && (!user_pin || !no_global || !strict || args.host_key_fingerprint.is_some()) {
        return Err("ProxyCommand exec: requires StrictHostKeyChecking=yes, one UserKnownHostsFile, GlobalKnownHostsFile=none and no fingerprint override".into());
    }
    Ok(())
}

fn program(
    cmd: &str,
    args: &SshArgs,
    settings: &Settings,
    original: &str,
    host: &str,
    port: u16,
) -> Result<Transport, Refusal> {
    let mut words = crate::pipe::address::words(cmd)?;
    if words.first().is_none_or(|program| program.is_empty() || program.contains('%')) {
        return Err("ProxyCommand exec: name the executable literally".into());
    }
    #[cfg(windows)]
    {
        // Pass the checked absolute path to spawn. A second lookup could select a different file.
        words[0] = crate::pipe::local::native_program(&words[0])?;
    }
    for word in &mut words[1..] {
        *word = match word.as_str() {
            "%n" => original.to_owned(),
            "%h" => host.to_owned(),
            "%p" => port.to_string(),
            _ if word.contains('%') => return Err("ProxyCommand exec: use %n, %h or %p as a whole argument".into()),
            _ => continue,
        };
    }
    let limit = settings.connect_timeout.map_or(LIMIT, std::time::Duration::from_secs);
    // The name that the program of a mux reads; `podssh mux` sets it for its
    // engine, whose name is not on this command line.
    Ok(Transport::Exec(Program {
        words,
        share: args.share_carrier,
        carrier: args.jump_proxy.is_some(),
        env: args.dial_env.clone(),
        env_file: args.dial_env_file.clone(),
        machine: args.mux_key.clone(),
        limit,
    }))
}

pub(super) fn fingerprints(args: &SshArgs) -> Result<Vec<String>, String> {
    args.host_key_fingerprint
        .as_deref()
        .map(podssh_ssh::hostkey::parse_fingerprints)
        .transpose()
        .map(Option::unwrap_or_default)
}

pub(super) fn carrier(
    args: &SshArgs,
    settings: &Settings,
    hops: &[podssh_ssh::Hop],
    other: bool,
    control: &Plan,
) -> Result<Transport, Refusal> {
    let cmd =
        args.jump_proxy.as_deref().and_then(|v| v.strip_prefix("exec:")).ok_or("give --jump-proxy exec:PROGRAM")?;
    let list = args.jump.as_deref().filter(|v| *v != "none").ok_or("--jump-proxy needs -J")?;
    // An implicit jump before this one would send the program and trust rule to the wrong server.
    if hops.len() != list.split(',').count()
        || !matches!(settings.proxy_command, None | Some(super::options::ProxyCommand::None))
    {
        return Err("--jump-proxy conflicts with another proxy".into());
    }
    if args.jump_host_key.is_none() || args.jump_login.as_deref() != Some("none") {
        return Err("--jump-proxy needs --jump-host-key SHA256:HASH|any and --jump-login none".into());
    }
    admit(args, settings, other, control)?;
    let original = super::hop::jump_hop(list.split(',').next().unwrap_or_default().trim())?;
    program(cmd, args, settings, &original.host, &hops[0].host, hops[0].port)
}

#[cfg(unix)]
#[test]
fn jump_exec_requires_two_trust_choices() {
    use super::resolve::{resolve, Env};
    let mut args = SshArgs {
        destination: Some("target".into()),
        jump: Some("first@hop:1234".into()),
        pinned: true,
        jump_proxy: Some("exec:program %h %p".into()),
        jump_login: Some("none".into()),
        ..Default::default()
    };
    let env = Env { user: Some("second".into()), ..Env::default() };
    assert!(resolve(&args, &env).is_err());
    args.jump_host_key = Some("any".into());
    let r = resolve(&args, &env).unwrap();
    let Transport::Exec(p) = r.transport else { panic!() };
    assert_eq!(p.words, ["program", "hop", "1234"]);
    assert_eq!(r.options.jump_options[0].user, "first");
    assert_eq!(r.options.user, "second");
    assert_ne!(r.options.strict_host_key_checking, podssh_ssh::StrictHostKeyChecking::No);
    args.pinned = false;
    assert!(resolve(&args, &env).is_err());
}
