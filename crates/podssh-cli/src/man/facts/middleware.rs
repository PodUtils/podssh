//! ENVIRONMENT of `podssh relay serve` as a deployment's middleware
//! (T-1133): the files of its secrets, where no flag names them, as the unit
//! of `--print-unit` gives its credentials of systemd. A part of
//! [`super::VARIABLES`] of its own, so that each file stays within 500 lines.

/// The variables, as [`super::VARIABLES`] holds the others.
pub(super) const VARIABLES: &[(&[&str], &str)] = &[
    (
        &["PODSSH_TOKEN_SECRET_FORWARD", "PODSSH_TOKEN_SECRET_IROH"],
        "podssh relay serve: the file of the secret of the scope forward or iroh, where no --token-secret \
      names that scope. The unit of --print-unit sets them to its credentials of systemd.",
    ),
    (
        &["CREDENTIALS_DIRECTORY"],
        "Set by systemd for a unit with LoadCredential=. A secret of podssh relay serve that no flag and no \
      variable names is read there: token-forward, token-iroh or derp-keys-token, as the unit of --print-unit \
      loads them. A systemd older than 250 sets no variable of %d.",
    ),
    (
        &["PODSSH_DERP_KEYS_TOKEN"],
        "podssh relay serve --derp-keys-url: the file of the bearer token, where no --derp-keys-token names \
      one. The unit of --print-unit sets it to its credential of systemd.",
    ),
];
