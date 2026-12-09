//! `--pty` of `podssh serve` (T-111): what a pty request meets where no
//! pty opens, apart from the server's settings so that each file stays
//! short.

/// `--pty`: what a pty request that no pty serves meets (T-111).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PtyMode {
    /// A real pty, then a devpts instance of serve's own, then a tty that
    /// serve answers (Linux), then serve as the line discipline on pipes.
    #[default]
    Auto,
    /// Serve as the line discipline, with no pty tried.
    Line,
    /// A tty that serve answers by seccomp's user notification, with no pty
    /// tried; else the request is refused (Linux on x86_64 and aarch64).
    Notify,
    /// A real pty or a devpts instance; else the request is refused: no
    /// tty that serve answers or emulates (the old meaning of `no`).
    Kernel,
    /// Each pty request refused, as sshd's `PermitTTY no` (T-1231): the
    /// command or the shell runs on pipes.
    No,
}

impl PtyMode {
    /// The mode of `--pty`'s value.
    pub fn parse(value: &str) -> Option<PtyMode> {
        match value {
            "auto" => Some(PtyMode::Auto),
            "line" => Some(PtyMode::Line),
            "notify" => Some(PtyMode::Notify),
            "kernel" => Some(PtyMode::Kernel),
            "no" => Some(PtyMode::No),
            _ => None,
        }
    }
}
