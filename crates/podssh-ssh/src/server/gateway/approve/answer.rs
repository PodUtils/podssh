//! The answers of the approval service (T-1087): one JSON object with its
//! `decision`, read strictly, as a part that does not read refuses the
//! login. Each word that the client is later shown (a reason, a code, a URL)
//! is printable ASCII with a bound; an id that goes into a path is one of
//! `A-Z a-z 0-9 _ -`.
//!
//! ```text
//! {"decision": "granted", "until": T, "machine": {"name", "upstream": "IP:PORT", "host_key", "principal", "expires"}}
//! {"decision": "pending", "request": "r_...", "code": "ABCD-EFGH", "url": "https://...", "expires": T}
//! {"decision": "denied" | "unknown" | "expired", "why": "..."}
//! ```

use std::net::IpAddr;
use std::sync::Arc;

use russh::keys::PublicKey;
use serde_json::{Map, Value};

use super::{machine_name, printable, Approval};
use crate::server::gateway::routes::{self, Route};

/// The longest reason kept, the longest URL, code and request id.
const MOST_WHY: usize = 200;
const MOST_URL: usize = 256;
const MOST_CODE: usize = 32;
const MOST_ID: usize = 64;

/// What the service decided.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
    // Boxed: a grant holds a public key, the other answers a few words.
    Granted(Box<Grant>),
    Pending(Pending),
    /// The operator said no.
    Denied(String),
    /// No machine of that name, or none that the key may pick.
    Unknown(String),
    /// The request, or the machine, ended.
    Expired(String),
}

/// A grant: the machine, and how the gateway logs in there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Grant {
    pub name: String,
    pub host: IpAddr,
    pub port: u16,
    pub host_key: PublicKey,
    pub principal: String,
    /// When the grant ends, in seconds since 1970, where the service says.
    pub until: Option<u64>,
}

/// A request that waits for the operator.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pending {
    pub request: String,
    pub code: String,
    pub url: String,
    pub expires: Option<u64>,
}

impl Decision {
    /// The word of the decision, for serve's log and the audit log.
    pub fn word(&self) -> &'static str {
        match self {
            Decision::Granted(_) => "granted",
            Decision::Pending(_) => "pending",
            Decision::Denied(_) => "denied",
            Decision::Unknown(_) => "unknown",
            Decision::Expired(_) => "expired",
        }
    }

    /// The answer with HTTP `status` and `body`, at `now` (seconds since
    /// 1970). A status other than 200 is a refusal: its own where its body
    /// gives one, else `unknown` with the status; never a grant. A body of
    /// 200 that does not read is `Err`, which refuses too.
    pub fn read(status: u16, body: &[u8], now: u64) -> Result<Decision, String> {
        let parsed: Result<Value, _> = serde_json::from_slice(body);
        let decision = match parsed {
            Ok(Value::Object(top)) => decision(&top, now),
            Ok(_) => Err("not a JSON object".to_string()),
            Err(_) => Err("not JSON".to_string()),
        };
        match (decision, status == 200) {
            (Ok(decision), true) => Ok(decision),
            (Err(why), true) => Err(format!("an answer that does not read: {why}")),
            (Ok(refused @ (Decision::Denied(_) | Decision::Unknown(_) | Decision::Expired(_))), false) => Ok(refused),
            (_, false) => Ok(Decision::Unknown(format!("the approval service answered HTTP {status}"))),
        }
    }
}

fn decision(top: &Map<String, Value>, now: u64) -> Result<Decision, String> {
    let word = top.get("decision").and_then(Value::as_str).ok_or("no decision")?;
    let why = || top.get("why").and_then(Value::as_str).map(|w| printable(w, MOST_WHY)).unwrap_or_default();
    match word {
        "granted" => granted(top, now).map(|grant| Decision::Granted(Box::new(grant))),
        "pending" => pending(top).map(Decision::Pending),
        "denied" => Ok(Decision::Denied(why())),
        "unknown" => Ok(Decision::Unknown(why())),
        "expired" => Ok(Decision::Expired(why())),
        other => Err(format!("the decision {:?}", printable(other, 32))),
    }
}

/// A time in seconds since 1970, where it is given; anything else there is
/// a fault.
fn time(top: &Map<String, Value>, name: &str) -> Result<Option<u64>, String> {
    match top.get(name) {
        None | Some(Value::Null) => Ok(None),
        Some(value) => value.as_u64().map(Some).ok_or_else(|| format!("{name} is not a time in seconds")),
    }
}

fn text<'a>(top: &'a Map<String, Value>, name: &str) -> Result<&'a str, String> {
    top.get(name).and_then(Value::as_str).ok_or_else(|| format!("no {name}"))
}

fn granted(top: &Map<String, Value>, now: u64) -> Result<Grant, String> {
    let until = time(top, "until")?;
    if until.is_some_and(|until| until <= now) {
        return Err("a grant that has ended".into());
    }
    let machine = top.get("machine").and_then(Value::as_object).ok_or("a grant with no machine")?;
    let name = text(machine, "name")?;
    if !machine_name(name) {
        return Err(format!("the machine {:?} is not a machine's name", printable(name, 64)));
    }
    let (host, port) = routes::upstream(text(machine, "upstream")?)?;
    let host: IpAddr =
        host.parse().map_err(|_| format!("the upstream {:?} is not an IP address", printable(&host, 64)))?;
    let host_key = PublicKey::from_openssh(text(machine, "host_key")?)
        .map_err(|e| format!("the host_key does not read: {}", podssh_ws::text::said(&e)))?;
    let principal = routes::principal(text(machine, "principal")?)?;
    // The machine's own end ends the grant too.
    if time(machine, "expires")?.is_some_and(|expires| expires <= now) {
        return Err("a grant of a machine that has expired".into());
    }
    Ok(Grant { name: name.to_string(), host, port, host_key, principal, until })
}

fn pending(top: &Map<String, Value>) -> Result<Pending, String> {
    let request = text(top, "request")?;
    let id_ok = |s: &str, most: usize| {
        (1..=most).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    };
    if !id_ok(request, MOST_ID) {
        return Err("a request id that is not 1 to 64 of A-Z a-z 0-9 _ -".into());
    }
    let code = text(top, "code")?;
    if !id_ok(code, MOST_CODE) {
        return Err("a code that is not 1 to 32 of A-Z a-z 0-9 _ -".into());
    }
    let url = text(top, "url")?;
    let fits = url.len() <= MOST_URL && url.bytes().all(|b| b.is_ascii_graphic());
    if !fits || !url.get(..8).is_some_and(|s| s.eq_ignore_ascii_case("https://")) || url.len() <= 8 {
        return Err("a URL that is not https://..., printable, of 256 bytes at most".into());
    }
    Ok(Pending { request: request.into(), code: code.into(), url: url.into(), expires: time(top, "expires")? })
}

impl Grant {
    /// The route of this grant: its upstream, which must be in one of the
    /// approval's networks, its pinned host key and principal, and the
    /// gateway's CA, which signs a certificate for 30 s as for a route file.
    pub fn route(&self, approval: &Approval) -> Result<Route, String> {
        if !approval.allows(self.host) {
            let nets: Vec<String> = approval.nets.iter().map(ToString::to_string).collect();
            return Err(format!(
                "the upstream {} of {} is in none of the networks of --gateway-upstream-net ({})",
                self.host,
                self.name,
                nets.join(", ")
            ));
        }
        Ok(Route {
            pattern: self.name.clone(),
            host: self.host.to_string(),
            port: self.port,
            host_key: self.host_key.clone(),
            keys: Vec::new(),
            principal: self.principal.clone(),
            ca: Arc::clone(&approval.ca),
            ca_path: approval.ca_path.clone(),
            source_address: None,
            line: 0,
        })
    }
}

#[cfg(test)]
#[path = "answer_tests.rs"]
mod tests;
