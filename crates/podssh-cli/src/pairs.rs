//! The stored pairs of the reverse road, as `podssh node` and `podssh relay`
//! use them: the pair under a label, or a refusal that names the remedy; the
//! exit code of each failure, by the table of `exitmap`; the trust store; and
//! an expiry in UTC. No message holds a token.

use std::path::Path;

use podssh_relay::pair::{self, Pair, PairContext, PairError};
use podssh_relay::{context::Context, relay::Relay};
use podssh_ws::client::ConnectError;
use podssh_ws::dial::DialError;
use podssh_ws::Trust;

use crate::exitmap::Fault;
use crate::relay_settings::Refusal;

/// Bound on each request to the relay's control host.
pub(crate) const REQUEST_LIMIT: std::time::Duration = std::time::Duration::from_secs(30);

/// Milliseconds since the Unix epoch, now: the process's clock, the role's too (T-710).
pub(crate) fn now_ms() -> i64 {
    podssh_relay::clock::now_ms()
}

/// `2026-10-12T08:10:00Z`, for milliseconds since the epoch.
pub(crate) fn utc(ms: i64) -> String {
    crate::doctor::clock::format_utc(ms.div_euclid(1000))
}

/// A label that the store takes, or a usage error that says why: its real
/// cause, in podssh's words where pod-relay's say no cause or the relay's
/// rule (T-1123); pod-relay's words when no cause is found.
pub(crate) fn check_label(label: &str) -> Result<(), Refusal> {
    pair::file_name(label).map(|_| ()).map_err(|e| {
        let said = podssh_ws::names::node_name_refusal(label, "a pair name");
        Refusal::usage(said.map_or_else(|| podssh_ws::text::said(&e), |said| format!("the label {said}")))
    })
}

/// The pair stored under `label`, if it has not expired.
pub(crate) fn stored(label: &str) -> Result<Pair, Refusal> {
    match pair::load(label) {
        Ok(Some(pair)) => usable(pair, label),
        Ok(None) => Err(Refusal::config(format!(
            "no pair is stored under {label:?}; make one with `podssh relay pair {label}`"
        ))),
        Err(e) => Err(refusal(&e)),
    }
}

/// The operator's part of the pair stored under `label`, unless it has
/// expired, or the part that a pairing by code kept under it (T-086).
pub(crate) fn stored_part(label: &str) -> Result<pair::OperatorPart, Refusal> {
    match pair::load(label) {
        Ok(Some(found)) => usable(found, label).map(|kept| pair::OperatorPart::of(&kept)),
        Ok(None) => operator_part(label, None),
        Err(e) => Err(refusal(&e)),
    }
}

/// A pair from a file of the store's form, as `--pair-file` gives it.
pub(crate) fn from_file(path: &str) -> Result<Pair, Refusal> {
    pair::read_file(Path::new(path)).map_err(|e| Refusal::config(pair_file_said(path, &e)))
}

/// The line of a `--pair-file` that cannot be used, the file named once:
/// pod-relay's `PairError::File` keeps the path apart and says why in words
/// that do not name it (T-1120; T-1053 took the path off by hand).
pub(crate) fn pair_file_said(path: &str, e: &PairError) -> String {
    match e {
        PairError::File { why, .. } => format!("--pair-file {path}: {why}"),
        other => format!("--pair-file {path}: {}", podssh_ws::text::said(other)),
    }
}

/// `pair`, unless it has expired: then the remedy, with the code of an
/// expired pair (77).
pub(crate) fn usable(pair: Pair, label: &str) -> Result<Pair, Refusal> {
    if pair.expires_ms <= now_ms() {
        return Err(Refusal {
            message: format!(
                "the pair under {label:?} expired at {}; make a new one with `podssh relay pair {label}`",
                utc(pair.expires_ms)
            ),
            code: Fault::PairExpired.code(),
        });
    }
    Ok(pair)
}

/// The exit code and the message of a pairing call that failed.
pub(crate) fn refusal(e: &PairError) -> Refusal {
    let code = match e {
        PairError::BadLabel(_) => Fault::Usage.code(),
        PairError::Forbidden { .. } | PairError::NotMade { .. } => Fault::Auth.code(),
        PairError::Store(_) | PairError::File { .. } => Fault::Config.code(),
        PairError::Connect(c) => connect_code(c),
        _ => Fault::RelayUnreachable.code(),
    };
    Refusal { message: podssh_ws::text::said(e), code }
}

/// A connection that failed, as `podssh proxy` reads it: a setting (78), a
/// refusal (77), else no relay (69). A relay that reads another dialect of
/// the reverse road (426, T-643) is 78, as for a node: a retry repeats it.
fn connect_code(e: &ConnectError) -> i32 {
    match e {
        ConnectError::Config(_) | ConnectError::Dial(DialError::BadProxy(_)) => Fault::Config.code(),
        ConnectError::Refused { status: 426, .. } => Fault::Config.code(),
        ConnectError::Refused { status: 401 | 403, .. }
        | ConnectError::Dial(DialError::ProxyRefused { status: 403 | 407, .. }) => Fault::Auth.code(),
        ConnectError::Refused { status, body, .. }
            if (300..400).contains(status) && body.contains(podssh_ws::cloudflare::LOGIN_PATH) =>
        {
            Fault::Auth.code()
        }
        _ => Fault::RelayUnreachable.code(),
    }
}

/// `--ca-file`, else `SSL_CERT_FILE`, else podssh's own roots, as for
/// `podssh proxy`.
pub(crate) fn trust(ca_file: Option<&str>) -> Trust {
    let file = crate::settings::ca_file(ca_file);
    match file {
        Some(file) => Trust::File(file.into()),
        None => Trust::Default,
    }
}

/// How a pairing call reaches `relay`.
pub(crate) fn context<'a>(relay: &'a Relay, trust: &'a Trust, context: &'a Context) -> PairContext<'a> {
    PairContext { relay, trust, ctx: context, timeout: REQUEST_LIMIT }
}

/// A refusal before any request when `PODSSH_OFFLINE` is set.
pub(crate) fn online() -> Result<(), Refusal> {
    if podssh_relay::open::offline() {
        return Err(Refusal {
            // The one wording of each command (T-1032).
            message: podssh_relay::open::offline_line(),
            code: Fault::RelayUnreachable.code(),
        });
    }
    Ok(())
}

/// The operator's part for `label`: from `--pair-file` (a pair, or its
/// operator's part), else from the pair stored under `label`, else from the
/// operator's part that a pairing by code kept under it (T-086). Refused
/// when it has expired; past the end that it names, its relay is asked
/// first, as the pair's owner may have renewed it there (T-592).
pub(crate) fn operator_part(label: &str, pair_file: Option<&str>) -> Result<pair::OperatorPart, Refusal> {
    let part = match pair_file {
        Some(path) => {
            pair::read_operator_file(Path::new(path)).map_err(|e| Refusal::config(pair_file_said(path, &e)))?
        }
        None => match pair::load(label) {
            Ok(Some(found)) => pair::OperatorPart::of(&found),
            Ok(None) => match pair::part::load(label) {
                Ok(Some(part)) => part,
                Ok(None) => {
                    return Err(Refusal::config(format!(
                        "no pair is stored under {label:?}; make one with `podssh relay pair {label}`, take its \
                         part with `podssh relay join {label}` and the code that its node's host shows, or give \
                         its operator's file with --pair-file FILE"
                    )))
                }
                Err(e) => return Err(refusal(&e)),
            },
            Err(e) => return Err(refusal(&e)),
        },
    };
    if part.expires_ms <= now_ms() {
        return renewed(part, label);
    }
    Ok(part)
}

/// A part past the end that its file names: podssh's relay role may have
/// renewed the pair, whose tokens stay (T-592), so its relay's status is
/// asked once, and the later end that it names is taken. Offline, or where
/// the relay refuses the token or names no later end (a relay of the
/// contract names none), the refusal of an expired pair (77), as before.
fn renewed(mut part: pair::OperatorPart, label: &str) -> Result<pair::OperatorPart, Refusal> {
    let named = utc(part.expires_ms);
    let expired = |also: String| Refusal {
        message: format!(
            "the pair under {label:?} expired at {named}{also}; make a new one with `podssh relay pair {label}`"
        ),
        code: Fault::PairExpired.code(),
    };
    if podssh_relay::open::offline() {
        return Err(expired(String::new()));
    }
    match ended_at(&part) {
        Ok(Some(expires)) if expires > now_ms() => {
            part.expires_ms = expires;
            Ok(part)
        }
        Ok(_) | Err(PairError::Forbidden { .. }) => Err(expired(String::new())),
        Err(e) => Err(expired(format!(
            ", by its file, and its relay could not say whether it was renewed: {}",
            podssh_ws::text::said(&e)
        ))),
    }
}

/// The end that the relay names in its status of `part`, asked in a thread
/// of its own with the trust of `SSL_CERT_FILE` or the settings, as a caller
/// may run inside a runtime.
fn ended_at(part: &pair::OperatorPart) -> Result<Option<i64>, PairError> {
    std::thread::scope(|scope| {
        let asking = scope.spawn(|| {
            let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|e| {
                PairError::Store(format!("could not start the async runtime: {}", podssh_ws::text::said(&e)))
            })?;
            let (trust, relay_ctx) = (trust(None), podssh_relay::context::process());
            let ctx = context(&part.relay, &trust, &relay_ctx);
            runtime.block_on(pair::renew::status(&ctx, part)).map(|status| status.expires)
        });
        asking.join().unwrap_or_else(|_| Err(PairError::Store("the status's thread ended in a panic".into())))
    })
}

/// How a session of the reverse road ended after `ready`, in words, the same
/// for `podssh operator` and `podssh ssh node://NAME`. With no Close (`1006`)
/// the link broke, and the relay drops links at random (T-255); a node that
/// lost its link connects again; `1012` is a relay that restarts, as podssh's
/// relay role closes each socket before a planned stop, and its node comes
/// back once the relay does. In each case a new session may work.
pub(crate) fn session_end(code: u16, reason: &str) -> String {
    match code {
        1006 => format!("the link to the relay ended with no Close ({reason}); a new session may work"),
        1011 if reason.trim().eq_ignore_ascii_case("node disconnected") => {
            "the node's link to the relay ended (relay close 1011: node disconnected); the node connects again, \
             so a new session may work"
                .to_string()
        }
        1012 => format!(
            "the relay is restarting (relay close 1012: {reason}); the node connects again once it is back, so a \
             new session may work"
        ),
        _ => format!("the relay ended the session (relay close {code}): {reason}"),
    }
}

/// A connection to the relay that failed for a pair: its code, and for a
/// refused token the remedy.
pub(crate) fn connect_refusal(e: &ConnectError, label: &str) -> Refusal {
    connect_refusal_for(e, label, None)
}

/// [`connect_refusal`], naming `host` when the caller knows the pair's relay
/// host so a Cloudflare Access 401/403 refusal names its variables (T-718).
pub(crate) fn connect_refusal_for(e: &ConnectError, label: &str, host: Option<&str>) -> Refusal {
    let named = host.is_some_and(podssh_ws::access::process_names);
    let message = match e {
        // Cloudflare Access refused the connection before the relay saw the pair (T-718).
        ConnectError::Refused { status, body, .. } if crate::access::is_access_refusal(*status, body, named) => {
            crate::access::refusal_line(host.unwrap_or("the relay"), *status, body, named)
        }
        // The way's refusal of the upgrade, not the relay's (T-821, found
        // behind pod-lab's ws-upgrade-refused): said as it is.
        // A 426 is the relay's own of a dialect (T-643), never the way's here.
        ConnectError::Refused { status, body, .. }
            if *status != 426 && podssh_relay::piping::probe::upgrade_refused(e) =>
        {
            format!(
                "the way to the relay refused the WebSocket upgrade (HTTP {status}: {}), before the relay saw the pair",
                podssh_ws::text::one_line(body)
            )
        }
        // The relay's own words, when it gave more than the contract's.
        ConnectError::Refused { status: 403, body, .. } => {
            let said = podssh_ws::text::one_line(body);
            let said = if said.is_empty() { String::new() } else { format!(": {said}") };
            format!(
                "the relay refused the pair (403{said}): the pair was stopped or has expired, or it was made with \
                 --once and its connect token took its one upgrade; make a new one with `podssh relay pair {label}`"
            )
        }
        // A relay that is down: the system's words once, as `proxy` says
        // them, with no "(os error N)" (T-1022).
        other => podssh_ws::text::plain(&other.to_string()),
    };
    Refusal { message, code: connect_code(e) }
}

#[cfg(test)]
mod tests {
    use super::session_end;

    /// The way's 403 of the upgrade is said as the way's; the relay's own
    /// 403 of a pair as the pair's (T-821).
    #[test]
    fn a_way_s_refusal_of_the_upgrade_is_not_the_pair_s() {
        use podssh_ws::ConnectError;
        let way = ConnectError::Refused { status: 403, body: "Forbidden".into(), relay: false };
        let said = super::connect_refusal(&way, "lab").message;
        assert!(said.contains("the way to the relay refused the WebSocket upgrade"), "{said}");
        let relay = ConnectError::Refused { status: 403, body: "reverse: forbidden".into(), relay: false };
        let said = super::connect_refusal(&relay, "lab").message;
        assert!(said.starts_with("the relay refused the pair (403: reverse: forbidden)"), "{said}");
        assert!(said.contains("its connect token took its one upgrade"), "a spent token of --once is named: {said}");
    }

    /// A `--pair-file` that cannot be used names its file once, in the
    /// system's words with no "(os error N)", and is a setting (78): a file
    /// that is not there, a directory, a file that holds no pair (T-1053,
    /// T-1120). The reader is pod-relay's, on a real file.
    #[test]
    fn a_pair_file_is_named_once() {
        let here = std::env::temp_dir().join(format!("podssh-pairs-{}-pair-file", std::process::id()));
        std::fs::create_dir_all(&here).expect("a scratch directory");
        let junk = here.join("junk.json");
        std::fs::write(&junk, "{}").expect("a file of junk");
        // A pair file must be private, else the reader refuses it for its mode first.
        #[cfg(unix)]
        std::fs::set_permissions(&junk, std::os::unix::fs::PermissionsExt::from_mode(0o600)).expect("a private file");
        let gone = here.join("gone.op");
        let files = [gone.to_str().unwrap(), here.to_str().unwrap(), junk.to_str().unwrap()];
        for path in files {
            for refused in [super::from_file(path).map(drop), super::operator_part("x", Some(path)).map(drop)] {
                let refused = refused.expect_err(path);
                assert_eq!(refused.code, crate::exitmap::Fault::Config.code(), "{path}: {}", refused.message);
                let line = refused.message;
                assert!(line.starts_with(&format!("--pair-file {path}: ")), "{line}");
                assert_eq!(line.matches(path).count(), 1, "the file once: {line}");
                assert!(!line.contains("os error"), "{line}");
            }
        }
        let _ = std::fs::remove_dir_all(&here);
    }

    /// A relay that is down is said in the system's words once, as `proxy`
    /// says it, with no "(os error N)" (T-1022).
    #[test]
    fn a_relay_that_is_down_is_said_with_no_os_error() {
        use podssh_ws::ConnectError;
        let down = ConnectError::Config("could not connect to 127.0.0.1:1: Connection refused (os error 111)".into());
        let said = super::connect_refusal(&down, "lab").message;
        assert_eq!(said, "could not connect to 127.0.0.1:1: Connection refused");
    }

    /// A label that is no name is said with "the label" once (T-949), with
    /// its real cause (T-1123), and stays a usage error.
    #[test]
    fn a_bad_label_is_said_once() {
        let rule = "a name takes lower-case letters, digits, '.', '-' and '_' alone";
        let long = format!("the label {:?}... is not a pair name: it has 129 characters, 128 at most", "a".repeat(32));
        let first = "the label \"-x\" is not a pair name: it begins with '-': a name begins with a lower-case letter, \
                     a digit or '_'";
        let upper = format!("the label \"Lab\" is not a pair name: 'L' is upper case: {rule}");
        for (label, said) in [
            ("", "the label \"\" is not a pair name: it is empty"),
            (&"a".repeat(129)[..], long.as_str()),
            ("-x", first),
            ("Lab", upper.as_str()),
        ] {
            let refused = super::check_label(label).unwrap_err();
            assert_eq!(refused.code, crate::exit_codes::EXIT_USAGE, "{label}");
            assert_eq!(refused.message, said, "{label}");
        }
    }

    /// A refused request for a new pair names no pair; a refused token of a
    /// pair names its body and, for `--once`, a spent token (T-939).
    #[test]
    fn a_refused_new_pair_is_not_a_stopped_one() {
        use podssh_relay::pair::PairError;
        let made = super::refusal(&PairError::NotMade { detail: ": key not in list".into() });
        assert_eq!(made.code, 77);
        assert!(
            made.message.starts_with("the relay refused to make a pair (403: key not in list)"),
            "{}",
            made.message
        );
        assert!(!made.message.contains("expired"), "{}", made.message);
        let once = super::refusal(&PairError::Forbidden { detail: String::new(), once: true });
        assert_eq!(once.code, 77);
        assert!(once.message.contains("one upgrade"), "{}", once.message);
        let token = super::refusal(&PairError::Forbidden { detail: ": stopped".into(), once: false });
        assert_eq!(token.code, 77);
        assert!(token.message.contains("403: stopped"), "{}", token.message);
    }

    #[test]
    fn a_session_that_ends_with_no_close_is_the_link_and_may_work_again() {
        let text = session_end(1006, "the relay closed the connection without a WebSocket Close");
        assert!(text.starts_with("the link to the relay ended with no Close ("), "{text}");
        assert!(text.ends_with("; a new session may work"), "{text}");
        assert!(!text.contains("relay close 1006"), "no Close came, so none is named: {text}");
    }

    #[test]
    fn a_node_that_lost_its_link_is_named_and_may_work_again() {
        for reason in ["node disconnected", " Node Disconnected "] {
            let text = session_end(1011, reason);
            assert!(
                text.starts_with("the node's link to the relay ended (relay close 1011: node disconnected)"),
                "{text}"
            );
            assert!(text.ends_with("so a new session may work"), "{text}");
        }
    }

    #[test]
    fn a_relay_that_restarts_is_named_and_may_work_again() {
        let text = session_end(1012, "relay restarting");
        assert!(text.starts_with("the relay is restarting (relay close 1012: relay restarting)"), "{text}");
        assert!(text.ends_with("so a new session may work"), "{text}");
    }

    #[test]
    fn each_other_end_keeps_the_relays_code_and_reason() {
        assert_eq!(session_end(1011, "write failed"), "the relay ended the session (relay close 1011): write failed");
        assert_eq!(session_end(1013, "slow"), "the relay ended the session (relay close 1013): slow");
    }

    /// T-643: an operator whose dialect the relay does not read exits 78,
    /// as a node does, with the relay's sentence.
    #[test]
    fn a_dialect_that_the_relay_does_not_read_is_78_with_its_words() {
        let words = "reverse: the operator speaks the reverse road's dialect 2, and the relay reads dialect 1 alone: \
                     update the relay";
        let refused = podssh_ws::ConnectError::Refused { status: 426, body: words.into(), relay: false };
        let refusal = super::connect_refusal(&refused, "lab");
        assert_eq!(refusal.code, 78);
        assert!(refusal.message.ends_with("update the relay"), "{}", refusal.message);
    }

    /// T-718: a Cloudflare Access refusal exits 77 and names the Access
    /// variables instead of blaming the pair or a WebSocket-blocking proxy.
    #[test]
    fn a_cloudflare_access_refusal_exits_77_and_names_the_variables() {
        use podssh_ws::ConnectError;
        let gate = ConnectError::Refused {
            status: 403,
            body: "Forbidden: this application is behind Cloudflare Access".into(),
            relay: false,
        };
        let refusal = super::connect_refusal_for(&gate, "lab", Some("relay-a.test"));
        assert_eq!(refusal.code, 77);
        assert!(
            refusal.message.contains("Cloudflare Access")
                && refusal.message.contains("relay-a.test")
                && refusal.message.contains(crate::access::CLIENT_SECRET_FILE_ENV),
            "{}",
            refusal.message
        );
        let redirect = ConnectError::Refused {
            status: 302,
            body: "a redirect to https://team.cloudflareaccess.com/cdn-cgi/access/login/relay-a.test".into(),
            relay: false,
        };
        let refusal = super::connect_refusal_for(&redirect, "lab", Some("relay-a.test"));
        assert_eq!(refusal.code, 77);
        assert!(refusal.message.contains("Cloudflare Access"), "{}", refusal.message);
    }
}
