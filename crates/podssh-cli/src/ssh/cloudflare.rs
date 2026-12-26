//! `podssh ssh cf://[user@]HOST` (T-264): SSH to a service that Cloudflare's
//! `cloudflared` publishes under HOST, the name of a tunnel's `ssh://` or
//! `tcp://` rule, over the WebSocket that `cloudflared access tcp` opens, with
//! no program of Cloudflare's, through `HTTPS_PROXY` when one is set
//! (`podssh_ws::cloudflare`). A name behind Cloudflare Access needs a service
//! token, or a token of a user made on another host
//! (`cloudflared access token -app=https://HOST`): the browser login of
//! Access cannot run in a cage. Each credential comes from the environment or
//! a file, never from the command line. The host key is recorded under HOST,
//! as with OpenSSH's `ProxyCommand cloudflared access ssh --hostname %h`.
//! A podssh node behind HOST (`podssh node --quick-tunnel`, T-300) greets
//! with the resumable layer first, and the session runs in it ([`layer`]).

mod layer;

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use podssh_relay::session::client;
use podssh_relay::session::resume::Next;
use podssh_ssh::Log;
use podssh_ws::client::{ConnectError, DEFAULT_IDLE_TIMEOUT};
use podssh_ws::cloudflare::{self, Access};
use podssh_ws::{ProxyChoice, Trust};
use tokio::io::DuplexStream;

use super::resolve::{Env, Transport};
use super::transport::{NotReached, Reached};
use crate::access;
use crate::exitmap::sysexits;

/// The form of a destination on this road.
pub const SCHEME: &str = "cf://";
/// A service token of Cloudflare Access: its id and its secret.
pub const CLIENT_ID_ENV: &str = "PODSSH_CF_ACCESS_CLIENT_ID";
pub const CLIENT_SECRET_ENV: &str = "PODSSH_CF_ACCESS_CLIENT_SECRET";
/// A token of a user (`cloudflared access token -app=https://HOST`), or the
/// file that holds one.
pub const TOKEN_ENV: &str = "PODSSH_CF_ACCESS_TOKEN";
pub const TOKEN_FILE_ENV: &str = "PODSSH_CF_ACCESS_TOKEN_FILE";

/// `cf://[user@]HOST` as the user and HOST, in lower case; `None` for each
/// other destination.
pub fn destination(text: &str) -> Result<Option<(Option<String>, String)>, String> {
    let Some(rest) = text.strip_prefix(SCHEME) else { return Ok(None) };
    let rest = rest.trim_end_matches('/');
    let (user, host) = match rest.rsplit_once('@') {
        Some((user, host)) if !user.is_empty() => (Some(user.to_string()), host),
        Some(_) => return Err(format!("{text:?}: empty user name")),
        None => (None, rest),
    };
    if host.is_empty() {
        return Err(format!("{text:?}: no HOST after {SCHEME}"));
    }
    if host.contains(':') {
        return Err(format!("{text:?}: a tunnel has no port here: its rule names the service"));
    }
    let host = dns_name(host).map_err(|why| format!("{text:?}: HOST is the DNS name of the tunnel's rule: {why}"))?;
    Ok(Some((user, host)))
}

/// HOST of `cf://HOST` and of a net's `--tunnel-host` (T-1116), which
/// Cloudflare's edge serves by its name: two labels or more, each 1 to 63
/// letters, digits and '-', not first or last '-', 253 at most; in lower
/// case, a trailing dot taken off. An address (its last label all digits)
/// and `localhost` are no tunnel's name.
pub fn dns_name(host: &str) -> Result<String, String> {
    let name = host.strip_suffix('.').unwrap_or(host).to_ascii_lowercase();
    if name.len() > 253 {
        return Err(format!("a name of {} characters, 253 at most", name.len()));
    }
    if !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.') {
        return Err("a name of letters, digits, '-' and '.' alone".into());
    }
    let labels: Vec<&str> = name.split('.').collect();
    let last = labels.last().copied().unwrap_or_default();
    if labels.len() < 2 || last == "localhost" {
        return Err("a tunnel's name has a dot, as ssh.example.org, and is not localhost".into());
    }
    for label in &labels {
        if label.is_empty() {
            return Err("an empty label: two dots, or a dot first".into());
        }
        if label.len() > 63 {
            return Err(format!("a label of {} characters, 63 at most", label.len()));
        }
        if label.starts_with('-') || label.ends_with('-') {
            return Err(format!("the label {label:?} begins or ends with '-'"));
        }
    }
    if last.bytes().all(|b| b.is_ascii_digit()) {
        return Err("an address, not a name".into());
    }
    Ok(name)
}

/// The road of `cf://HOST`: the WebSocket alone, from this host, so no
/// `--direct`, `-J`, port, `HostName` or address family applies.
pub(super) fn transport(r: &super::node::Ask<'_>, env: &Env) -> Result<Transport, String> {
    let why = if r.args.direct {
        Some("--direct cannot reach a Cloudflare tunnel: its road is the WebSocket")
    } else if r.jumps > 0 {
        Some("a Cloudflare tunnel cannot be reached through a -J hop yet")
    } else if r.port {
        Some("a tunnel has no port here: its rule names the service")
    } else if r.host_name {
        Some("-o HostName cannot apply to a Cloudflare tunnel")
    } else if r.family.is_some() {
        Some("-4 and -6 do not apply: Cloudflare's edge dials the service")
    } else if r.args.no_e2e {
        Some("--no-e2e cannot go with it: a quick tunnel's node always runs the end-to-end channel")
    } else {
        None
    };
    if let Some(why) = why {
        return Err(format!("{SCHEME}{}: {why}", r.label));
    }
    let trust = match super::resolve::ca_file(r.args, env) {
        Some(file) => Trust::File(file.into()),
        None => Trust::Default,
    };
    // The channel of a node behind the name, if the far end greets so.
    let channel = super::iroh::channel_ask(r.args).map_err(|why| format!("{SCHEME}{}: {why}", r.label))?;
    Ok(Transport::Cloudflare { host: r.label.to_string(), trust, channel })
}

/// The credentials of Cloudflare Access, as `read` gives each variable: a
/// value, else the file of its `_FILE` variable (T-718). A refusal names the
/// variable, never the value.
pub fn access_from(read: &dyn Fn(&str) -> Option<String>) -> Result<Access, String> {
    let client_id = access::value_or_file(read, CLIENT_ID_ENV, access::CLIENT_ID_FILE_ENV)?;
    let client_secret = access::value_or_file(read, CLIENT_SECRET_ENV, access::CLIENT_SECRET_FILE_ENV)?;
    if client_id.is_some() != client_secret.is_some() {
        return Err(format!(
            "{CLIENT_ID_ENV} and {CLIENT_SECRET_ENV} go together, or the files of {} and {}: a service token of \
             Cloudflare Access is both",
            access::CLIENT_ID_FILE_ENV,
            access::CLIENT_SECRET_FILE_ENV
        ));
    }
    let token = access::value_or_file(read, TOKEN_ENV, TOKEN_FILE_ENV)?;
    Ok(Access { client_id, client_secret, token })
}

/// Why the tunnel of `host` did not take the session, and the code of a
/// command that says so: 77 for a refusal of Cloudflare Access, 69 else.
pub fn refusal(host: &str, e: &ConnectError) -> (String, i32) {
    match e {
        ConnectError::Refused { status, body, .. } if cloudflare::refused_by_access(*status, body) => {
            let said = if body.is_empty() { String::new() } else { format!(", {body}") };
            (
                format!(
                    "{SCHEME}{host}: Cloudflare Access refused the session (HTTP {status}{said}): give a service \
                     token in {CLIENT_ID_ENV} and {CLIENT_SECRET_ENV} (or the files of {} and {}), or a token of \
                     `cloudflared access token -app=https://{host}` in {TOKEN_ENV} or the file of {TOKEN_FILE_ENV}",
                    access::CLIENT_ID_FILE_ENV,
                    access::CLIENT_SECRET_FILE_ENV
                ),
                sysexits::EX_NOPERM,
            )
        }
        ConnectError::Refused { status, body, .. } => {
            let said = if body.is_empty() { String::new() } else { format!(": {body}") };
            (
                format!("{SCHEME}{host}: the tunnel did not take the session: HTTP {status}{said}"),
                sysexits::EX_UNAVAILABLE,
            )
        }
        other => (format!("{SCHEME}{host}: {other}"), sysexits::EX_UNAVAILABLE),
    }
}

/// The stream to the service of `host`'s tunnel: the bytes of the far end
/// as they are, or, when its first frame is the resumable layer's
/// `GREETING`, the session of a podssh node in the layer, carried to a new
/// WebSocket after each lost one. `opts` is the run's, whose offer of kept
/// shells and notice of silence the layer feeds.
pub(super) async fn reach(
    host: &str,
    trust: &Trust,
    ask: &crate::channel::Ask,
    opts: &podssh_ssh::options::Options,
    log: &Arc<Log>,
) -> Result<Reached, NotReached> {
    if podssh_relay::open::offline() {
        let line = podssh_relay::open::offline_line();
        return Err(NotReached { lines: vec![line], code: sysexits::EX_UNAVAILABLE });
    }
    let access = access_from(&access::var).map_err(|why| NotReached { lines: vec![why], code: sysexits::EX_CONFIG })?;
    log.verbose(&format!("connecting to {SCHEME}{host} over its Cloudflare tunnel"));
    let link = open(host, &access, trust).await.map_err(|(line, code)| NotReached { lines: vec![line], code })?;
    log.verbose(&format!("the tunnel of {host} took the session"));
    let shown = format!("{SCHEME}{host}");
    let greeted = client::greeted(link).await.map_err(|e| NotReached {
        lines: vec![format!("{shown}: {}", podssh_ws::text::said(&e))],
        code: sysexits::EX_UNAVAILABLE,
    })?;
    if !greeted.layer() {
        // cloudflared's service: SSH, which speaks first, or silence.
        if ask.node_key.is_some() {
            let line = format!("{shown}: --node-key names a podssh node, but the far end greets with no layer");
            return Err(NotReached { lines: vec![line], code: sysexits::EX_NOPERM });
        }
        // An exit's word goes in the channel, which only a podssh node runs
        // (T-459): a service of cloudflared would take the session with no exit.
        if ask.route.as_deref().is_some_and(|word| word.contains(':')) {
            let line = format!("{shown}: --exit names a podssh node, but the far end greets with no layer");
            return Err(NotReached { lines: vec![line], code: sysexits::EX_NOPERM });
        }
        return Ok(Reached {
            stream: Box::new(greeted.rewound()),
            relay: None,
            direct_proxy: None,
            direct: false,
            layer: None,
        });
    }
    log.verbose(&format!("{shown}: the far end greets with the resumable layer: a podssh node"));
    let say_line = |line: String| log.info(&format!("{shown}: {line}"));
    // A quick tunnel's name lives one run of its node: its pin guards that
    // run's later sessions, and --node-key the first.
    let channel = ask
        .operator(crate::channel::Expect::Pinned(shown.clone()), &say_line)
        .map_err(|why| NotReached { lines: vec![format!("{shown}: {why}")], code: sysexits::EX_CONFIG })?;
    let dial = redial(host, &access, trust);
    let shared = layer::Shared { offer: opts.keep.offer.clone(), silence: opts.silence.clone() };
    match layer::carry(greeted, dial, channel, shared, shown.clone(), log.clone()).await {
        Ok((stream, done)) => {
            Ok(Reached { stream: Box::new(stream), relay: None, direct_proxy: None, direct: false, layer: Some(done) })
        }
        Err(why) => Err(NotReached { lines: vec![format!("{shown}: {why}")], code: sysexits::EX_UNAVAILABLE }),
    }
}

/// The link after a lost one, each time the layer asks: a new WebSocket to
/// `host`'s tunnel. `podssh ssh` and the sessions of an exit behind a quick
/// tunnel (`crate::exit::tunnel`, T-459) carry their layer so.
pub(crate) fn redial(host: &str, access: &Access, trust: &Trust) -> impl FnMut() -> Dialled + Send + 'static {
    let (host, access, trust) = (host.to_string(), access.clone(), trust.clone());
    move || {
        let (host, access, trust) = (host.clone(), access.clone(), trust.clone());
        Box::pin(async move {
            match open(&host, &access, &trust).await {
                Ok(link) => Next::Link(link),
                // Access refuses again: no new link can come.
                Err((line, sysexits::EX_NOPERM)) => Next::Stop(line),
                Err((line, _)) => Next::Retry(line),
            }
        })
    }
}

/// One dial of [`redial`].
pub(crate) type Dialled = Pin<Box<dyn Future<Output = Next<DuplexStream>> + Send>>;

/// A new WebSocket to the service of `host`'s tunnel, as bytes; else the
/// line that says why not, and its code. The quick tunnel of a node's
/// record is one too (T-445).
pub(crate) async fn open(host: &str, access: &Access, trust: &Trust) -> Result<DuplexStream, (String, i32)> {
    let timeout = podssh_relay::open::CONNECT_TIMEOUT;
    match cloudflare::connect(host, access, trust, &ProxyChoice::FromEnvironment, timeout, Some(DEFAULT_IDLE_TIMEOUT))
        .await
    {
        Ok(session) => Ok(podssh_ssh::relay_stream::spawn(session).0),
        Err(e) => Err(refusal(host, &e)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cloudflare_destination_is_a_dns_name_with_no_port() {
        assert_eq!(destination("cf://ssh.example.org").unwrap(), Some((None, "ssh.example.org".into())));
        assert_eq!(
            destination("cf://me@SSH.Example.org/").unwrap(),
            Some((Some("me".into()), "ssh.example.org".into()))
        );
        assert_eq!(destination("ssh.example.org").unwrap(), None);
        for bad in
            ["cf://", "cf://@h.example", "cf://h.example:22", "cf://h.example/x", "cf://localhost", "cf://-h.example"]
        {
            assert!(destination(bad).is_err(), "{bad}");
        }
    }

    /// One table of a tunnel's name (T-1116): `cf://HOST` and the net's
    /// `--tunnel-host` read it by [`dns_name`].
    #[test]
    fn a_tunnel_s_name_is_a_dns_name_and_no_address() {
        let (label63, label64) = ("a".repeat(63), "a".repeat(64));
        let (long, longer) = (vec!["a".repeat(61); 4].join("."), vec!["a".repeat(61); 5].join("."));
        assert_eq!((long.len(), longer.len()), (247, 309));
        let full = format!("{label63}.example.org");
        for (host, want) in [
            ("ssh.example.org", "ssh.example.org"),
            ("SSH.Example.ORG", "ssh.example.org"),
            ("ssh.example.org.", "ssh.example.org"),
            ("lab-tunnel.example.test", "lab-tunnel.example.test"),
            ("1e100.example", "1e100.example"),
            (full.as_str(), full.as_str()),
            (long.as_str(), long.as_str()),
        ] {
            assert_eq!(dns_name(host).as_deref(), Ok(want), "{host}");
        }
        for (host, says) in [
            (format!("{label64}.example.org"), "a label of 64 characters"),
            (longer, "a name of 309 characters, 253 at most"),
            ("127.0.0.1".into(), "an address"),
            ("10.0.0.1.".into(), "an address"),
            ("localhost".into(), "not localhost"),
            ("localhost.".into(), "not localhost"),
            ("lab.localhost".into(), "not localhost"),
            ("lab".into(), "has a dot"),
            ("".into(), "has a dot"),
            (".".into(), "has a dot"),
            ("a..example.org".into(), "an empty label"),
            (".example.org".into(), "an empty label"),
            ("ssh.example.org..".into(), "an empty label"),
            ("-ssh.example.org".into(), "begins or ends with '-'"),
            ("ssh-.example.org".into(), "begins or ends with '-'"),
            ("ssh_1.example.org".into(), "letters, digits"),
            ("[::1]".into(), "letters, digits"),
            ("t\u{e9}l\u{e9}.example".into(), "letters, digits"),
        ] {
            match dns_name(&host) {
                Err(why) => assert!(why.contains(says), "{host}: {why}"),
                Ok(name) => panic!("{host}: taken as {name}"),
            }
        }
        assert!(destination("cf://127.0.0.1").unwrap_err().contains("an address"));
        assert_eq!(destination("cf://ssh.example.org.").unwrap(), Some((None, "ssh.example.org".into())));
    }

    #[test]
    fn cloudflare_credentials_name_their_variable_and_never_the_value() {
        let env = |pairs: &'static [(&'static str, &'static str)]| {
            move |name: &str| pairs.iter().find(|(n, _)| *n == name).map(|(_, v)| v.to_string())
        };
        let none = access_from(&env(&[])).unwrap();
        assert!(none.client_id.is_none() && none.token.is_none());
        let service =
            access_from(&env(&[(CLIENT_ID_ENV, " id.access "), (CLIENT_SECRET_ENV, "secret-value")])).unwrap();
        assert_eq!(service.client_id.as_deref().map(String::as_str), Some("id.access"));
        let half = access_from(&env(&[(CLIENT_ID_ENV, "id.access")])).unwrap_err();
        assert!(half.contains(CLIENT_ID_ENV) && half.contains(CLIENT_SECRET_ENV), "{half}");
        let spaced = access_from(&env(&[(TOKEN_ENV, "a token with spaces")])).unwrap_err();
        assert!(spaced.contains(TOKEN_ENV) && !spaced.contains("with spaces"), "{spaced}");
        let missing = access_from(&env(&[(TOKEN_FILE_ENV, "no-such-file-of-this-test")])).unwrap_err();
        assert!(missing.contains(TOKEN_FILE_ENV), "{missing}");
    }

    #[test]
    fn cloudflare_token_comes_from_its_file_and_the_variable_wins() {
        let file = std::env::temp_dir().join(format!("podssh-cf-token-{}", std::process::id()));
        std::fs::write(&file, "token.from.the-file\n").unwrap();
        // A secret file is closed to others, or it is refused (T-1081).
        #[cfg(unix)]
        std::fs::set_permissions(&file, <std::fs::Permissions as std::os::unix::fs::PermissionsExt>::from_mode(0o600))
            .unwrap();
        let path = file.to_string_lossy().into_owned();
        let read = |var: Option<&'static str>| {
            let path = path.clone();
            move |name: &str| match name {
                TOKEN_FILE_ENV => Some(path.clone()),
                TOKEN_ENV => var.map(str::to_string),
                _ => None,
            }
        };
        let from_file = access_from(&read(None)).unwrap();
        assert_eq!(from_file.token.as_deref().map(String::as_str), Some("token.from.the-file"));
        let from_var = access_from(&read(Some("token.of-the.variable"))).unwrap();
        assert_eq!(from_var.token.as_deref().map(String::as_str), Some("token.of-the.variable"));
        let _ = std::fs::remove_file(&file);
    }
}
