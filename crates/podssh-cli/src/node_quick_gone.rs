//! The end of a quick tunnel's node that no road to the edge registered
//! (T-1159): one line, with no name, as a name that no edge holds gives a
//! visitor HTTP 530 (error 1033).

/// The line of the node's end when no road registered. `why` names each road that failed and what it said, in
/// the order of the race, the relay's leg (T-1158) last, so no list of roads
/// is kept here.
pub(crate) fn unreached(why: &str) -> String {
    format!(
        "no road registered the tunnel, so no name was printed: {why}; a quick tunnel needs port 7844 of \
         Cloudflare's edge: UDP for QUIC, or TCP directly or through a proxy that allows it; from a host \
         whose egress is TCP 80 and 443 only, use --warp (WARP's tunnel on port 443), or a relay of your own in \
         PODSSH_RELAY whose road reaches Cloudflare's addresses, which the relay leg takes"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One rule for each set of road failures: each road is named with its
    /// reason, there is no name, and the alternatives follow.
    #[test]
    fn the_line_names_each_road_and_its_reason_and_the_ways_out() {
        let sets: [&[(&str, &str)]; 4] = [
            &[("QUIC", "no answer to its probe"), ("HTTP/2", "connection refused")],
            &[("HTTP/2", "the proxy refused CONNECT: 403")],
            &[
                ("QUIC", "no answer"),
                ("HTTP/2", "timed out"),
                ("WARP", "no tunnel"),
                ("HTTP/2 through the relay", "403 not in the ALLOW list"),
            ],
            &[],
        ];
        for set in sets {
            let why = match set.is_empty() {
                true => "no road to the edge".to_string(),
                false => set.iter().map(|(road, why)| format!("{road}: {why}")).collect::<Vec<_>>().join("; "),
            };
            let line = unreached(&why);
            assert!(!line.contains('\n') && !line.contains("trycloudflare.com"), "{line}");
            assert!(line.contains("no name was printed"), "{line}");
            for (road, why) in set {
                assert!(line.contains(&format!("{road}: {why}")), "{line}");
            }
            for way in ["--warp", "a relay of your own", "port 7844", "the relay leg"] {
                assert!(line.contains(way), "{line}");
            }
        }
    }
}
