//! The end of a command whose client went. An sshd ends a command with no pty
//! only when it writes to a channel that is gone: one that is silent runs on
//! for nobody. So the command is told first, as a shell tells its jobs when
//! its terminal goes: HUP, then TERM where the channel did not close, both to
//! the process group of the command, then the close. A server that takes no
//! `signal` request (one before OpenSSH 7.9, or a forced command) gets the
//! close alone. A pty needs none of this: its hangup is the server's.

use std::future::Future;
use std::time::Duration;

use russh::client::Msg;
use russh::{ChannelMsg, ChannelReadHalf, ChannelWriteHalf, Sig};

/// How long each signal has to end the command.
pub const STEP: Duration = Duration::from_secs(1);

/// What runs on a channel that is given up.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Runs {
    /// Nothing was asked for yet, or what ran has ended.
    #[default]
    Nothing,
    /// A command with no pty.
    Command,
    /// A command or a shell on a pty.
    Terminal,
}

/// End what runs on the channel, until the server closed it or the close is on
/// its way. What still comes is thrown away, and gives the server no window
/// back. Once the close came from this side, russh takes the channel for gone
/// and hands on no close of the server's: there is nothing to wait for. True
/// where the server said that the command ended.
pub async fn hang_up(writer: &ChannelWriteHalf<Msg>, reader: &mut ChannelReadHalf, runs: Runs) -> bool {
    let mut over = false;
    if runs == Runs::Command && closed_beside(reader, &mut over, signals(writer)).await {
        return over;
    }
    let close = async {
        let _ = writer.close().await;
    };
    closed_beside(reader, &mut over, close).await;
    over
}

/// The signals of a command whose client went, and the time that each has. For
/// a caller whose reads go on elsewhere, and end this once the channel closed.
pub(crate) async fn signals(writer: &ChannelWriteHalf<Msg>) {
    for signal in [Sig::HUP, Sig::TERM] {
        let _ = writer.signal(signal).await;
        tokio::time::sleep(STEP).await;
    }
}

/// `work` while the channel's messages are taken: whether the channel ended
/// before it was done. `over`: by a word of the server, not by the loss of the
/// connection.
async fn closed_beside(reader: &mut ChannelReadHalf, over: &mut bool, work: impl Future<Output = ()>) -> bool {
    tokio::pin!(work);
    loop {
        tokio::select! {
            () = &mut work => return false,
            message = reader.wait() => match message {
                None => return true,
                Some(ChannelMsg::Close) => {
                    *over = true;
                    return true;
                }
                Some(ChannelMsg::ExitStatus { .. } | ChannelMsg::ExitSignal { .. }) => *over = true,
                Some(_) => {}
            }
        }
    }
}
