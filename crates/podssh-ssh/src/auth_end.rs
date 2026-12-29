//! How a login ends that let nobody in: the server refused, the exchange
//! broke, or the connection ended before the server answered (T-1375).

use std::time::Duration;

use russh::client::Handle;

use crate::auth::Step;
use crate::handler::Client;
use crate::run::HopError;

/// Why a login failed: the server refused each method, or the exchange
/// broke (no answer in time, a closed connection). A script tells the two
/// apart by the exit code of `cp` (77 and 69).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuthError {
    /// Each method that both sides have was refused.
    Refused(String),
    /// The exchange did not reach an answer.
    Broke(String),
    /// The connection ended before the server refused anything. `words` are
    /// those of a refusal, which are right where the server gave its reason
    /// as it ended the connection; `host` is its name in `accepted`.
    Unanswered { words: String, host: Option<String> },
}

impl From<String> for AuthError {
    fn from(message: String) -> Self {
        AuthError::Broke(message)
    }
}

impl std::fmt::Display for AuthError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AuthError::Refused(m) | AuthError::Broke(m) | AuthError::Unanswered { words: m, .. } => write!(f, "{m}"),
        }
    }
}

/// How long a session that ends may take to give its result.
const ENDS: Duration = Duration::from_secs(5);

/// Whether the connection ended with no answer of the server. russh ends its
/// session after a refusal with an empty list too, and gives the end of a
/// connection as such a refusal; the session's result tells the two apart.
/// It is there once: nobody may ask it again.
pub(crate) async fn over(handle: &mut Handle<Client>) -> bool {
    match tokio::time::timeout(ENDS, handle).await {
        Ok(Err(russh::Error::NoAuthMethod)) | Err(_) => false,
        Ok(_) => true,
    }
}

/// `step`, or [`Step::Ended`] where it is no answer of the server.
pub(crate) async fn answered(handle: &mut Handle<Client>, step: Step) -> Step {
    let empty = matches!(&step, Step::Failure { remaining, .. } if remaining.is_empty());
    if empty && over(handle).await {
        return Step::Ended;
    }
    step
}

/// A login that failed, with the words `said` of the server's disconnect. Only
/// the server refuses: a connection that ended before its answer is a loss,
/// which a new try can repair, and never "Permission denied".
pub(crate) fn no_login(e: AuthError, said: Option<String>, label: &str) -> HopError {
    match (e, said) {
        (AuthError::Refused(m), None) => HopError::Auth(m),
        // A server that ended the connection after too many failures says so
        // in its disconnect; the refusal keeps it (T-1237).
        (AuthError::Refused(m), Some(said)) => {
            HopError::Auth(format!("{m}\n  the server ended the connection: {said}"))
        }
        // OpenSSH refuses so the last key that MaxAuthTries allows, with no
        // other answer. The key that goes first is forgotten, or it would be
        // the only one that such a server ever sees.
        (AuthError::Unanswered { words, host }, Some(said)) if refuses(&said) => {
            if let Some(host) = host {
                crate::accepted::refused(&host);
            }
            HopError::Auth(format!("{words}\n  the server ended the connection: {said}"))
        }
        (AuthError::Unanswered { .. }, None) => {
            HopError::Unreachable(format!("{label}: the connection ended during the login, before the server answered"))
        }
        // A disconnect that the server sent says why; a request that met the
        // closed session says only "Channel send error".
        (_, Some(said)) => {
            let words = format!("{label}: the server ended the connection: {said}");
            if refuses(&said) {
                HopError::Auth(words)
            } else {
                HopError::Unreachable(words)
            }
        }
        (AuthError::Broke(m), None) => HopError::Unreachable(m),
    }
}

/// Whether the words of a disconnect, which end with the name of its reason,
/// refuse the login: OpenSSH gives each of its own as a protocol error. A
/// server that stops, or has no room, refuses nobody.
fn refuses(said: &str) -> bool {
    let reason = said.trim_end_matches(')');
    let names = ["ProtocolError", "NoMoreAuthMethodsAvailable", "IllegalUserName", "HostNotAllowedToConnect"];
    let named = names.iter().any(|r| reason.ends_with(r));
    let said = said.to_ascii_lowercase();
    named || said.contains("denied") || said.contains("authentication fail")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Only the server refuses a login.
    #[test]
    fn an_end_of_the_connection_refuses_nobody() {
        let words = || "u@h: Permission denied (publickey).".to_string();
        let open = || AuthError::Unanswered { words: words(), host: None };
        let too_many = "Too many authentication failures (ProtocolError)";
        for (error, said, refused) in [
            (AuthError::Refused(words()), None, true),
            (AuthError::Refused(words()), Some(too_many), true),
            (AuthError::Refused(words()), Some("bye (ByApplication)"), true),
            (open(), Some(too_many), true),
            (open(), Some("NoMoreAuthMethodsAvailable"), true),
            (open(), Some("HostNotAllowedToConnect"), true),
            (open(), Some("Access denied (ByApplication)"), true),
            (open(), None, false),
            (open(), Some("busy (TooManyConnections)"), false),
            (open(), Some("stopping (ByApplication)"), false),
            (open(), Some("ConnectionLost"), false),
            (AuthError::Broke("no answer".into()), Some(too_many), true),
            (AuthError::Broke("no answer".into()), Some("stopping (ByApplication)"), false),
            (AuthError::Broke("no answer".into()), None, false),
        ] {
            let got = no_login(error, said.map(str::to_string), "h");
            let text = got.to_string();
            assert_eq!(matches!(got, HopError::Auth(_)), refused, "{said:?}: {text}");
            assert!(refused || !text.contains("Permission denied"), "{said:?}: {text}");
            assert!(said.is_none_or(|said| text.contains(said)), "{text}");
        }
    }
}
