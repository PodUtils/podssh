//! The tests of `node_serve_roads`: which roads go beside serve NAME's
//! tunnel, the flags that no road of it carries, and its first line.

use super::*;

/// The tunnel goes beside the pair's road (stored, or `--pair-file`) and
/// the DERP road, each alone or both; with neither, it serves alone, here
/// too, so that a reload finds it (T-1076).
#[test]
fn the_roads_beside_the_tunnel_are_the_pair_s_and_derp_s() {
    let cases = [
        // (--derp, --pair-file, a pair stored) and the roads beside the tunnel.
        ((false, false, false), Set { derp: false, pair: false }),
        ((false, false, true), Set { derp: false, pair: true }),
        ((false, true, false), Set { derp: false, pair: true }),
        ((true, false, false), Set { derp: true, pair: false }),
        ((true, false, true), Set { derp: true, pair: true }),
        ((true, true, true), Set { derp: true, pair: true }),
    ];
    for ((derp, file, stored), set) in cases {
        assert_eq!(set_of(derp, file, stored), set, "--derp {derp}, --pair-file {file}, stored {stored}");
    }
}

/// The iroh road, a layer turned off and the channel turned off are no
/// road of this node: each is named, as a usage error would name it.
#[test]
fn the_flags_that_no_road_of_it_carries_are_named() {
    assert_eq!(not_here(&NodeArgs::default()), None);
    let cases: [(NodeArgs, &str); 4] = [
        (NodeArgs { iroh: true, ..NodeArgs::default() }, "--iroh"),
        (NodeArgs { iroh_relay: Some("https://r.example".into()), ..NodeArgs::default() }, "--iroh-relay"),
        (NodeArgs { plain: true, ..NodeArgs::default() }, "--plain"),
        (NodeArgs { no_e2e: true, ..NodeArgs::default() }, "--no-e2e"),
    ];
    for (args, flag) in cases {
        assert_eq!(not_here(&args), Some(flag));
    }
}

/// The first line names each road that runs, the DERP road first and the
/// tunnel last, and a pair that was asked and is missing after them.
#[test]
fn the_first_line_names_each_road_and_a_missing_pair() {
    let pair = Ok("the pair's road through relay.example".to_string());
    let none = Err("no pair is stored under lab".to_string());
    let tunnel = "a quick tunnel of Cloudflare's at https://x.trycloudflare.com";
    assert_eq!(
        roads_line(true, Some(&pair), tunnel),
        format!("the DERP road, the pair's road through relay.example and {tunnel}")
    );
    assert_eq!(roads_line(false, Some(&pair), tunnel), format!("the pair's road through relay.example and {tunnel}"));
    assert_eq!(
        roads_line(true, Some(&none), tunnel),
        format!("the DERP road and {tunnel} (no pair's road: no pair is stored under lab)")
    );
    let missing = roads_line(false, Some(&none), tunnel);
    assert_eq!(missing, format!("{tunnel} (no pair's road: no pair is stored under lab)"));
    assert_eq!(roads_line(false, None, tunnel), tunnel, "a tunnel alone names no pair");
    assert_eq!(roads_line(true, None, tunnel), format!("the DERP road and {tunnel}"));
}
