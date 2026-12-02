//! The start of a program on a session channel (T-108, T-110, T-222),
//! apart from the handler so that each file stays short: a channel runs one
//! program; a login shell on a pty may be kept (T-159) or offered by name
//! (T-837); a program that did not start ends its channel with its line.

use russh::server::Session;
use russh::ChannelId;

use super::super::channel::Program;
use super::super::program::start_program;
use super::super::share_view;
use super::Served;

impl Served {
    /// Run `program` on the channel `id`: success once it runs; else its
    /// line on the channel's stderr and the status 1, so the client says why.
    /// `original` is the client's command where a forced one replaced it.
    pub(super) async fn start(
        &mut self,
        id: ChannelId,
        program: Program<'_>,
        original: Option<Vec<u8>>,
        session: &mut Session,
    ) -> Result<(), russh::Error> {
        let settings = self.settings.clone();
        let shares = self.control.live.shares.clone();
        // A login shell on a pty may be kept (T-159).
        let keeper = if matches!(program, Program::Login) { self.keeper(id) } else { None };
        let Some(open) = self.channels.get_mut(&id) else { return Self::refuse(id, session) };
        // A channel runs one program, as RFC 4254 has it.
        if open.started() {
            return Self::refuse(id, session);
        }
        // With --share, the login shell on a pty is offered by name (T-837).
        if settings.share && matches!(program, Program::Login) {
            open.offer = Some(shares);
        }
        open.keeper = keeper;
        let started = if settings.no_shell {
            Err("--no-shell: this server runs no command and no shell".to_string())
        } else {
            start_program(open, id, &settings, program, original).await
        };
        let told = share_view::told(open);
        let pty = open.on_pty();
        match started {
            Ok(()) => {
                session.channel_success(id)?;
                // The names of -R that no session showed yet (T-123), then its own.
                let told: String = self.remote.untold().into_iter().chain(told).collect();
                if told.is_empty() {
                    Ok(())
                } else {
                    session.extended_data(id, 1, told.into_bytes())
                }
            }
            // A channel whose program did not start can run nothing else,
            // so it ends here: the client waits for no close of its own.
            // The line also goes to serve's stderr, as a rule's refusal does.
            Err(line) => {
                self.settings.say(&format!("key {}: refused: {line}", self.who));
                Self::ended_with(id, &line, pty, session)
            }
        }
    }
}
