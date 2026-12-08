//! ENVIRONMENT of `podssh ts`'s tests and of a run that says too little
//! (T-1146). A part of [`super::VARIABLES`] of its own, so that each file
//! stays within 500 lines.

/// The variables, as [`super::VARIABLES`] holds the others.
pub(super) const VARIABLES: &[(&[&str], &str)] = &[
    (
        &["PODSSH_TS_TEST_CA_FILE"],
        "For tests only: a PEM file of CA certificates that the node of podssh ts adds to its roots. With it, \
      a test's control server of its own CA is reached with TLS checked. podssh ts says when it is set. \
      Its checks before the start trust podssh's own roots, which take a podssh-ca.pem beside the binary.",
    ),
    (
        &["PODSSH_TS_TRACE"],
        "For a run of podssh ts that says too little: a filter of the node's own tracing, such as \
      ts_runtime=debug,ts_netcheck=trace, whose events go to stderr. Unset, nothing is traced.",
    ),
];
