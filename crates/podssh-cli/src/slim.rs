//! The slim build (T-1086): `--no-default-features --features slim-serve`,
//! the release's small static binary for a bootstrap host with little disk
//! or bandwidth. It has each road and command of a build with no feature,
//! and none of the optional roads of the release's full binary (iroh,
//! WARP and ZeroTier's C++ core). Two things differ at run time: `podssh
//! update` takes the slim binary of a release, so that an update keeps the
//! host slim, and a refusal of a road that the full binary has names that
//! binary, as the user of a slim binary did not choose the build.

/// Whether this binary is the slim build.
pub const SLIM: bool = cfg!(feature = "slim-serve");

/// The first part of the name of this build's binary in a release
/// (`podssh-slim-x86_64-unknown-linux-musl`).
pub const ASSET_PROGRAM: &str = if SLIM { "podssh-slim" } else { crate::update::PROGRAM };

/// The words that a refusal of a road of the release's full binary adds:
/// in the slim build, the file of the release that has the road; in each
/// other build, nothing.
pub fn full_binary_hint() -> String {
    if !SLIM {
        return String::new();
    }
    let full = match crate::update::target() {
        Some(target) => crate::update::full_asset(target),
        None => "full binary".to_string(),
    };
    format!("; this binary is the slim build, and the release's {full} has the road")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_slim_build_takes_and_names_its_own_files() {
        if SLIM {
            assert_eq!(ASSET_PROGRAM, "podssh-slim");
            let hint = full_binary_hint();
            assert!(hint.starts_with("; this binary is the slim build"), "{hint}");
            // The full binary's file, never the slim one's.
            assert!(!hint.contains("podssh-slim"), "{hint}");
        } else {
            assert_eq!(ASSET_PROGRAM, "podssh");
            assert_eq!(full_binary_hint(), "");
        }
    }

    /// A road that the release's full binary has and this build has not is
    /// refused with a line that names the feature, and in the slim build the
    /// full binary too. The exit code is 70 at each caller
    /// (`tests/iroh_not_built.rs`, `tests/warp_not_built.rs`).
    #[test]
    fn a_road_of_the_full_binary_is_refused_with_a_true_line() {
        let mut lines = Vec::new();
        if !cfg!(feature = "iroh") {
            lines.push((crate::ssh::iroh::not_built("iroh:x"), "--features iroh"));
        }
        if !cfg!(feature = "warp") {
            lines.push((crate::ssh::cloud::warp::not_built("warp://github.com"), "--features warp"));
        }
        for (line, feature) in lines {
            assert!(line.contains("is not in this build"), "{line}");
            assert!(line.contains(feature), "{line}");
            assert_eq!(line.contains("slim build"), SLIM, "{line}");
            assert!(!line.contains('\n'), "one line: {line}");
        }
    }
}
