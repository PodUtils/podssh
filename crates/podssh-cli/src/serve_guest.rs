//! `podssh serve --allow-vsock` at its start (T-1085, GitHub #373): a
//! client's jump to a guest's vsock opens only where this host can open
//! one, so a flag that could never serve is refused before any client:
//! 70 on a system with no AF_VSOCK (Linux alone has it), 69 where the
//! kernel refuses the socket (no module, or a sandbox that refuses the
//! family). The probe makes one socket and closes it; it connects nowhere.
//! A listener says the flag once at its start, as it says who can connect.

use crate::exit_codes::EXIT_NOT_IMPLEMENTED;
use crate::exitmap::sysexits::EX_UNAVAILABLE;
use crate::relay_settings::Refusal;
use crate::serve::ServeArgs;

/// The refusal of `--allow-vsock` where no vsock opens; `Ok` with no flag.
pub(crate) fn at_start(args: &ServeArgs) -> Result<(), Refusal> {
    if !args.allow_vsock {
        return Ok(());
    }
    if !cfg!(target_os = "linux") {
        let message = "--allow-vsock: AF_VSOCK is Linux's, and this system has none".to_string();
        return Err(Refusal { message, code: EXIT_NOT_IMPLEMENTED });
    }
    podssh_ssh::vsock::probe().map_err(|e| Refusal {
        message: format!("--allow-vsock: this host opens no vsock: {}", podssh_ws::text::said(&e)),
        code: EX_UNAVAILABLE,
    })?;
    // Said once at a listener's start (T-1108), as the listener's own line
    // says who can connect; never with --stdio, whose stderr is a client's.
    if !args.stdio {
        podssh_ssh::err_line!(
            "podssh serve: --allow-vsock: a client that logs in can open a port of a guest of this host by its vsock \
             (podssh ssh -J HOST vsock://CID:PORT)"
        );
    }
    Ok(())
}
