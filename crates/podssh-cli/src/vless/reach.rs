//! The stream to the first hop through the servers of `--vless` (T-440),
//! each in turn until one carries it. An SSH server speaks first, so each
//! waits for VLESS's answer, which comes with the server's version line: a
//! server that ends the session before it has refused the ID or could not
//! reach the target, and the next is tried. Each failure is said as it comes,
//! so the last line is the one that the run ends with.

use std::sync::Arc;

use podssh_ssh::Log;
use podssh_ws::vless::{self, AnswerWait, AtEnd, Dial, VlessError};
use podssh_ws::{DialError, ProxyChoice, Trust};

use super::Servers;
use crate::exitmap::sysexits::{EX_CONFIG, EX_NOPERM, EX_UNAVAILABLE, EX_USAGE};
use crate::ssh::transport::{NotReached, Reached};

/// The stream to `host:port` through the first server that carries it.
pub async fn reach(
    servers: &Servers,
    trust: &Trust,
    early: Option<&str>,
    host: &str,
    port: u16,
    log: &Arc<Log>,
) -> Result<Reached, NotReached> {
    if podssh_relay::open::offline() {
        let line = podssh_relay::open::offline_line();
        return Err(NotReached { lines: vec![line], code: EX_UNAVAILABLE });
    }
    let target = podssh_ws::dial::authority(host, port);
    let early = match super::early_from(early) {
        Ok(early) => early,
        Err(why) => return Err(NotReached { lines: vec![why], code: EX_CONFIG }),
    };
    let dial = Dial {
        trust: trust.clone(),
        way: podssh_ws::client::way(&ProxyChoice::FromEnvironment),
        timeout: podssh_relay::open::CONNECT_TIMEOUT,
        answer: vless::ANSWER_WAIT,
        silence_is_ready: false,
        answer_wait: AnswerWait::Bound,
        at_end: AtEnd::Now,
        early,
    };
    let mut code = EX_UNAVAILABLE;
    for server in &servers.servers {
        let shown = server.shown();
        log.verbose(&format!("connecting to {target} through the VLESS server {shown}, {}", server.transport.name()));
        match podssh_ws::vless_early::open(server, host, port, &dial).await {
            Ok(opened) => {
                log.verbose(&format!(
                    "the VLESS server {shown} carries the session to {target} over {}{}{}",
                    opened.how,
                    super::first_write_line(opened.first_write, &opened.how),
                    super::early_line(opened.early_accepted)
                ));
                // A write that makes no progress fails as on the relay leg,
                // never a wait for ever (T-227).
                let stream = podssh_ws::write_limit::WriteLimit::new(opened.stream, podssh_ws::client::WRITE_TIMEOUT);
                return Ok(Reached {
                    stream: Box::new(stream),
                    relay: None,
                    direct_proxy: None,
                    direct: false,
                    layer: None,
                });
            }
            Err(e) => {
                log.error(&e.line(&shown, &target));
                code = exit_code(&e);
                // A target that no server takes: the next would refuse it too.
                if code == EX_USAGE {
                    break;
                }
            }
        }
    }
    Err(NotReached { lines: Vec::new(), code })
}

/// The exit code of a server that carried nothing, as `proxy` exits: 64
/// for a target that VLESS cannot name, 78 for a setting, 77 for a refusal
/// of the host's proxy or of the server's HTTP (401, 403), else 69.
pub fn exit_code(e: &VlessError) -> i32 {
    match e {
        VlessError::Target(_) => EX_USAGE,
        VlessError::Dial(DialError::BadProxy(_) | DialError::InvalidTarget(_)) | VlessError::Http1(_) => EX_CONFIG,
        VlessError::Dial(DialError::ProxyRefused { status: 403 | 407, .. }) => EX_NOPERM,
        VlessError::Refused { status: 401 | 403, .. } => EX_NOPERM,
        _ => EX_UNAVAILABLE,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_failure_has_the_code_of_proxy() {
        assert_eq!(exit_code(&VlessError::Target("x".into())), EX_USAGE);
        assert_eq!(exit_code(&VlessError::Http1("h2".into())), EX_CONFIG);
        assert_eq!(exit_code(&VlessError::Refused { status: 403, why: "w".into() }), EX_NOPERM);
        assert_eq!(exit_code(&VlessError::Refused { status: 404, why: "w".into() }), EX_UNAVAILABLE);
        assert_eq!(exit_code(&VlessError::Ended), EX_UNAVAILABLE);
        let (proxy, target, reason) = ("p:3128".to_string(), "h:443".to_string(), "no".to_string());
        let refused = DialError::ProxyRefused { proxy, target, status: 407, reason };
        assert_eq!(exit_code(&VlessError::Dial(refused)), EX_NOPERM);
    }
}
