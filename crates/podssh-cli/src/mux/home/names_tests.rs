//! The variables that a home, and a copy up, read in a build for tests
//! alone; a release has none of them, so the manual does not name them.

/// A thread that nobody waits for breaks, 1.5 s after the start of any command.
pub const FAULT: &str = "PODSSH_TEST_FAULT";
/// This host has no permission bits, as Windows, for the copies up.
pub const NO_FILE_MODES: &str = "PODSSH_TEST_NO_FILE_MODES";
/// The version that a process says.
pub const VERSION: &str = "PODSSH_MUX_TEST_VERSION";
/// The version of the messages of a take-over.
pub const TAKEOVER: &str = "PODSSH_MUX_TEST_TAKEOVER";
/// A file with the step of a take-over at which the process dies, once.
pub const CRASH: &str = "PODSSH_MUX_TEST_CRASH";
/// A file with the name of the machine whose task breaks, once.
pub const PANIC: &str = "PODSSH_MUX_TEST_PANIC";
/// The program that a client starts, where it is not its own.
pub const PROGRAM: &str = "PODSSH_MUX_TEST_PROGRAM";
/// Keep the place of each large piece of memory.
pub const LIVE_BYTES: &str = "PODSSH_TEST_LIVE_BYTES";
