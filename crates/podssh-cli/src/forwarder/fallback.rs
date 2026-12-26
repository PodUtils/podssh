//! The fallback to the forwarders that the binary names (T-370), by the
//! operator's ruling Q56: when each relay host failed, podssh tries them in
//! order, after the relay hosts and before the run ends, and says so on
//! stderr with each one's name; the Wisp demo server last, never first, by
//! the ruling Q65 (T-438), then the public Wisp servers of `pod-services`
//! ([`super::public`], T-535, Q75). Only where the relay was podssh's own
//! choice: not for relay hosts that the user names (`--relay-host`,
//! `PODSSH_RELAY`, `RelayHost`), whose road stays theirs alone, nor with
//! `-4` or `-6`, nor when `PODSSH_FORWARDER_FALLBACK`, or
//! `ForwarderFallback` of the settings file, says no. A failure that a
//! forwarder would share (a bad setting, a target that cannot go) ends the
//! run as before, and so does a relay host's answer about the target (its
//! 502, or its refusal of the target by policy), which no forwarder mends:
//! the fallback follows only a failure where no relay host answered about
//! the target (Q69, T-509). Each forwarder has [`EACH_WAIT`]. No relay
//! token goes to a forwarder. Then the `ws://` form of each one whose host
//! passed a probe with no TLS (T-326, [`super::cleartext`]), and last of all
//! the public proxy nodes of the lists ([`super::nodes`], T-574, Q78).

use std::io::Write;
use std::sync::Arc;
use std::time::Duration;

use podssh_relay::open::{Failure, OpenError};
use podssh_relay::relay::RelayList;
use podssh_ssh::Log;
use podssh_ws::forwarder::{builtin, Carried, Dial, ForwarderError, Template};
use podssh_ws::{ConnectError, Trust};

use crate::exitmap::sysexits::{EX_NOPERM, EX_UNAVAILABLE};
use crate::relay_settings::Refusal;
use crate::settings::Defaults;
use crate::ssh::transport::{NotReached, Reached};

/// The variable that turns the fallback off.
pub const FALLBACK_ENV: &str = "PODSSH_FORWARDER_FALLBACK";

/// The bound of each forwarder's attempt in the fallback, its dial and its
/// first word together, so that a run with no road ends within the time its
/// line names.
pub const EACH_WAIT: Duration = Duration::from_secs(10);

/// The variable of the process.
pub fn env_value() -> Option<String> {
    std::env::var(FALLBACK_ENV).ok()
}

/// yes or no, as the variable and the settings file write it.
pub fn word(text: &str) -> Option<bool> {
    match text.trim().to_ascii_lowercase().as_str() {
        "yes" | "on" | "true" | "1" => Some(true),
        "no" | "off" | "false" | "0" => Some(false),
        _ => None,
    }
}

/// Whether the fallback is on: the variable, else the settings file, else
/// yes. Another word is a configuration error (78).
pub fn on_from(env: Option<String>, file: &Defaults) -> Result<bool, Refusal> {
    if let Some(value) = env.filter(|v| !v.trim().is_empty()) {
        return word(&value).ok_or_else(|| Refusal::config(format!("{FALLBACK_ENV}={value}: yes or no")));
    }
    match &file.forwarder_fallback {
        Some(v) => {
            word(&v.text).ok_or_else(|| Refusal::config(format!("{}: ForwarderFallback {:?}: yes or no", v.at, v.text)))
        }
        None => Ok(true),
    }
}

/// Whether a relay host of `failure` answered about the target: its 502
/// (it could not reach the target, or resolve its name), or its refusal of
/// the target by its policy (a blocked range, a port not allowed). Each
/// forwarder would get the target for nothing, as none reaches it better.
/// A refused token, a 5xx of the relay's own, a dial, TLS, a time-out and
/// an upgrade say nothing of the target.
pub fn answered(failure: &Failure) -> bool {
    failure.attempts.iter().any(|t| about_the_target(&t.error))
}

/// Whether `e` is a relay's answer about the target, as [`answered`] reads
/// each attempt.
pub fn about_the_target(e: &OpenError) -> bool {
    match e {
        // The relay dials the target before its upgrade: its 502 is the
        // target's, as the record of failures takes it.
        OpenError::Connect { error: ConnectError::Refused { status: 502, .. }, .. } => true,
        // A proxy's page that says "blocked" is no word of the relay's (T-1258).
        OpenError::Connect { error: ConnectError::Refused { status, body, .. }, .. } => {
            podssh_relay::open::way::policy(*status, body)
        }
        _ => false,
    }
}

/// Why the fallback does not follow a failure of `relays`, or `None` when
/// it does. `code` is the relay's failure, as `proxy` exits with it: an
/// unavailable relay, or a refusal of it, a forwarder may not share;
/// `answered`, whether a relay host answered about the target.
pub fn not_after(relays: &RelayList, family: Option<u8>, code: i32, answered: bool) -> Option<&'static str> {
    if relays.explicit {
        Some("the relay hosts are the user's")
    } else if family.is_some() {
        Some("-4 and -6 ask the relay for a family")
    } else if !matches!(code, EX_UNAVAILABLE | EX_NOPERM) {
        Some("the failure would be a forwarder's too")
    } else if answered {
        Some("a relay host answered about the target, which no forwarder reaches better")
    } else if podssh_relay::open::offline() {
        Some("PODSSH_OFFLINE is set")
    } else if !on_from(env_value(), crate::settings::here()).unwrap_or(false) {
        Some("it is turned off")
    } else {
        None
    }
}

/// The line that says the fallback, before its first dial: what goes to
/// whom, and the bound of the wait.
pub fn announce(target: &str) -> String {
    announce_with(target, &super::public::forwarders())
}

/// [`announce`] with the public Wisp servers `public`, which follow the
/// forwarders that the binary names.
pub fn announce_with(target: &str, public: &[super::Forwarder]) -> String {
    format!(
        "each relay host failed: podssh sends {target} to the public forwarders of other products, in order: {}{}, \
         {} s at most each; {FALLBACK_ENV}=no turns this off",
        builtin::words(),
        super::public::words_of(public),
        EACH_WAIT.as_secs()
    )
}

/// One forwarder's session in the fallback, its dial and its first word
/// within [`EACH_WAIT`].
pub async fn bounded(template: &Template, host: &str, port: u16, dial: &Dial) -> Result<Carried, ForwarderError> {
    match tokio::time::timeout(EACH_WAIT, podssh_ws::forwarder::open(template, host, port, dial)).await {
        Ok(opened) => opened,
        Err(_) => Err(ForwarderError::Answer(format!("no session within {} s", EACH_WAIT.as_secs()))),
    }
}

/// The one line of a fallback that no forwarder carried: each forwarder's
/// reason, in order ([`failed_line`] says each with no "(os error N)").
pub fn none_carried(target: &str, what: &str, failures: &[String]) -> String {
    format!("no forwarder carried the {what} to {target}: {}", failures.join("; "))
}

/// The line of a forwarder that failed: pod-egress's own, which gives the
/// system's words with no "(os error N)" (T-1120; T-1049 took it off here),
/// and a proxy's page of markup said as a page (T-1286): the CONNECT to a
/// forwarder is the proxy's refusal, as the relay's is.
pub fn failed_line(e: &ForwarderError, name: &str) -> String {
    podssh_ws::text::pages_said(&e.line(name))
}

/// The stream to `host:port` through the forwarders that the binary names,
/// once each relay host failed with `failed`, none of them with a word
/// about the target (`answered`, [`answered`]); else `failed`. Its lines
/// are said first, as the forwarders' lines follow them; the code stays the
/// relay's, so a run that none carries ends as it did.
pub async fn after_relay(
    failed: NotReached,
    answered: bool,
    relays: &RelayList,
    family: Option<u8>,
    trust: &Trust,
    to: (&str, u16),
    log: &Arc<Log>,
) -> Result<Reached, NotReached> {
    after_relay_in(failed, answered, relays, family, trust, to, log, &super::public::forwarders()).await
}

/// [`after_relay`] with the public Wisp servers `public` named, so that a
/// test passes stand-ins.
#[allow(clippy::too_many_arguments)]
pub async fn after_relay_in(
    failed: NotReached,
    answered: bool,
    relays: &RelayList,
    family: Option<u8>,
    trust: &Trust,
    (host, port): (&str, u16),
    log: &Arc<Log>,
    public: &[super::Forwarder],
) -> Result<Reached, NotReached> {
    if let Some(why) = not_after(relays, family, failed.code, answered) {
        log.verbose(&format!("the public forwarders are not tried: {why}"));
        return Err(failed);
    }
    for line in &failed.lines {
        log.error(line);
    }
    let target = podssh_ws::dial::authority(host, port);
    log.info(&announce_with(&target, public));
    let code = failed.code;
    let wss = super::public::chain(super::builtins(), public);
    if let Ok(reached) = super::reach::carry(&wss, trust, host, port, log, true).await {
        return Ok(reached);
    }
    // Their ws:// form, last, where a probe with no TLS passed (T-326).
    let forms = super::cleartext::passed(&mut |line: &str| log.verbose(line)).await;
    if !forms.is_empty() {
        log.info(&super::cleartext::announce(&target, &forms));
        if let Ok(reached) = super::reach::carry(&forms, trust, host, port, log, true).await {
            return Ok(reached);
        }
    }
    // The public proxy nodes of the lists, last of all (T-574, Q78).
    let ran = super::nodes::announcement(&target).is_some();
    match super::nodes::after_stream(&target, trust, (host, port), log).await {
        Some(reached) => Ok(reached),
        None => {
            // The round's reasons are for -v: the run ends on its failure,
            // not on the announcement of the last road tried (T-1287).
            if ran {
                log.error(&ended_line(&target, failed.lines.last().map(String::as_str)));
            }
            Err(NotReached { lines: Vec::new(), code })
        }
    }
}

/// The last line of a run that no road carried: what failed first, the
/// relay's own line, and that the roads after it carried nothing either.
pub fn ended_line(target: &str, relay: Option<&str>) -> String {
    let after = "no forwarder and no public node carried it either (-v says why each failed)";
    match relay {
        Some(line) => format!(
            "the session to {target} was not carried: {}; {after}",
            podssh_ws::text::pages_said(line.trim_end_matches('.'))
        ),
        None => format!("the session to {target} was not carried: {after}"),
    }
}

/// `podssh proxy`'s fallback: the pipe through the forwarders that the
/// binary names once each relay host failed with `code`, none of them with
/// a word about the target (`answered`); else `code`.
pub async fn after_relay_pipe(
    code: i32,
    answered: bool,
    relays: &RelayList,
    (host, port): (&str, u16),
    trust: &Trust,
    err: &mut dyn Write,
) -> i32 {
    after_relay_pipe_in(code, answered, relays, (host, port), trust, err, &super::public::forwarders()).await
}

/// [`after_relay_pipe`] with the public Wisp servers `public` named.
pub async fn after_relay_pipe_in(
    code: i32,
    answered: bool,
    relays: &RelayList,
    (host, port): (&str, u16),
    trust: &Trust,
    err: &mut dyn Write,
    public: &[super::Forwarder],
) -> i32 {
    if not_after(relays, None, code, answered).is_some() {
        return code;
    }
    let target = podssh_ws::dial::authority(host, port);
    let _ = writeln!(err, "podssh: {}", announce_with(&target, public));
    let mut say = |line: &str| {
        let _ = writeln!(err, "podssh: {line}");
    };
    let mut opened =
        super::pipe::open(&super::public::chain(super::builtins(), public), host, port, trust, true, &mut say).await;
    if opened.is_err() {
        // Their ws:// form, last, where a probe with no TLS passed (T-326).
        let forms = super::cleartext::passed(&mut |_: &str| {}).await;
        if !forms.is_empty() {
            say(&super::cleartext::announce(&target, &forms));
            opened = super::pipe::open(&forms, host, port, trust, true, &mut say).await;
        }
    }
    match opened {
        Ok((end, name)) => {
            let _ = writeln!(err, "podssh: the forwarder {name} carries the pipe to {target}, in place of the relay");
            super::pipe::carry(end, err).await
        }
        // No round of the public proxy nodes for a pipe (T-574's Decision): a pipe
        // carries any stream, and a node is a third party that would read one
        // that is not SSH; `podssh ssh` alone takes them, its stream is SSH's.
        Err(_) => code,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exitmap::sysexits::EX_CONFIG;
    use crate::settings::Value;

    #[test]
    fn the_fallback_is_on_unless_the_variable_or_the_file_says_no() {
        let none = Defaults::default();
        assert_eq!(on_from(None, &none), Ok(true));
        assert_eq!(on_from(Some("  ".into()), &none), Ok(true), "an empty variable is no variable");
        assert_eq!(on_from(Some("No".into()), &none), Ok(false));
        let off = Defaults { forwarder_fallback: Some(Value { text: "no".into(), at: "f:2".into() }), ..none.clone() };
        assert_eq!(on_from(None, &off), Ok(false));
        assert_eq!(on_from(Some("yes".into()), &off), Ok(true), "the variable beats the file");
        let bad = on_from(Some("maybe".into()), &none).unwrap_err();
        assert!(bad.code == EX_CONFIG && bad.message == "PODSSH_FORWARDER_FALLBACK=maybe: yes or no", "{bad}");
        let file = Defaults { forwarder_fallback: Some(Value { text: "sure".into(), at: "f:2".into() }), ..none };
        assert!(on_from(None, &file).unwrap_err().message.starts_with("f:2: ForwarderFallback "));
    }

    /// The line of no forwarder says each reason once, and none holds an
    /// "(os error N)" of the system's words: pod-egress's `line` of each kind
    /// of failure (T-1049, T-1120).
    #[test]
    fn the_line_of_no_forwarder_has_no_os_error() {
        let refused = "Connection refused (os error 111)";
        let errors = [
            ForwarderError::Target(format!("no template: {refused}")),
            ForwarderError::Answer(refused.into()),
            ForwarderError::Connect(ConnectError::Config(format!("could not connect to 127.0.0.1:1: {refused}"))),
            ForwarderError::Closed { code: Some(1011), reason: refused.into() },
        ];
        let failures: Vec<String> = errors.iter().map(|e| failed_line(e, "a")).collect();
        for (e, line) in errors.iter().zip(&failures) {
            assert!(!line.contains("os error") && line.contains("Connection refused"), "{e:?}: {line}");
        }
        let line = none_carried("127.0.0.1:22822", "pipe", &failures);
        assert!(line.starts_with("no forwarder carried the pipe to 127.0.0.1:22822: the forwarder a"), "{line}");
        assert!(!line.contains("os error") && line.matches("Connection refused").count() == 4, "{line}");
    }

    /// A proxy's page in the refusal of the CONNECT to a forwarder is said as
    /// a page, not echoed (T-1286).
    #[test]
    fn a_proxy_s_page_in_a_forwarder_s_line_is_not_echoed() {
        let refused = podssh_ws::DialError::ProxyRefused {
            proxy: "127.0.0.1:3128".into(),
            target: "f.test:443".into(),
            status: 403,
            reason: "Forbidden: <!DOCTYPE html><script>x()</script>".into(),
        };
        let line = failed_line(&ForwarderError::Connect(ConnectError::Dial(refused)), "wss://f.test/");
        assert!(line.contains("403 Forbidden (a page of the proxy's)"), "{line}");
        assert!(!line.contains('<'), "{line}");
    }

    /// The end of a run that no road carried names the relay's failure and
    /// is no announcement (T-1287).
    #[test]
    fn the_end_of_a_run_that_nothing_carried_names_its_failure() {
        let said = ended_line("github.com:22", Some("relay-a.test: ECH strict sent no plain hello."));
        assert!(said.starts_with("the session to github.com:22 was not carried: relay-a.test: ECH strict"), "{said}");
        assert!(said.contains("no forwarder and no public node carried it either"), "{said}");
        assert!(!said.contains("sends"), "{said}");
        assert!(ended_line("h:22", None).starts_with("the session to h:22 was not carried: no forwarder"));
    }

    /// The fallback follows a relay of podssh's own choice that failed as a
    /// forwarder may not, and nothing else.
    #[test]
    fn the_fallback_follows_only_the_relay_of_podssh_s_choice() {
        let ours = podssh_relay::relay::select_relays(None, None, &[]).unwrap();
        let theirs = podssh_relay::relay::select_relays(Some("r.example"), None, &[]).unwrap();
        assert!(not_after(&theirs, None, EX_UNAVAILABLE, false).unwrap().contains("the user's"));
        assert!(not_after(&ours, Some(6), EX_UNAVAILABLE, false).unwrap().contains("-4 and -6"));
        assert!(not_after(&ours, None, EX_CONFIG, false).unwrap().contains("a forwarder's too"));
        assert!(not_after(&ours, None, crate::exitmap::sysexits::EX_USAGE, false).is_some());
        assert!(not_after(&ours, None, EX_UNAVAILABLE, true).unwrap().contains("answered about the target"));
        assert!(not_after(&ours, None, EX_NOPERM, true).unwrap().contains("answered about the target"));
        let line = announce("192.0.2.1:22");
        let said = "each relay host failed: podssh sends 192.0.2.1:22 to the public forwarders of other products";
        assert!(line.starts_with(said), "{line}");
        assert!(line.contains("in order: mudlet, ssheasy, mudix, wisp, 10 s at most each;"), "{line}");
        assert!(line.ends_with("PODSSH_FORWARDER_FALLBACK=no turns this off"), "{line}");
    }

    /// The public Wisp servers are named after the built-in words, in
    /// their order; an empty list adds nothing (T-535).
    #[test]
    fn the_announcement_names_the_public_wisp_servers_after_the_built_in_words() {
        let t = |w: &str, h: &str| {
            let template = podssh_ws::forwarder::Template::parse(&format!("wisp+wss://{h}/")).unwrap();
            super::super::Forwarder { template, name: format!("{w} (wisp+wss://{h}/)") }
        };
        let line = announce_with("192.0.2.1:22", &[t("one", "w1.example"), t("two", "w2.example")]);
        assert!(line.contains("in order: mudlet, ssheasy, mudix, wisp, one, two, 10 s at most each;"), "{line}");
        let bare = announce_with("192.0.2.1:22", &[]);
        assert!(bare.contains("in order: mudlet, ssheasy, mudix, wisp, 10 s at most each;"), "{bare}");
    }

    fn failure(attempts: Vec<OpenError>) -> Failure {
        Failure {
            attempts: attempts
                .into_iter()
                .enumerate()
                .map(|(i, e)| podssh_relay::open::Tried::unnoted(format!("r{i}.example"), e))
                .collect(),
        }
    }

    fn refused(status: u16, body: &str) -> OpenError {
        let error = ConnectError::Refused { status, body: body.into(), relay: false };
        OpenError::Connect { error, origin: podssh_relay::token::Origin::Minted }
    }

    /// Q69 (T-509): the relay's 502 about the target and its refusal of the
    /// target by policy end the run, on any host of the round; a refused
    /// token, the relay's own 5xx, a time-out and a dial do not.
    #[test]
    fn only_a_failure_where_no_relay_host_answered_about_the_target_is_followed() {
        for answer in [
            refused(502, "relay: cannot reach 192.0.2.1:22: connect timed out"),
            refused(502, "relay: nope.invalid does not resolve"),
            refused(400, "blocked address range"),
            refused(403, "forward: github.com:25 not in the ALLOW list"),
        ] {
            assert!(answered(&failure(vec![answer])), "an answer about the target");
        }
        // One host that answered about the target is enough, first or last.
        assert!(answered(&failure(vec![refused(502, "relay: cannot reach x:22"), OpenError::Deadline])));
        assert!(answered(&failure(vec![OpenError::Deadline, refused(400, "blocked address range")])));
        for silent in [
            refused(403, "invalid token"),
            refused(401, ""),
            refused(503, "paused"),
            refused(530, "error code: 1034"),
            refused(429, "slow down"),
            OpenError::Deadline,
            OpenError::Connect {
                error: ConnectError::Tls("UnknownIssuer".into()),
                origin: podssh_relay::token::Origin::Cache,
            },
            OpenError::Token(podssh_relay::token::TokenError::RateLimited { retry_after: None }),
        ] {
            assert!(!answered(&failure(vec![silent])), "no word about the target");
        }
    }
}
