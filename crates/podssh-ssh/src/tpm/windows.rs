//! The way to a TPM on Windows: the TPM Base Services (TBS, tbs.dll),
//! which share the TPM between programs as Linux's resource manager does:
//! the handles of a context are its own, and go when it closes.
//!
//! The transport is PodUtils/podcrates' `pod-tpm` (`transport::tbs::Tbs`,
//! feature `tbs`): it loads tbs.dll from System32 at the first probe or
//! open, not when the process starts, so a Windows without it still runs
//! podssh. Each command runs on a thread of its own for [`COMMAND_LIMIT`];
//! past it, the crate cancels it (`Tbsip_Cancel_Commands`), waits 5 s more,
//! and the context takes no more commands. podssh keeps the refusal of a
//! device that is named, and its words of "no TPM: " (`tbs.rs`).

use std::path::Path;

use pod_tpm::transport::tbs::Tbs;
use pod_tpm::transport::Limits;
use pod_tpm::Transport;

use super::tbs;
use super::COMMAND_LIMIT;

/// Where the TPM is: Windows' TPM Base Services, of which there is one.
#[derive(Debug, Clone)]
pub(super) struct Place;

impl Place {
    pub fn describe(&self) -> String {
        "Windows' TPM Base Services".into()
    }
}

/// The TPM 2.0 of TBS, which `Tbsi_GetDeviceInfo` names. A device or a
/// socket named (`-O device=`, `PODSSH_TPM_DEVICE`) is refused: TBS is the
/// one way on Windows.
pub(super) fn find(named: Option<&Path>) -> Result<Place, String> {
    if let Some(path) = named {
        return Err(format!(
            "no TPM: on Windows podssh reaches the TPM through the TPM Base Services, not through {}",
            path.display()
        ));
    }
    tbs::usable(Tbs::probe())?;
    Ok(Place)
}

/// A context of TBS for the TPM 2.0, each command bounded.
pub(super) fn open(_place: &Place) -> Result<Box<dyn Transport>, String> {
    match Tbs::open(Limits { command: COMMAND_LIMIT }) {
        Ok(context) => Ok(Box::new(context)),
        Err(e) => Err(tbs::no_tpm(&e.chain())),
    }
}
