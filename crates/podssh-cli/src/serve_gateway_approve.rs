//! `podssh serve --gateway approve:URL` on the command line (T-1087): a
//! gateway whose logins an approval service decides (made for the
//! operator's eph-ssh). Its flags, read at the start: the bearer token of the service
//! (`--gateway-token FILE`), the CA that signs each login's certificate
//! (`--gateway-ca FILE`, one), the key of the preamble of the service's
//! WebSocket lane (`--gateway-via-key FILE`), the holds of a pending session
//! (`--gateway-hold`, `--gateway-hold-pty`), the networks that an upstream
//! may be in (`--gateway-upstream-net`), and the first word of each line
//! that the client is shown (`--gateway-label`). Each secret file is this
//! user's, mode 0600, and its text is trimmed; none is ever printed.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use clap::ArgMatches;
use podssh_relay::cache::{self, Others};
use podssh_ssh::server::gateway::approve::{Approval, Https, Net, HOLD, HOLD_PTY, TAILNET};
use podssh_ssh::server::gateway::read_ca;
use zeroize::Zeroizing;

use crate::relay_settings::Refusal;
use crate::serve::ServeArgs;

/// The shortest via key: HMAC-SHA256 wants a key of 32 bytes; the service's
/// is 64 hex characters.
const LEAST_VIA_KEY: usize = 32;

/// The bounds of a hold, in seconds.
const MOST_HOLD: u64 = 3600;

/// The flags of an approval gateway, as typed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ApproveFlags {
    pub token: Option<String>,
    pub via_key: Option<String>,
    pub hold: Option<String>,
    pub hold_pty: Option<String>,
    pub nets: Vec<String>,
    pub label: Option<String>,
}

impl ApproveFlags {
    pub fn of(matches: &ArgMatches) -> ApproveFlags {
        let one = |id: &str| matches.get_one::<String>(id).cloned();
        ApproveFlags {
            token: one("gateway-token"),
            via_key: one("gateway-via-key"),
            hold: one("gateway-hold"),
            hold_pty: one("gateway-hold-pty"),
            nets: matches.get_many::<String>("gateway-upstream-net").map(|v| v.cloned().collect()).unwrap_or_default(),
            label: one("gateway-label"),
        }
    }

    /// The first of these flags given, for a refusal where none belongs.
    pub fn given(&self) -> Option<&'static str> {
        let given = [
            ("--gateway-token", self.token.is_some()),
            ("--gateway-via-key", self.via_key.is_some()),
            ("--gateway-hold", self.hold.is_some()),
            ("--gateway-hold-pty", self.hold_pty.is_some()),
            ("--gateway-upstream-net", !self.nets.is_empty()),
            ("--gateway-label", self.label.is_some()),
        ];
        given.into_iter().find(|(_, set)| *set).map(|(flag, _)| flag)
    }
}

/// The service's URL of `--gateway approve:URL`; none for another gateway.
pub fn url_of(value: &str) -> Option<&str> {
    value.strip_prefix("approve:")
}

/// The approval of `--gateway approve:URL` and its flags, read now. A flag
/// that is missing or does not read is a usage error (64); a file that is
/// missing, open to others or does not read is a mistake of the setup (78).
pub fn open(url: &str, args: &ServeArgs) -> Result<Arc<Approval>, Refusal> {
    let flags = &args.approve;
    let net_only = crate::serve_gateway_net::NetFlags { ca: Vec::new(), ..args.net.clone() };
    if let Some(flag) = net_only.given() {
        return Err(Refusal::usage(format!("--gateway approve:URL and {flag}: {flag} goes with --gateway net:NAME")));
    }
    let [ca] = &args.net.ca[..] else {
        return Err(Refusal::usage(
            "--gateway approve:URL needs one --gateway-ca FILE: the CA that signs each login's certificate",
        ));
    };
    let Some(token_file) = flags.token.as_deref() else {
        return Err(Refusal::usage("--gateway approve:URL needs --gateway-token FILE: the service's bearer token"));
    };
    let hold = seconds("--gateway-hold", flags.hold.as_deref(), HOLD)?;
    let hold_pty = seconds("--gateway-hold-pty", flags.hold_pty.as_deref(), HOLD_PTY)?;
    let label = label(flags.label.as_deref())?;
    let mut nets = Vec::new();
    for text in &flags.nets {
        nets.push(Net::parse(text).map_err(|why| Refusal::usage(format!("--gateway-upstream-net {why}")))?);
    }
    if nets.is_empty() {
        nets.push(Net::parse(TAILNET).map_err(Refusal::usage)?);
    }
    let token = secret("--gateway-token", token_file)?;
    let service = Https::new(url, token).map_err(|why| Refusal::usage(format!("--gateway approve:{why}")))?;
    let via_key = match flags.via_key.as_deref() {
        None => None,
        Some(file) => {
            let key = secret("--gateway-via-key", file)?;
            if key.len() < LEAST_VIA_KEY {
                return Err(Refusal::config(format!(
                    "--gateway-via-key {file}: a key of {LEAST_VIA_KEY} characters at least"
                )));
            }
            Some(Zeroizing::new(key.as_bytes().to_vec()))
        }
    };
    let ca_key = read_ca(Path::new(ca)).map_err(|why| Refusal::config(format!("--gateway-ca {why}")))?;
    let approval = Approval {
        service: Arc::new(service),
        ca: Arc::new(ca_key),
        ca_path: ca.into(),
        via_key,
        hold,
        hold_pty,
        nets,
        label,
        nonces: Default::default(),
    };
    Ok(Arc::new(approval))
}

/// The trimmed text of a secret file: this user's, closed to others.
fn secret(flag: &str, file: &str) -> Result<Zeroizing<String>, Refusal> {
    let text = Zeroizing::new(
        cache::read_own(Path::new(file), Others::NoAccess)
            .map_err(|why| Refusal::config(format!("{flag} {why}")))?
            .ok_or_else(|| Refusal::config(format!("{flag} {file}: no such file")))?,
    );
    let trimmed = Zeroizing::new(text.trim().to_string());
    if trimmed.is_empty() {
        return Err(Refusal::config(format!("{flag} {file} is empty")));
    }
    Ok(trimmed)
}

/// Whole seconds from 1 to [`MOST_HOLD`]; `default` with none.
fn seconds(flag: &str, text: Option<&str>, default: Duration) -> Result<Duration, Refusal> {
    let Some(text) = text else { return Ok(default) };
    match text.parse::<u64>() {
        Ok(n) if (1..=MOST_HOLD).contains(&n) => Ok(Duration::from_secs(n)),
        _ => Err(Refusal::usage(format!("{flag} {text:?}: seconds, from 1 to {MOST_HOLD}"))),
    }
}

/// The first word of the client's lines: 1 to 32 of `A-Z a-z 0-9 . _ -`.
fn label(text: Option<&str>) -> Result<String, Refusal> {
    let label = text.unwrap_or("podssh");
    let fits =
        (1..=32).contains(&label.len()) && label.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b));
    if !fits {
        return Err(Refusal::usage(format!("--gateway-label {label:?}: 1 to 32 of A-Z a-z 0-9 . _ -")));
    }
    Ok(label.to_string())
}

// Unix's, as serve is: the modes of the files are Unix's.
#[cfg(all(test, unix))]
#[path = "serve_gateway_approve_tests.rs"]
mod tests;
