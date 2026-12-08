//! How `podssh relay serve` dials its targets, and which private ones
//! (T-457, T-635), in the words of its first line; the node behind a quick
//! tunnel reads the same. Apart from `relay_serve.rs` so that each file
//! stays within 500 lines.

use podssh_relay::serve::egress::Egress;
use podssh_relay::serve::ranges::Range;

use crate::relay_settings::Refusal;

/// How the role dials its targets (T-457): through the proxy that this
/// host's variables name, as each client of podssh does, else directly. A
/// proxy that cannot be read stops the start (78), as a client refuses it.
pub(crate) fn egress_of() -> Result<Egress, Refusal> {
    Egress::from_env().map_err(|why| Refusal::config(format!("the proxy of this host: {why}")))
}

/// The egress in the words of the first line, after a comma; nothing when
/// the role dials directly.
pub(crate) fn egress_shown(egress: &Egress) -> String {
    egress.shown().map(|words| format!(", {words}")).unwrap_or_default()
}

/// The private ranges of `--routes` (T-635), each read strictly, as an
/// exit's: none without the flag; with `--allow-private`, which dials each
/// address, a refusal (64), as the two say opposite things. The node behind
/// a quick tunnel reads the same.
pub(crate) fn routes_of(text: Option<&str>, private: bool) -> Result<Vec<(String, Range)>, Refusal> {
    let Some(text) = text else { return Ok(Vec::new()) };
    if private {
        return Err(Refusal::usage(
            "--routes names the private ranges that the relay dials, and --allow-private dials each address: give \
             one of them",
        ));
    }
    podssh_relay::serve::ranges::list(text).map_err(|why| Refusal::usage(format!("--routes {text}: {why}")))
}

/// The private targets of the first line, after a comma: each, those of
/// the ranges, or none.
pub(crate) fn inside_shown(private: bool, routes: &[(String, Range)]) -> String {
    match (private, routes) {
        (true, _) => ", private targets too".to_string(),
        (false, []) => String::new(),
        (false, routes) => {
            let words: Vec<&str> = routes.iter().map(|(word, _)| word.as_str()).collect();
            format!(", the private targets in {} too", words.join(", "))
        }
    }
}
