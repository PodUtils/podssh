//! `--fallback ROAD=URL` (T-1145): the deployment's own host of a road, which
//! the documents of this role name as the full guide and the fallback, and
//! for DERP as the place of admission and of the DERP map. DERP's falls back
//! to the origin of `--derp-keys-url`, the deployment that this role reads
//! its keys from.

use podssh_relay::serve::spec_doc::roads::FALLBACKS;

use super::ServeArgs;
use crate::relay_settings::Refusal;

/// The roads that a fallback names.
const ROADS: &str = "forward, derp or iroh";

/// Read each `--fallback` of `s`, and DERP's default, into the documents.
pub(super) fn set(s: &ServeArgs) -> Result<Vec<(String, String)>, Refusal> {
    let mut given = rows(&s.fallback)?;
    if !given.iter().any(|(road, _)| road == "derp") {
        if let Some(origin) = s.derp_keys_url.as_deref().and_then(origin_of) {
            given.push(("derp".into(), origin));
        }
    }
    for (road, url) in &given {
        let slot = match road.as_str() {
            "forward" => &FALLBACKS.forward,
            "derp" => &FALLBACKS.derp,
            _ => &FALLBACKS.iroh,
        };
        let _ = slot.set(url.clone());
    }
    Ok(given)
}

/// Each `ROAD=URL` of `values`, a road once.
fn rows(values: &[String]) -> Result<Vec<(String, String)>, Refusal> {
    let mut rows: Vec<(String, String)> = Vec::new();
    for value in values {
        let Some((road, url)) = value.split_once('=') else {
            return Err(Refusal::usage(format!("--fallback {value:?}: ROAD=URL, where ROAD is {ROADS}")));
        };
        let road = road.trim().to_ascii_lowercase();
        if !matches!(road.as_str(), "forward" | "derp" | "iroh") {
            return Err(Refusal::usage(format!("--fallback {value:?}: ROAD is {ROADS}")));
        }
        let Some(url) = origin_of(url.trim()) else {
            return Err(Refusal::usage(format!("--fallback {road}=...: an https:// URL of a host, with no path")));
        };
        if rows.iter().any(|(held, _)| *held == road) {
            return Err(Refusal::usage(format!("--fallback {road}: named twice")));
        }
        rows.push((road, url));
    }
    Ok(rows)
}

/// The origin of an `https://` URL, `https://HOST[:PORT]`: a URL with a user,
/// or a host of other characters, has none. A document shows it, so it
/// holds no path or query, which can carry a secret.
fn origin_of(url: &str) -> Option<String> {
    let rest = url.get(..8).filter(|s| s.eq_ignore_ascii_case("https://")).map(|_| &url[8..])?;
    let authority = rest.split(['/', '?', '#']).next()?;
    let fits = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b':' | b'[' | b']');
    (!authority.is_empty() && authority.len() <= 261 && authority.bytes().all(fits))
        .then(|| format!("https://{}", authority.to_ascii_lowercase()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fallback_is_a_road_and_an_origin_and_derp_s_comes_from_its_keys() {
        let ok = rows(&["DERP=https://Derp.Example/".into(), "iroh=https://iroh.example:8443/x?y".into()]).unwrap();
        assert_eq!(
            ok,
            [("derp".into(), "https://derp.example".into()), ("iroh".into(), "https://iroh.example:8443".into())]
        );
        for bad in
            ["derp", "ssh=https://a.example", "iroh=http://a.example", "iroh=https://u:p@a.example", "iroh=https://"]
        {
            assert!(rows(&[bad.to_string()]).is_err(), "{bad}");
        }
        assert!(rows(&["iroh=https://a.example".into(), "iroh=https://b.example".into()]).is_err());
        let keys = "https://ts.example/v1/middleware/derp-keys";
        assert_eq!(origin_of(keys).as_deref(), Some("https://ts.example"));
    }
}
