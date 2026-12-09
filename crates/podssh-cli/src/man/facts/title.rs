//! ENVIRONMENT of the title of a run in the background (T-1157), a part of
//! [`super::VARIABLES`] of its own, so that each file stays within 500 lines.

/// The variables, as [`super::VARIABLES`] holds the others.
pub(super) const VARIABLES: &[(&[&str], &str)] = &[(
    &["PODSSH_TITLE"],
    "The name that a run in the background shows in a list of processes, so that a monitor of process names \
      does not end it. A run in the background is one of --detach, -f, podssh mux start and podssh session \
      start. The default is pod-agent. \
      Give 1 to 15 letters, digits, - _ or ., or off to keep the name that started podssh. On Linux it is the \
      process name and the command line, with the words of the run hidden. On macOS and other Unix it is the \
      first word of the command line only. On Windows it changes nothing. A run is still found by podssh \
      detached, which lists each run and its title. The Title line of the settings file is the same.",
)];
