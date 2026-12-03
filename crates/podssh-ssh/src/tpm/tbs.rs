//! podssh's words over `pod-tpm`'s TPM Base Services (`transport::tbs`):
//! what its probe and its failures say, as one line that starts "no TPM: ".
//! The transport itself (tbs.dll loaded from System32 at the first use,
//! each command bounded and then cancelled with `Tbsip_Cancel_Commands`,
//! no command after a late one) is the crate's. These parts need no
//! Windows, so that each system's tests check them.

use pod_core::Failure;
use pod_tpm::transport::tbs::Probe;

/// Whether the probe of `Tbsi_GetDeviceInfo` found a TPM that podssh's
/// keys can use: a TPM 2.0. Else why not, in one line of "no TPM: ".
pub(super) fn usable(probe: Result<Probe, Failure>) -> Result<(), String> {
    match probe {
        Ok(Probe::Tpm20) => Ok(()),
        Ok(Probe::Tpm12) => {
            Err("no TPM: this host's TPM is of version 1.2 (TBS says so), and podssh's keys need 2.0".into())
        }
        Ok(Probe::NoTpm(words)) => Err(no_tpm(&words)),
        Err(e) => Err(no_tpm(&e.chain())),
    }
}

/// One line of "no TPM: " for the words of TBS. The crate's words of a code
/// can hold "no TPM: " after the call's name; it is said once, first.
pub(super) fn no_tpm(words: &str) -> String {
    let words = podssh_ws::text::plain(words);
    if words.starts_with("no TPM: ") {
        return words;
    }
    format!("no TPM: Windows' TPM Base Services refused: {}", words.replacen(": no TPM: ", ": ", 1))
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::Arc;
    use std::time::Duration;

    use pod_core::{Class, Stage};
    use pod_tpm::transport::tbs::{self, probe_of, Bounded, Context};
    use pod_tpm::transport::Limits;
    use pod_tpm::Transport;

    use super::*;

    /// Each answer of the probe: a TPM 2.0 is used; each other one, each
    /// code of TBS and a version that no TPM has, is one line that starts
    /// "no TPM: " and names its code, with "no TPM: " said once.
    #[test]
    fn each_answer_of_the_probe_is_a_tpm_2_or_one_line_of_no_tpm() {
        assert_eq!(usable(probe_of(0, 2)), Ok(()));
        let mut cases: Vec<(u32, u32, &str)> = vec![(0, 1, "1.2"), (0, 3, "version 3")];
        for code in 0x8028_4001..=0x8028_4016u32 {
            cases.push((code, 2, tbs::name(code).unwrap_or("0x")));
        }
        cases.push((0x8028_4FFF, 2, "0x80284fff"));
        for (code, version, named) in cases {
            let line = usable(probe_of(code, version)).unwrap_err();
            assert!(line.starts_with("no TPM: "), "{code:#x}: {line}");
            assert_eq!(line.matches("no TPM: ").count(), 1, "{code:#x}: {line}");
            assert!(line.contains(named), "{code:#x}: {line}");
            assert!(!line.contains('\n'), "{code:#x}: {line}");
        }
    }

    /// A context of TBS that never answers until it is cancelled, as a TPM
    /// that hangs; it counts its commands.
    struct Stalled {
        cancelled: Arc<AtomicBool>,
        sent: Arc<AtomicUsize>,
    }

    impl Context for Stalled {
        fn submit(&self, _command: &[u8]) -> Result<Vec<u8>, Failure> {
            self.sent.fetch_add(1, Ordering::SeqCst);
            while !self.cancelled.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(5));
            }
            Err(Failure::new(Stage::Host, Class::TempFail, "cancelled"))
        }

        fn cancel(&self) {
            self.cancelled.store(true, Ordering::SeqCst);
        }
    }

    /// What podssh's copy of the bound did, the crate's bound does: a late
    /// command is cancelled and said late (class `Timeout`), and the
    /// context then takes no command (class `Unavailable`), none sent.
    #[test]
    fn a_late_command_of_tbs_is_cancelled_and_the_context_takes_no_more() {
        let cancelled = Arc::new(AtomicBool::new(false));
        let sent = Arc::new(AtomicUsize::new(0));
        let stalled = Stalled { cancelled: cancelled.clone(), sent: sent.clone() };
        let limits = Limits { command: Duration::from_millis(100) };
        let mut t = Bounded::new(stalled, limits).with_grace(Duration::from_secs(2));
        let command = [0x80, 0x01, 0, 0, 0, 10, 0, 0, 0x01, 0x7B];
        let late = t.submit(&command).unwrap_err();
        assert_eq!(late.class, Class::Timeout, "{}", late.chain());
        assert!(cancelled.load(Ordering::SeqCst), "the command was cancelled");
        assert!(t.is_broken());
        let next = t.submit(&command).unwrap_err();
        assert_eq!(next.class, Class::Unavailable, "{}", next.chain());
        assert_eq!(sent.load(Ordering::SeqCst), 1, "nothing is sent after a late command");
    }
}
