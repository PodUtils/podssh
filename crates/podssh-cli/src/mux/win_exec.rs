//! A command of `exec` in the daemon of a mux on Windows (T-1082): a session
//! channel of the daemon's one connection, with no pty, whose stdin comes
//! from the client's frames and whose stdout, stderr and status go back as
//! frames. Each write to the session waits beside the channel's messages
//! (`podssh_ssh::io::beside`, T-780), as the pumps of `podssh ssh` do, so a
//! command that writes while it reads never stalls the connection.

use podssh_ssh::io::beside::{self, beside, Backlog};
use podssh_ssh::russh::ChannelMsg;
use podssh_ssh::{Connection, Log, EXIT_FAILURE};
use tokio::io::{AsyncRead, AsyncWrite};

use super::frame::{self, Frames, Kind};

/// Run `command` on `handle` for the client of `frames` and `wr`: the reply
/// first, then the copy, then the status (255 when none came).
pub(super) async fn run<R, W>(
    handle: &Connection,
    command: &str,
    rd: &mut R,
    frames: &mut Frames,
    wr: &mut W,
    log: &Log,
) where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    let channel = match handle.channel_open_session().await {
        Ok(channel) => channel,
        Err(e) => {
            let why = format!("the server opened no session: {}", podssh_ssh::run::describe(&e));
            let _ = frame::write(wr, Kind::Reply, &frame::failed(EXIT_FAILURE, &why)).await;
            return;
        }
    };
    if let Err(e) = channel.exec(true, command.as_bytes().to_vec()).await {
        let why = format!("the command did not go: {}", podssh_ssh::run::describe(&e));
        let _ = frame::write(wr, Kind::Reply, &frame::failed(EXIT_FAILURE, &why)).await;
        return;
    }
    if frame::write(wr, Kind::Reply, &frame::ok(serde_json::Map::new())).await.is_err() {
        let _ = channel.close().await;
        return;
    }
    let (mut reader, writer) = channel.split();
    let mut aside = Backlog::default();
    let no_watch = || {};
    let mut status: Option<i32> = None;
    let mut reading = true;
    loop {
        tokio::select! {
            got = frames.next(rd), if reading => match got {
                Ok(Some((Kind::Stdin, data))) => {
                    let sent = if data.is_empty() {
                        Ok(())
                    } else {
                        beside(writer.data_bytes(data), &mut reader, &mut aside, &no_watch).await
                    };
                    reading = sent.is_ok();
                }
                Ok(Some((Kind::StdinEof, _))) => {
                    reading = false;
                    let _ = beside(writer.eof(), &mut reader, &mut aside, &no_watch).await;
                }
                // The client went, or spoke out of turn: its command ends
                // with it, as a session ends with the ssh that held it.
                other => {
                    if let Ok(Some((kind, _))) = other {
                        log.verbose(&format!("mux: a client sent {kind:?} during a command; the command ends"));
                    }
                    let _ = beside(writer.close(), &mut reader, &mut aside, &no_watch).await;
                    return;
                }
            },
            msg = beside::next(&mut reader, &mut aside) => match msg {
                Some(ChannelMsg::Data { data }) => {
                    if frame::write(wr, Kind::Stdout, &data).await.is_err() {
                        let _ = beside(writer.close(), &mut reader, &mut aside, &no_watch).await;
                        return;
                    }
                }
                Some(ChannelMsg::ExtendedData { data, .. }) => {
                    if frame::write(wr, Kind::Stderr, &data).await.is_err() {
                        let _ = beside(writer.close(), &mut reader, &mut aside, &no_watch).await;
                        return;
                    }
                }
                Some(ChannelMsg::ExitStatus { exit_status }) => status = Some(podssh_ssh::io::status_code(exit_status)),
                Some(ChannelMsg::ExitSignal { signal_name, .. }) => {
                    status = Some(podssh_ssh::signals::number(&signal_name).map_or(EXIT_FAILURE, |n| 128 + n));
                }
                Some(ChannelMsg::Failure) => {
                    let _ = frame::write(wr, Kind::Stderr, b"podssh mux: the server refused the command\n").await;
                }
                Some(ChannelMsg::Close) | None => break,
                Some(_) => {}
            },
        }
    }
    let code = status.unwrap_or(EXIT_FAILURE);
    let _ = frame::write(wr, Kind::Exit, &code.to_be_bytes()).await;
}
