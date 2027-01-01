//! The identity of each end: `pod-identity` of PodUtils/podcrates. The
//! functions that read the places of the cache take podssh's places here
//! (`crate::cache::pod_places`), so that each caller keeps its call.

pub use pod_identity::*;

/// The allowlist in podssh's one grammar of a key, which also takes the
/// line that `podssh keygen -y` prints (T-938).
pub mod allow;

pub mod file {
    pub use pod_identity::file::*;

    use pod_core::entropy::Entropy;
    use pod_identity::Identity;

    /// The key kept at `place` in podssh's places, made when there is none.
    pub fn load(place: &Place, entropy: &mut dyn Entropy) -> Result<Key, String> {
        load_at(&crate::cache::pod_places(), place, entropy)
    }

    /// [`load`] over `places`. A key is looked for only where the path can
    /// be looked at, and made in the first of `places.dirs` that takes it.
    pub fn load_at(places: &pod_core::files::Places, place: &Place, entropy: &mut dyn Entropy) -> Result<Key, String> {
        let kept = reachable(&places.read(), place, &|path| std::fs::symlink_metadata(path).map(|_| ()));
        pod_identity::file::load_split(&kept, &places.dirs, place, entropy)
    }

    /// The key kept at `place` in podssh's places, read and never made.
    pub fn existing(place: &Place) -> Result<Option<Identity>, String> {
        let places = crate::cache::pod_places();
        let kept = reachable(&places.read(), place, &|path| std::fs::symlink_metadata(path).map(|_| ()));
        pod_identity::file::existing_in(&kept, place)
    }

    /// The file of the key kept at `place`, found as [`existing`] finds it.
    pub fn kept_path(place: &Place) -> Result<Option<std::path::PathBuf>, String> {
        let places = crate::cache::pod_places();
        let kept = reachable(&places.read(), place, &|path| std::fs::symlink_metadata(path).map(|_| ()));
        pod_identity::file::kept_path_in(&kept, place)
    }

    /// The directories of `dirs` where the key's file can be looked at.
    /// A directory that the user may not enter (the working directory's
    /// `.podssh` in another user's tree) answers "permission denied" for any
    /// name in it; that is no key kept there, and must not stop the search
    /// before the cache's first writable directory (T-1280). A file that is
    /// there and refused still stops it: a new key would be a new identity.
    pub fn reachable(
        dirs: &[std::path::PathBuf],
        place: &Place,
        probe: &dyn Fn(&std::path::Path) -> std::io::Result<()>,
    ) -> Vec<std::path::PathBuf> {
        let Place::Cache { name, .. } = place else { return dirs.to_vec() };
        let shut = |dir: &std::path::PathBuf| matches!(probe(&dir.join(name)), Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied);
        dirs.iter().filter(|dir| !shut(dir)).cloned().collect()
    }
}

pub mod pins {
    pub use pod_identity::pins::*;

    use pod_identity::PublicKey;

    /// The key of the node of `label` against podssh's pins.
    pub fn check(label: &str, key: &PublicKey) -> Result<Seen, PinError> {
        pod_identity::pins::check(&crate::cache::pod_places(), label, key)
    }
}
