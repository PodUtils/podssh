//! ENVIRONMENT of a lease of one use (T-1202) and of a session's budget: a
//! part of [`super::VARIABLES`] of its own, so that each file stays within 500
//! lines.

/// The variables, as [`super::VARIABLES`] holds the others.
pub(super) const VARIABLES: &[(&[&str], &str)] = &[
    (
        &["PODSSH_LEASE_FILE"],
        "The file of a lease of one use for one relay host, as --lease-file of podssh ssh, which wins: a private \
      file (see FILES). podssh sends the lease in the place of a relay token, to that host alone. A file that \
      cannot be used is a configuration error (78). An empty value is no value.",
    ),
    (
        &["PODSSH_SESSION_BUDGET"],
        "Lowers the bytes that podssh cp and mv carry in one relay session before they open a new one, \
      for a relay with smaller limits: a whole number of bytes, 1048576 at least. It never raises the \
      budget of THE RELAY's session limits; another value is ignored. It bounds each relay session of the \
      run too.",
    ),
];
