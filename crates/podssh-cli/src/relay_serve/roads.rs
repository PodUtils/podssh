//! `--relay-roads WORDS` of `podssh relay serve` (T-720): the meeting points
//! of a net on the role's one listener, `iroh` (iroh's relay protocol at
//! `/relay`, `podssh_relay::serve::meet`'s) and `derp` (DERP at `/derp`,
//! `relay_serve/derp.rs`'s), each with the probes `/ping` and
//! `/generate_204`. Whom each admits follows the role's other flags: iroh's
//! endpoints as `--mint` admits a key (an endpoint's key is a key of
//! podssh's identity); DERP's node keys by `--derp-keys FILE`, or each one
//! where the role mints for anyone, as derper with no `--verify-clients`.
//! A road that would admit nobody stops the start. No listener of its own.
//! iroh's protocol v3 binds a client's signature to the relay's URL: the
//! role's names make those URLs (T-1122), and with none it offers v2 and v1.

use std::sync::Arc;

use podssh_relay::serve::published::Published;
use podssh_relay::serve::Mint;

use super::certs::{Certs, Source};
use super::derp_keys::Fetch;
use super::{derp, ServeArgs};
use crate::relay_settings::Refusal;

/// The roads that `--relay-roads` named.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Roads {
    pub iroh: bool,
    pub derp: bool,
}

/// The roads of `words`: `iroh`, `derp`, or both, separated by commas.
pub(super) fn parse(words: Option<&str>) -> Result<Roads, Refusal> {
    let mut roads = Roads::default();
    let Some(words) = words else { return Ok(roads) };
    for word in words.split(',').map(str::trim) {
        match word {
            "iroh" => roads.iroh = true,
            "derp" => roads.derp = true,
            _ => return Err(Refusal::usage(format!("--relay-roads {words:?}: iroh, derp, or iroh,derp"))),
        }
    }
    Ok(roads)
}

/// The roads turned on: the words of the start's line, empty with none.
/// `--derp-keys FILE` alone turns DERP on, as before (T-106); with
/// `--derp-keys-url`, `fetched` keeps that file (T-1133). With
/// `iroh_token`, iroh's relay asks each client for a token of `iroh`.
pub(super) fn of(
    words: Option<&str>,
    derp_keys: Option<&str>,
    fetched: Option<&Fetch>,
    mint: &Mint,
    iroh_token: bool,
) -> Result<String, Refusal> {
    let roads = parse(words)?;
    let mut shown = String::new();
    if roads.derp || derp_keys.is_some() {
        shown.push_str(&derp_of(derp_keys, fetched, mint)?);
    }
    if roads.iroh {
        shown.push_str(&iroh(mint)?);
        if iroh_token {
            shown.push_str(" and a token of iroh, minted at /v1/mint for a name of the label iroh");
        }
    }
    Ok(shown)
}

/// DERP for the keys of a file (kept by a fetch, or its owner's), or for
/// each key where the role mints for anyone.
fn derp_of(keys: Option<&str>, fetched: Option<&Fetch>, mint: &Mint) -> Result<String, Refusal> {
    if let Some(fetch) = fetched {
        return fetch.enable();
    }
    if keys.is_some() {
        return derp::of(keys);
    }
    if !matches!(mint, Mint::Anyone) {
        let why = "--relay-roads derp: name the node keys that it admits with --derp-keys FILE. \
                   With --mint anyone, it admits each key.";
        return Err(Refusal::usage(why));
    }
    podssh_relay::serve::derp::enable_open();
    Ok(", DERP at /derp for each node key (--mint anyone), with /generate_204".into())
}

/// iroh's relay protocol, for the endpoints that `--mint` admits.
#[cfg(feature = "iroh")]
fn iroh(mint: &Mint) -> Result<String, Refusal> {
    if matches!(mint, Mint::Nobody) {
        let why = "--relay-roads iroh admits the keys that --mint admits, and --mint nobody admits none. \
                   Give --mint anyone, keys:FILE or net.";
        return Err(Refusal::usage(why));
    }
    podssh_relay::serve::meet::enable_iroh();
    Ok(format!(", iroh's relay protocol at /relay for the endpoints of --mint {}, with /ping", mint.word()))
}

/// No iroh road in this build: refused with exit 70, as an iroh destination.
#[cfg(not(feature = "iroh"))]
fn iroh(_: &Mint) -> Result<String, Refusal> {
    Err(Refusal {
        message: crate::ssh::iroh::not_built("--relay-roads iroh"),
        code: crate::exit_codes::EXIT_NOT_IMPLEMENTED,
    })
}

/// The names by which a client reaches the role, which bind iroh's protocol
/// v3 (T-1122): the DNS names of the certificate served now, the name of
/// `--acme` (also before its certificate comes) and the host of
/// `--resume-host`; never a name of `--publish`, which the node behind it
/// answers. Read at the start and again at each change of the certificate
/// (a reload of `--cert`, ACME's first or renewed one), so that v3 takes a
/// new name with no restart.
pub(super) struct Follow {
    acme: Vec<String>,
    resume_host: Option<String>,
    published: Arc<Published>,
    /// The listener's port, beside the default one.
    port: u16,
}

impl Follow {
    pub(super) fn new(s: &ServeArgs, source: &Source, published: &Arc<Published>, port: u16) -> Follow {
        let acme = match source {
            Source::Acme { names, .. } => names.clone(),
            Source::Files { .. } => Vec::new(),
        };
        Follow { acme, resume_host: s.resume_host.clone(), published: published.clone(), port }
    }

    /// The names of the role with the certificate's `leaf` names.
    fn names(&self, leaf: Vec<String>) -> Vec<String> {
        names_of(leaf, &self.acme, self.resume_host.as_deref(), &self.published)
    }

    /// Give iroh's road the names of `certs` as the role starts: the words
    /// that the start's line adds after the road's.
    pub(super) fn start(&self, certs: &Certs) -> String {
        iroh_names(self.names(leaf_of(certs)), self.port)
    }

    /// The names of `certs` again, after its certificate may have changed:
    /// the line that says so where they changed, else none. Nothing where
    /// iroh's road is off.
    pub(super) fn again(&self, certs: &Certs) -> Option<String> {
        self.changed(leaf_of(certs))
    }

    /// [`Follow::again`] of the certificate's `leaf` names.
    #[cfg(feature = "iroh")]
    fn changed(&self, leaf: Vec<String>) -> Option<String> {
        use podssh_relay::serve::meet;
        if !meet::iroh() {
            return None;
        }
        self.held(leaf)
    }

    /// No iroh road in this build: no names to follow.
    #[cfg(not(feature = "iroh"))]
    fn changed(&self, _: Vec<String>) -> Option<String> {
        None
    }

    /// Hold the names of `leaf` where they differ from the names held now;
    /// the line that says so.
    #[cfg(feature = "iroh")]
    fn held(&self, leaf: Vec<String>) -> Option<String> {
        use podssh_relay::serve::meet;
        let names = meet::IrohNames::new(self.names(leaf), [self.port]);
        if names == meet::protocol::names() {
            return None;
        }
        let line = format!("the certificate's names changed: iroh's relay protocol{}", iroh_words(&names));
        meet::set_iroh_names(names);
        Some(line)
    }
}

/// The DNS names of the certificate that `certs` serves now; none before
/// ACME's first one comes.
fn leaf_of(certs: &Certs) -> Vec<String> {
    certs.names()
}

/// Whether `names` holds `name` already, of either case.
fn names_has(names: &[String], name: &str) -> bool {
    names.iter().any(|held| held.eq_ignore_ascii_case(name))
}

/// The names of the role, of its facts alone.
fn names_of(leaf: Vec<String>, acme: &[String], resume_host: Option<&str>, published: &Published) -> Vec<String> {
    let mut names = leaf;
    names.extend(acme.iter().filter(|name| !names_has(&names, name)).cloned().collect::<Vec<_>>());
    // `HOST[:PORT]`: the name alone.
    let host = resume_host.map(|host| match host.rsplit_once(':') {
        Some((name, port)) if !name.ends_with(':') && port.parse::<u16>().is_ok() => name,
        _ => host,
    });
    names.extend(host.map(str::to_string));
    names.retain(|name| !published.holds(name));
    names
}

/// Give iroh's road the role's `names` and the listener's `port`, which
/// bind the signature of v3; the words that the start's line adds after
/// the road's: v3 for its names, or v2 and v1 alone with none. Nothing
/// where the road is off.
#[cfg(feature = "iroh")]
fn iroh_names(names: Vec<String>, port: u16) -> String {
    use podssh_relay::serve::meet;
    if !meet::iroh() {
        return String::new();
    }
    let names = meet::IrohNames::new(names, [port]);
    let words = iroh_words(&names);
    meet::set_iroh_names(names);
    words
}

/// No iroh road in this build: no words.
#[cfg(not(feature = "iroh"))]
fn iroh_names(_: Vec<String>, _: u16) -> String {
    String::new()
}

#[cfg(feature = "iroh")]
fn iroh_words(names: &podssh_relay::serve::meet::IrohNames) -> String {
    match names.names() {
        [] => " (v2 and v1 alone: the certificate names no host, and v3 binds a client's signature to the \
               relay's name)"
            .into(),
        held => format!(" (v3 for {}, and v2 and v1)", held.join(" ")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_words_are_iroh_derp_or_both() {
        assert_eq!(parse(None).unwrap(), Roads::default());
        assert_eq!(parse(Some("iroh")).unwrap(), Roads { iroh: true, derp: false });
        assert_eq!(parse(Some("derp")).unwrap(), Roads { iroh: false, derp: true });
        assert_eq!(parse(Some("iroh, derp")).unwrap(), Roads { iroh: true, derp: true });
        for bad in ["", "tailscale", "iroh,,derp", "IROH"] {
            let refused = parse(Some(bad)).expect_err(bad);
            assert_eq!(refused.code, crate::exit_codes::EXIT_USAGE, "{bad}");
            assert!(refused.message.contains("iroh, derp, or iroh,derp"), "{bad}: {}", refused.message);
        }
    }

    #[test]
    fn derp_with_no_file_admits_nobody_unless_the_role_mints_for_anyone() {
        let refused = of(Some("derp"), None, None, &Mint::Nobody, false).expect_err("no file, no mint for anyone");
        assert!(refused.message.contains("--derp-keys FILE"), "{}", refused.message);
        assert_eq!(of(None, None, None, &Mint::Nobody, false).unwrap(), "", "no road named, none on");
    }

    #[cfg(feature = "iroh")]
    #[test]
    fn iroh_with_a_mint_for_nobody_admits_nobody_and_stops_the_start() {
        let refused = of(Some("iroh"), None, None, &Mint::Nobody, false).expect_err("nobody");
        assert_eq!(refused.code, crate::exit_codes::EXIT_USAGE);
        assert!(refused.message.contains("--mint nobody admits none"), "{}", refused.message);
    }

    // T-1122: the names that bind v3, never a published one, and the words
    // of the start's line with names and with none.
    #[test]
    fn the_names_of_v3_are_the_role_s_own_and_never_a_published_one() {
        let published = Published::of(&["site.example.org=p-0123".to_string()]).unwrap();
        let leaf = vec!["relay.example.org".to_string(), "site.example.org".into()];
        let names = names_of(leaf, &["acme.example.org".into()], Some("one.example.org:8443"), &published);
        assert_eq!(names, ["relay.example.org", "acme.example.org", "one.example.org"]);
        assert_eq!(names_of(vec![], &[], Some("[::1]:443"), &published), ["[::1]"]);
        assert!(names_of(vec![], &[], None, &published).is_empty());
        // Each --acme name, once, before its certificate comes (T-1133).
        let acme = ["a.example.org".to_string(), "b.example.org".into()];
        assert_eq!(names_of(vec!["a.example.org".into()], &acme, None, &published), ["a.example.org", "b.example.org"]);
    }

    #[cfg(feature = "iroh")]
    #[test]
    fn the_start_s_line_says_v3_for_the_names_or_v2_and_v1_alone() {
        use podssh_relay::serve::meet::IrohNames;
        let held = iroh_words(&IrohNames::new(["relay.example.org".to_string()], [443]));
        assert_eq!(held, " (v3 for relay.example.org, and v2 and v1)");
        let bare = iroh_words(&IrohNames::new([], [443]));
        assert!(bare.starts_with(" (v2 and v1 alone: the certificate names no host"), "{bare}");
    }

    // T-1122: a change of the certificate's names reaches the handshake of
    // v3, once, with a line; the same names again change nothing.
    #[cfg(feature = "iroh")]
    #[test]
    fn the_names_of_v3_follow_a_change_of_the_certificate() {
        use podssh_relay::serve::meet::protocol::names;
        let published = Arc::new(Published::of(&["site.example.org=p-0123".to_string()]).unwrap());
        let follow = Follow { acme: Vec::new(), resume_host: None, published, port: 8443 };
        let first = follow.held(vec!["a.example.org".into()]).expect("the first names");
        assert!(first.ends_with(" (v3 for a.example.org, and v2 and v1)"), "{first}");
        assert_eq!(follow.held(vec!["a.example.org".into()]), None, "the same names again");
        // A reload of --cert, or ACME's renewal, for another name.
        let renewed = follow.held(vec!["b.example.org".into(), "site.example.org".into()]).expect("a new name");
        assert!(renewed.starts_with("the certificate's names changed: "), "{renewed}");
        assert!(renewed.contains("v3 for b.example.org,"), "{renewed}");
        assert_eq!(names().names(), ["b.example.org"]);
        let bare = follow.held(vec![]).expect("no name");
        assert!(bare.contains("v2 and v1 alone"), "{bare}");
        assert!(names().is_empty());
    }

    #[cfg(not(feature = "iroh"))]
    #[test]
    fn iroh_in_a_build_with_no_iroh_road_is_refused_with_70() {
        let refused = of(Some("iroh"), None, None, &Mint::Anyone, false).expect_err("no iroh road");
        assert_eq!(refused.code, crate::exit_codes::EXIT_NOT_IMPLEMENTED);
        assert!(refused.message.contains("--features iroh"), "{}", refused.message);
    }
}
