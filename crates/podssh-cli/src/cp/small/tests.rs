use super::*;

#[test]
fn only_plain_files_share_a_pipeline() {
    let plain = Shape { small: MOST, ..Shape::default() };
    assert!(fits(&plain));
    for other in [
        Shape::default(),
        Shape { small: 1, ..plain },
        Shape { delta: true, ..plain },
        Shape { inplace: true, ..plain },
        Shape { mode: Some(0o600), ..plain },
        Shape { keep: super::super::meta::Keep { sparse: true, ..plain.keep }, ..plain },
        Shape { keep: super::super::meta::Keep { owner: true, ..plain.keep }, ..plain },
    ] {
        assert!(!fits(&other), "{other:?}");
    }
}
