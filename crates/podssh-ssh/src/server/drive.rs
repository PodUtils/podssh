//! A connection's run under `podssh serve` until its end: the client leaves,
//! a stop or a reload ends it, or a listener's deadline passes; and the words
//! of an end. Apart from `mod.rs` so that each file stays short.
//!
//! russh runs the connection on a task of its own, which outlives its
//! `RunningSession`: each end here cuts the stream last (`cut.rs`), so no
//! socket stays open after serve is done with it (T-1232).

use std::sync::Arc;
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncWrite};

use super::{cut, listen, live, stop, Control, Stage};

/// How long a disconnect at the login deadline may take: a client that
/// holds the key exchange still hears nothing, and is cut (T-1232).
const AT_ONCE: Duration = Duration::from_millis(500);

/// What a connection's run watches beside the client: the server's stop,
/// the end of this connection by a reload, and a listener's deadline.
pub(super) struct Watched<'a> {
    pub(super) control: &'a Control,
    pub(super) conn: &'a live::Conn,
    pub(super) stage: tokio::sync::watch::Receiver<Stage>,
    pub(super) revoked: tokio::sync::watch::Receiver<Option<String>>,
    pub(super) login: Option<listen::Login>,
}

/// Run `handler`'s connection over `stream` until the client leaves, a stop
/// or a reload ends it, or a listener's deadline passes.
pub(super) async fn drive<S, H>(
    config: Arc<russh::server::Config>,
    stream: S,
    handler: H,
    watched: Watched<'_>,
) -> Result<(), String>
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    H: russh::server::Handler<Error = russh::Error> + Send + 'static,
{
    let Watched { control, conn, mut stage, mut revoked, login } = watched;
    let (stream, cut) = cut::cuttable(stream);
    let started = russh::server::run_stream(config, stream, handler);
    // A listener's deadline holds from the accept: russh waits for the
    // client's version line with no bound of its own here (T-631).
    let started = match login.as_ref().map(|login| (login.at, login.silent())) {
        None => started.await,
        Some((at, silent)) => tokio::time::timeout_at(at, started).await.map_err(|_| silent)?,
    };
    let mut running = started.map_err(|e| ended(&e))?;
    let handle = running.handle();
    let reaped = listen::reaped(login, conn.logged_in());
    let result = tokio::select! {
        result = &mut running => result,
        () = stop::reached(&mut stage, Stage::Stopping) => {
            stop::wind_down(handle, control, &control.groups, stop::STOPPING, running).await;
            cut.cut();
            return Ok(());
        }
        // The key was taken out by a reload, or expired: this connection
        // alone ends, as a stop ends each.
        told = live::ended(&mut revoked) => {
            stop::wind_down(handle, control, conn.groups(), &told, running).await;
            cut.cut();
            return Ok(());
        }
        // No login by the listener's deadline: the client hears the limit
        // where it can go at once, the socket closes whatever the key
        // exchange's state, and serve's log gets the same line (T-1232).
        told = reaped => {
            let mut done = false;
            let said = async {
                let _ = handle.disconnect(russh::Disconnect::ByApplication, told.clone(), String::new()).await;
                let _ = (&mut running).await;
                done = true;
            };
            let _ = tokio::time::timeout(AT_ONCE, said).await;
            cut.cut();
            // A session cut ends at its next read; a child, if any, is hung up.
            if !done {
                stop::wind_down(handle, control, conn.groups(), &told, running).await;
            }
            return Err(format!("{}: closed", told.trim_start_matches("podssh serve: ")));
        }
    };
    // The client's own end, or russh's: the stream goes with it.
    cut.cut();
    match result {
        Ok(()) => Ok(()),
        // The client's own end of the connection.
        Err(russh::Error::Disconnect | russh::Error::HUP) => Ok(()),
        Err(russh::Error::IO(e)) => closed(&e, conn.accepted()),
        Err(e) => Err(ended(&e)),
    }
}

/// An I/O error at the end of a connection (T-869). A client that closed
/// the stream after its login ended it: OpenSSH closes with no DISCONNECT
/// after a refused forward (`early eof`), and leaves before reading serve's
/// last bytes (`Broken pipe`), each at a normal end. Before a login it is
/// one true line; any other error is a failure.
fn closed(e: &std::io::Error, accepted: bool) -> Result<(), String> {
    use std::io::ErrorKind::{BrokenPipe, ConnectionAborted, ConnectionReset, UnexpectedEof};
    match e.kind() {
        BrokenPipe | ConnectionAborted | ConnectionReset | UnexpectedEof if accepted => Ok(()),
        BrokenPipe | ConnectionAborted | ConnectionReset | UnexpectedEof => {
            Err(format!("the client closed the connection before it logged in ({})", podssh_ws::text::said(&e)))
        }
        _ => Err(format!("the SSH connection failed: {}", podssh_ws::text::said(&e))),
    }
}

/// The words of a connection that failed.
fn ended(e: &russh::Error) -> String {
    format!("the SSH connection failed: {}", podssh_ws::text::said(&e))
}

#[cfg(test)]
mod tests {
    use std::io::{Error, ErrorKind};

    use super::closed;

    /// Each kind of a client's close, after a login and before one; any
    /// other error stays a failure (T-869).
    #[test]
    fn a_close_by_the_client_after_its_login_is_its_end() {
        let kinds =
            [ErrorKind::UnexpectedEof, ErrorKind::BrokenPipe, ErrorKind::ConnectionReset, ErrorKind::ConnectionAborted];
        for kind in kinds {
            let e = Error::new(kind, "the words");
            assert_eq!(closed(&e, true), Ok(()), "{kind:?}");
            let said = closed(&e, false).expect_err("before a login");
            assert!(said.starts_with("the client closed the connection before it logged in"), "{kind:?}: {said}");
        }
        for accepted in [true, false] {
            let said = closed(&Error::new(ErrorKind::InvalidData, "bad mac"), accepted).expect_err("a failure");
            assert_eq!(said, "the SSH connection failed: bad mac");
        }
    }
}
