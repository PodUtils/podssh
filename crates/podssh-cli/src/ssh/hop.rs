//! The hosts of a command line: a destination, a `-J` hop and a `-W`
//! target, each read before anything connects; and the request of a run.

use podssh_ssh::{Hop, Request, StdioTarget};

use super::args::SshArgs;
use super::options::{parse_port, Settings};

/// `-W` takes `HOST:PORT` or `[ADDR]:PORT`. OpenSSH reads a value with a `/`
/// as a Unix socket on the server, and refuses a value with no port: a host
/// on port 22 would change the meaning of its command line. A `-J` hop is
/// read elsewhere, where a host alone is port 22, as in OpenSSH.
pub(super) fn stdio_forward_form(target: &str) -> Result<(), String> {
    if target.contains('/') {
        return Err(format!("-W {target}: expected HOST:PORT, or the absolute path of a Unix socket on the server"));
    }
    let port = match target.strip_prefix('[') {
        Some(rest) => rest.split_once("]:").map(|(_, port)| port),
        None if target.matches(':').count() > 1 => {
            return Err(format!("-W {target}: expected HOST:PORT; an IPv6 address needs brackets: [ADDR]:PORT"))
        }
        None => target.split_once(':').map(|(_, port)| port),
    };
    match port {
        Some(port) if !port.is_empty() => Ok(()),
        _ => Err(format!("-W {target}: expected HOST:PORT")),
    }
}

/// The scheme of a hop whose SSH is inside TLS (T-372), as stunnel serves
/// it on port 443.
pub const TLS_SCHEME: &str = "ssh+tls://";

/// `[user@]host[:port]`, `[user@][v6]:port` or `ssh://[user@]host[:port]`;
/// and `ssh+tls://[user@]host[:port]`, SSH inside TLS, port 443 by default
/// (T-372). The `host:port` form is podssh's own (OpenSSH would read it as a
/// host name), because the "did you mean" message suggests it. A guest of
/// the jump host before it (T-1085), `vsock://[user@]CID[:PORT]` or
/// `podvm://[user@]BOX[:PORT]`, is the host `vsock/CID` or `podvm/BOX`
/// that the jump host opens, port 22 by default.
pub fn parse_hop(text: &str) -> Result<Hop, String> {
    // First, so that `vsock:///3` is said as a scheme, not as a CID of `/3`.
    if let Some(why) = misspelled_scheme(text) {
        return Err(why);
    }
    if let Some(found) = podssh_ssh::guest::of_url(text) {
        let target = found?;
        return Ok(Hop { user: target.user, host: target.guest.host(), port: target.port.unwrap_or(22), tls: false });
    }
    let original = text;
    let (tls, text) = match text.strip_prefix(TLS_SCHEME) {
        Some(rest) => (true, rest.trim_end_matches('/')),
        None => (false, text.strip_prefix("ssh://").map(|t| t.trim_end_matches('/')).unwrap_or(text)),
    };
    let default_port = if tls { 443 } else { 22 };
    let (user, rest) = match text.rsplit_once('@') {
        Some((u, r)) if !u.is_empty() => (Some(u.to_string()), r),
        Some(_) => return Err(format!("{original:?}: empty user name")),
        None => (None, text),
    };
    let (host, port) = if let Some(inner) = rest.strip_prefix('[') {
        let (h, after) = inner.split_once(']').ok_or_else(|| format!("{original:?}: unclosed '['"))?;
        let port = match after.strip_prefix(':') {
            Some(p) => parse_port(p).ok_or_else(|| format!("{original:?}: {p:?} is not a port"))?,
            None if after.is_empty() => default_port,
            None => return Err(format!("{original:?}: unexpected text after ']'")),
        };
        (h.to_string(), port)
    } else if rest.matches(':').count() == 1 {
        let (h, p) = rest.split_once(':').unwrap_or((rest, "22"));
        (h.to_string(), parse_port(p).ok_or_else(|| format!("{original:?}: {p:?} is not a port"))?)
    } else {
        (rest.to_string(), default_port)
    };
    host_rule(original, &host)?;
    Ok(Hop { user, host, port, tls })
}

/// The schemes of a hop, each read as written: lower case, two slashes.
const SCHEMES: [&str; 4] = ["ssh", "ssh+tls", "vsock", "podvm"];

/// A scheme of [`SCHEMES`] in another case or with one slash or three
/// (`vsock:/3`, `VSOCK://3`), said as such (T-1108): read as `HOST:PORT`, it
/// gave a port of `/3`. A port never starts with `/`, so `HOST:PORT` with a
/// host named `ssh` or `vsock` stays a host.
fn misspelled_scheme(text: &str) -> Option<String> {
    let (scheme, rest) = text.split_once(':')?;
    let known = SCHEMES.iter().find(|s| s.eq_ignore_ascii_case(scheme))?;
    if !rest.starts_with('/') || (scheme == *known && rest.starts_with("//") && !rest.starts_with("///")) {
        return None;
    }
    let meant = format!("{known}://{}", rest.trim_start_matches('/'));
    Some(format!("{text:?}: the scheme is {known}://, in lower case with two slashes: {meant:?}"))
}

/// A `-J` hop of a host; a node is read before (`super::jump`, T-724).
pub(super) fn jump_hop(text: &str) -> Result<Hop, String> {
    parse_hop(text)
}

/// A host that a word names: not empty, and not starting with `-`, which a
/// program would read as a flag (OpenSSH refuses it too). The same rule for a
/// destination, a `-J` hop, a `-W` target and `-o HostName`.
pub(super) fn host_rule(original: &str, host: &str) -> Result<(), String> {
    if host.is_empty() {
        return Err(format!("{original:?}: no host"));
    }
    if host.starts_with('-') {
        return Err(format!("{original:?}: a host name cannot start with '-'"));
    }
    Ok(())
}

/// The request of a run: `-W`, `-N`, a subsystem, a command or a shell.
pub(super) fn request(args: &SshArgs, settings: &Settings, remote_command: Option<&str>) -> Result<Request, String> {
    if let Some(target) = &args.stdio_forward {
        if !args.command.is_empty() {
            return Err("-W cannot be combined with a remote command".into());
        }
        // A path is a Unix socket on the server, as OpenSSH reads it (T-040).
        if target.starts_with('/') {
            return Ok(Request::StdioForward(StdioTarget::Socket(target.clone())));
        }
        stdio_forward_form(target)?;
        let hop = parse_hop(target)?;
        if hop.user.is_some() {
            return Err(format!("-W {target}: expected HOST:PORT"));
        }
        return Ok(Request::StdioForward(StdioTarget::Tcp { host: hop.host, port: hop.port }));
    }
    let command =
        if args.command.is_empty() { remote_command.unwrap_or_default().to_string() } else { args.command.join(" ") };
    if args.no_command || settings.session_type.as_deref() == Some("none") {
        // A command that would not run is refused, as OpenSSH refuses it,
        // never dropped: the run would wait with no sign of why.
        if !args.command.is_empty() {
            let asked = if args.no_command { "-N" } else { "SessionType none" };
            return Err(format!("{asked} runs no command, and a command was given; drop {asked} or the command"));
        }
        return Ok(Request::Nothing);
    }
    if args.subsystem || settings.session_type.as_deref() == Some("subsystem") {
        if command.trim().is_empty() {
            return Err("-s needs the subsystem name as the command, for example: podssh ssh -s host sftp".into());
        }
        return Ok(Request::Subsystem(command.trim().to_string()));
    }
    Ok(if command.is_empty() { Request::Shell } else { Request::Exec(command) })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `ssh+tls://` is a hop of TLS, port 443 when none is given (T-372);
    /// `ssh://` and a bare host stay plain, port 22.
    #[test]
    fn ssh_tls_is_a_hop_of_tls_on_port_443_by_default() {
        let hop = parse_hop("ssh+tls://me@hop.example").unwrap();
        assert_eq!((hop.user.as_deref(), hop.host.as_str(), hop.port, hop.tls), (Some("me"), "hop.example", 443, true));
        let hop = parse_hop("ssh+tls://hop.example:8443/").unwrap();
        assert_eq!((hop.port, hop.tls), (8443, true));
        let hop = parse_hop("ssh+tls://[2001:db8::1]").unwrap();
        assert_eq!((hop.host.as_str(), hop.port, hop.tls), ("2001:db8::1", 443, true));
        assert_eq!(parse_hop("ssh://hop.example").map(|h| (h.port, h.tls)), Ok((22, false)));
        assert_eq!(parse_hop("hop.example").map(|h| (h.port, h.tls)), Ok((22, false)));
        assert!(parse_hop("ssh+tls://@hop.example").is_err());
        assert!(parse_hop("ssh+tls://hop.example:0").is_err());
    }

    /// A guest of the jump host (T-1085) is the hop of its host on the wire,
    /// port 22 by default; systemd's own spelling reads the same, and a
    /// wrong CID is refused with its words.
    #[test]
    fn a_guest_is_a_hop_of_its_host_on_the_wire() {
        let hop = |text| parse_hop(text).map(|h| (h.user, h.host, h.port, h.tls));
        assert_eq!(hop("vsock://3"), Ok((None, "vsock/3".into(), 22, false)));
        assert_eq!(hop("vsock://root@3:2222"), Ok((Some("root".into()), "vsock/3".into(), 2222, false)));
        assert_eq!(hop("podvm://dev"), Ok((None, "podvm/dev".into(), 22, false)));
        assert_eq!(hop("root@vsock/3:2222"), Ok((Some("root".into()), "vsock/3".into(), 2222, false)));
        assert!(parse_hop("vsock://0").unwrap_err().contains("hypervisor"));
        assert!(parse_hop("vsock://3:0").unwrap_err().contains("is not a port"));
    }

    /// A scheme in another case, or with one slash or three, is said with
    /// the form that is meant (T-1108); a host named as a scheme, with its
    /// port, stays a host.
    #[test]
    fn a_misspelled_scheme_is_said_with_the_form_meant() {
        let table: &[(&str, Option<&str>)] = &[
            ("vsock:/3", Some("\"vsock://3\"")),
            ("VSOCK://3", Some("\"vsock://3\"")),
            ("vsock:///3", Some("\"vsock://3\"")),
            ("Podvm://dev", Some("\"podvm://dev\"")),
            ("SSH://me@hop.example", Some("\"ssh://me@hop.example\"")),
            ("ssh+TLS:/hop.example", Some("\"ssh+tls://hop.example\"")),
            ("vsock:2222", None),
            ("ssh:22", None),
            ("vsock://3", None),
            ("ssh://hop.example", None),
        ];
        for (text, meant) in table {
            let said = parse_hop(text);
            match meant {
                Some(meant) => {
                    let why = said.expect_err(text);
                    assert!(why.contains("in lower case with two slashes") && why.ends_with(meant), "{text}: {why}");
                }
                None => assert!(said.is_ok(), "{text}: {said:?}"),
            }
        }
    }

    /// A command that -N or SessionType none would not run is refused, by
    /// the setting that asked for none; with no command each is accepted.
    #[test]
    fn a_command_that_would_not_run_is_refused() {
        for (words, refused) in [
            (&["ssh", "-N", "host", "ls"][..], Some("drop -N or the command")),
            (&["ssh", "-o", "SessionType=none", "host", "ls"], Some("drop SessionType none or the command")),
            (&["ssh", "-N", "host"], None),
            (&["ssh", "-o", "SessionType=none", "host"], None),
        ] {
            let crate::tree::Parsed::Command { ssh: Some(args), .. } = crate::tree::parse(words.iter().copied()) else {
                panic!("{words:?} is no ssh command")
            };
            let mut settings = Settings::default();
            args.options.iter().for_each(|o| settings.apply(o).expect("an option"));
            match (request(&args, &settings, None), refused) {
                (Err(why), Some(says)) => assert!(why.contains(says), "{words:?}: {why}"),
                (Ok(Request::Nothing), None) => {}
                (other, _) => panic!("{words:?}: {other:?}"),
            }
        }
    }
}
