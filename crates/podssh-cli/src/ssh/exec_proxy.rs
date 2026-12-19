//! The command-line exec road. Split words before substituting a host so it
//! cannot introduce a new argument. The executable itself is always literal.
use super::args::SshArgs;
use super::control::{Mode, Plan};
use super::options::Settings;
use super::resolve::Transport;
use super::tokens::Tokens;
use super::transport::{NotReached, Reached};
use crate::relay_settings::Refusal;

pub(super) fn road(
    cmd: &str,
    args: &SshArgs,
    settings: &Settings,
    tokens: &Tokens,
    other: bool,
    control: &Plan,
) -> Result<Transport, Refusal> {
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
    if !user_pin
        || !no_global
        || settings.strict != Some(podssh_ssh::StrictHostKeyChecking::Yes)
        || args.host_key_fingerprint.is_some()
    {
        return Err("ProxyCommand exec: requires StrictHostKeyChecking=yes, one UserKnownHostsFile, GlobalKnownHostsFile=none and no fingerprint override".into());
    }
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
            "%n" => tokens.original.clone(),
            "%h" => tokens.host.clone(),
            "%p" => tokens.port.to_string(),
            _ if word.contains('%') => return Err("ProxyCommand exec: use %n, %h or %p as a whole argument".into()),
            _ => continue,
        };
    }
    Ok(Transport::Exec(words))
}

pub(super) fn reach(words: &[String]) -> Result<Reached, NotReached> {
    let end = crate::pipe::local::proxy(words).map_err(|err| NotReached { lines: vec![err.why], code: err.code })?;
    Ok(Reached::plain(Box::new(crate::pipe::joined::Joined::proxy(end))))
}
