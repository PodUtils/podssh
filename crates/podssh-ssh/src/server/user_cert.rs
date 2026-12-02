//! User certificates (T-1078): OpenSSH's `*-cert-v01@openssh.com` keys,
//! signed by a CA that serve trusts, checked as sshd checks them (OpenSSH's
//! `sshkey_cert_check_authority` and `sshauthopt_from_cert`): a user
//! certificate, not a host's; whose CA signed it with no SHA-1 (`ssh-rsa`,
//! which sshd refuses since 8.2) and whose CA's signature verifies; from a
//! CA of `--trusted-user-ca-keys` or of a `cert-authority` line; inside its
//! times, its start taken [`SKEW`] early; not revoked; with a principal that
//! serve takes; and with each critical option known and met.
//!
//! The principal is checked against the account, never the login name: each
//! login of serve gets the one account that runs it, so the name that the
//! client asks for grants nothing, and a certificate for bob logs in as
//! `bob@host` to nobody but bob's account. A `cert-authority` line's
//! `principals=` names the principals that its certificates may hold; else
//! `--cert-principals`, else the name of the account that runs serve, as
//! sshd asks for the target account's name. A certificate that names no
//! principal is refused: sshd takes one under a `cert-authority` line with
//! no `principals=`, and serve does not.
//!
//! The certificate's options are rules of the login (`Rules`), merged with
//! the line's, the stricter of each, as sshd's `sshauthopt_merge`: a
//! missing `permit-*` extension turns its permission off; `force-command`
//! is the forced command, refused where the line forces another;
//! `source-address` must hold the client's address; `verify-required` asks
//! the security key to verify the user; a touch is asked unless both the
//! line (if any) and the certificate say `no-touch-required`. The
//! certificate's end is the rules' `expiry`, which `--revoke-ends-sessions`
//! ends a session at.

use std::net::IpAddr;
use std::sync::Arc;

use russh::keys::ssh_key::certificate::CertType;
use russh::keys::ssh_key::Certificate;
use russh::keys::PublicKey;

use super::{Admission, Authorized};
use crate::hostcert::stamp;
use crate::server::host_cert::{signed_with_sha1, SHA1_CA};
use crate::server::options::{cidr, Rules};
use crate::server::rules::{in_block, Context};

/// The seconds that a certificate is taken before its start: a CA whose
/// clock runs ahead of this host's signs one that starts "now" by its own
/// clock. Its end has no such grace, as sshd gives none: a grace there
/// would lengthen the life of each certificate that leaked.
pub const SKEW: u64 = 60;

/// The most principals that one line of serve's log names.
const SHOWN: usize = 8;

/// Where a certificate's CA is trusted.
enum Authority<'a> {
    /// `--trusted-user-ca-keys`, with the file and line.
    File(&'a str),
    /// A `cert-authority` line: its rules, and where it is.
    Line(&'a Rules, &'a str),
}

impl Authorized {
    /// The principals that a certificate must name where no `principals=`
    /// names them, and what named them, for serve's lines: the names of
    /// `--cert-principals`, or the account that runs serve. None takes no
    /// certificate of such a CA.
    pub fn set_principals(&mut self, names: Vec<String>, from: &str) {
        self.principals = names;
        self.principals_from = from.to_string();
    }

    /// Whether a CA of the set has no principals to check: a CA of
    /// `--trusted-user-ca-keys`, or a `cert-authority` line with no
    /// `principals=`, while [`Authorized::set_principals`] named none.
    /// Such a set takes no certificate of it; the start refuses it.
    pub fn needs_principals(&self) -> bool {
        let line = self.entries.iter().any(|e| e.rules.cert_authority && e.rules.principals.is_none());
        self.principals.is_empty() && (!self.cas.is_empty() || line)
    }

    /// The set lets nobody in, and is still taken: a reload took its last
    /// CA out, and a key or a CA must be named again (T-1078).
    pub fn close(&mut self) {
        self.closed = true;
    }

    /// Whether `cert` may log in under `at`, and with which rules:
    /// [`Admission::Unlisted`] where no trusted CA and no `cert-authority`
    /// line names its CA; else the first authority of its CA that lets it
    /// in (the file's first, then the lines, as sshd), or each one's reason.
    /// The login name is not asked: it selects no account.
    pub fn admit_certificate(&self, cert: &Certificate, at: &Context) -> Admission {
        let ca = cert.signature_key();
        let mut authorities: Vec<Authority<'_>> =
            self.cas.iter().filter(|(key, _)| key == ca).map(|(_, origin)| Authority::File(origin)).collect();
        let lines = self.entries.iter().filter(|e| e.rules.cert_authority && e.key == *ca);
        authorities.extend(lines.map(|e| Authority::Line(&e.rules, &e.origin)));
        if authorities.is_empty() {
            return Admission::Unlisted;
        }
        if let Some(why) = checked(cert, at).err().or_else(|| self.revoked.certificate(cert)) {
            return Admission::Refused(vec![why]);
        }
        let mut refused = Vec::new();
        for authority in &authorities {
            match authority.admits(cert, at, &self.principals, &self.principals_from) {
                Ok(rules) => return Admission::Admitted(Arc::new(rules)),
                Err(why) => refused.push(why),
            }
        }
        Admission::Refused(refused)
    }

    /// Why `key`, or the certificate `cert` whose key it is, may not attach
    /// to a shared shell by its name (T-837), or None. A name lets any key
    /// in, but never a revoked one, nor a certificate that is not valid now
    /// (its type, its CA's signature, its times), whoever its CA is.
    pub fn share_refusal(&self, key: &PublicKey, cert: Option<&Certificate>, at: &Context) -> Option<String> {
        match cert {
            Some(cert) => checked(cert, at).err().or_else(|| self.revoked.certificate(cert)),
            None => self.revoked.key(key.key_data()),
        }
    }
}

impl Authority<'_> {
    /// The rules of `cert`'s login under this authority, or why not; a CA
    /// with no `principals=` takes the set's `principals`, named by `from`.
    fn admits(&self, cert: &Certificate, at: &Context, principals: &[String], from: &str) -> Result<Rules, String> {
        let default: Vec<&str> = principals.iter().map(String::as_str).collect();
        match self {
            Authority::File(origin) => {
                let named = |why: String| format!("{origin}: {why}");
                let matched = principal(cert, &default, from).map_err(named)?;
                // A certificate of a trusted CA logs in under its own options
                // alone, as in sshd: the certificate decides the touch.
                let base = Rules { no_touch_required: true, ..Rules::default() };
                let rules = ruled(&base, cert, at.peer).map_err(named)?;
                Ok(Rules { principal: Some(matched), ..rules })
            }
            Authority::Line(rules, origin) => {
                let named = |why: String| if origin.is_empty() { why } else { format!("{origin}: {why}") };
                rules.admits(at).map_err(named)?;
                let matched = match rules.principals.as_deref() {
                    Some(list) => {
                        let listed: Vec<&str> = list.split(',').collect();
                        principal(cert, &listed, "the line's principals=").map_err(named)?
                    }
                    None => principal(cert, &default, from).map_err(named)?,
                };
                let merged = ruled(rules, cert, at.peer).map_err(named)?;
                Ok(Rules { principal: Some(matched), ..merged })
            }
        }
    }
}

/// What holds for each authority, and for a name of a shared shell: a user
/// certificate, signed with no SHA-1, whose CA's signature verifies, inside
/// its times.
fn checked(cert: &Certificate, at: &Context) -> Result<(), String> {
    if cert.cert_type() != CertType::User {
        return Err("a host certificate, not a user certificate".into());
    }
    if signed_with_sha1(cert) {
        return Err(SHA1_CA.into());
    }
    // russh verified it before the handler; a second check costs little.
    if cert.verify_signature().is_err() {
        return Err("the CA's signature over the certificate does not verify".into());
    }
    let now = u64::try_from(at.now).unwrap_or(0);
    let (after, before) = (cert.valid_after(), cert.valid_before());
    let window =
        || format!("it is valid from {} to {}, and this host's clock says {}", stamp(after), stamp(before), stamp(now));
    if now.saturating_add(SKEW) < after {
        return Err(format!("the certificate is not valid yet: {}, {SKEW} s of skew allowed", window()));
    }
    if now >= before {
        return Err(format!("the certificate has expired: {}", window()));
    }
    Ok(())
}

/// The first principal of `cert` that `allowed` holds, whole names as sshd
/// matches them; Err says what the certificate names and what `from` takes.
fn principal(cert: &Certificate, allowed: &[&str], from: &str) -> Result<String, String> {
    let named = cert.valid_principals();
    if named.is_empty() {
        return Err("the certificate names no principal, and serve takes such a one for no account (sign it with \
                    -n NAME)"
            .into());
    }
    if allowed.is_empty() {
        return Err("serve takes no principal: it knows no name of the account that runs it; give --cert-principals \
                    NAME,... or principals= on the cert-authority line"
            .into());
    }
    if let Some(found) = named.iter().find(|p| allowed.contains(&p.as_str())) {
        return Ok(found.clone());
    }
    let named: Vec<&str> = named.iter().map(String::as_str).collect();
    Err(format!("the certificate names {}, none of the principals of {from}: {}", shown(&named), shown(allowed)))
}

/// Names for a line of serve's log: quoted, at most [`SHOWN`] of them.
fn shown(names: &[&str]) -> String {
    let first: Vec<String> = names.iter().take(SHOWN).map(|p| format!("{p:?}")).collect();
    let more = if names.len() > SHOWN { format!(" and {} more", names.len() - SHOWN) } else { String::new() };
    format!("{}{more}", first.join(", "))
}

/// `base`'s rules with those of `cert`'s options, the stricter of each;
/// Err for a critical option that serve does not know or that fails.
fn ruled(base: &Rules, cert: &Certificate, peer: Option<IpAddr>) -> Result<Rules, String> {
    let mut rules = base.clone();
    // The rules of a login, not of a CA's line.
    rules.cert_authority = false;
    rules.principals = None;
    for (name, value) in cert.critical_options().iter() {
        match name.as_str() {
            "force-command" => match base.command.as_deref() {
                Some(line) if line != value => {
                    return Err(format!(
                        "force-command: the certificate forces {value:?}, and the line's command= forces {line:?}"
                    ))
                }
                _ => rules.command = Some(value.clone()),
            },
            "source-address" => source_address(value, peer)?,
            "verify-required" => rules.verify_required = true,
            other => {
                return Err(format!(
                    "the certificate has the critical option {other:?}, which serve does not know: it is refused, as \
                     sshd refuses it"
                ))
            }
        }
    }
    let has = |name: &str| cert.extensions().contains_key(name);
    rules.no_pty |= !has("permit-pty");
    rules.no_port_forwarding |= !has("permit-port-forwarding");
    rules.no_agent_forwarding |= !has("permit-agent-forwarding");
    rules.no_x11_forwarding |= !has("permit-X11-forwarding");
    rules.no_user_rc |= !has("permit-user-rc");
    rules.no_touch_required = base.no_touch_required && has("no-touch-required");
    // The last second that it is valid; forever is no end.
    if cert.valid_before() != u64::MAX {
        let end = i64::try_from(cert.valid_before().saturating_sub(1)).unwrap_or(i64::MAX);
        rules.expiry = Some(rules.expiry.map_or(end, |was| was.min(end)));
    }
    Ok(rules)
}

/// Whether the client's address is in `list`, the addresses and CIDR
/// blocks of a certificate's `source-address`, as sshd's
/// `addr_match_cidr_list`; a list that cannot be read refuses.
fn source_address(list: &str, peer: Option<IpAddr>) -> Result<(), String> {
    let Some(peer) = peer.map(|p| p.to_canonical()) else {
        return Err(format!(
            "source-address \"{list}\": serve knows no address of this client (its stream is a pipe), so no address \
             can match"
        ));
    };
    for entry in list.split(',') {
        let (net, bits) = if entry.contains('/') {
            cidr(entry).map_err(|why| format!("source-address \"{list}\": {why}"))?
        } else {
            let ip: IpAddr =
                entry.parse().map_err(|_| format!("source-address \"{list}\": {entry:?} is not an address"))?;
            (ip, if ip.is_ipv4() { 32 } else { 128 })
        };
        if in_block(peer, net.to_canonical(), bits) {
            return Ok(());
        }
    }
    Err(format!("source-address \"{list}\": {peer} is not in it"))
}

#[cfg(test)]
#[path = "user_cert_tests.rs"]
mod tests;
