//! The `sftp` subsystem of `podssh serve` (T-112): SFTP version 3 as
//! OpenSSH's `sftp-server` speaks it, in the process, so that a cage with
//! no `sftp-server`, `scp` or `rsync` still moves files with OpenSSH's
//! `sftp`, `scp` (SFTP is its mode since OpenSSH 9.0) and `podssh cp`.
//!
//! The files are reached as the user that runs serve, with no chroot (a
//! cage has none): what that user may read and write, a client may. A
//! relative path starts at `HOME`, as `sftp-server` starts there.
//!
//! **Each wait has a limit.** Each file-system call runs on one of the
//! session's own threads ([`THREADS`]) within [`CALL_LIMIT`]; past it the
//! reply is a failure with the reason, the handle that it used is closed,
//! and the session goes on (a FIFO with no writer, or a dead mount, must not
//! stop it). At most [`MAX_HANDLES`] handles are open, a read is
//! [`MAX_READ`] at most, a request is [`MAX_PACKET`] at most, and
//! [`MAX_QUEUE`] reads and writes with [`QUEUE_BYTES`] of data at most are in
//! flight: the memory of a session is bounded, about 9 MiB with the
//! channel's pipe ([`PIPE`]).
//!
//! **The wire is russh-sftp's** (its packets and their codec, the crate of
//! podssh's own client, T-133); the loop is this module's (`queue`), as the
//! crate's own server loop goes on after a read that failed and never closes
//! the channel. Reads and writes are answered side by side, as their calls
//! end, so that a client's requests in flight keep the disk and the path
//! busy (T-1083); each other request alone, in its order (`queue` says why).

mod answer;
mod frames;
mod fs;
mod queue;
mod worker;

#[cfg(test)]
mod tests;

pub use fs::NAMES_PER_READ;
pub use queue::serve;
pub use worker::{MAX_STUCK, THREADS};

use std::collections::HashMap;
use std::time::Duration;

use bytes::Bytes;
use russh_sftp::protocol::{Packet, Version};
use tokio::io::AsyncWriteExt;

use super::channel::Open;
use super::{env, Settings};
use crate::sftp::sums::{SHA256, SHA256_BLOCKS};

/// The limit of each file-system call.
pub const CALL_LIMIT: Duration = Duration::from_secs(20);
/// The most handles open at once in a session.
pub const MAX_HANDLES: usize = 256;
/// The longest request, as `sftp-server`'s `SFTP_MAX_MSG_LENGTH`.
pub const MAX_PACKET: u32 = 256 * 1024;
/// The longest read, and the longest write that `limits@openssh.com` names:
/// a reply of it stays within [`MAX_PACKET`].
pub const MAX_READ: u32 = MAX_PACKET - 1024;
/// The reads and writes in flight at once in a session, as OpenSSH's sftp
/// sends 64: a full queue reads no more requests, and the client waits.
pub const MAX_QUEUE: usize = 64;
/// The data of the reads and writes in flight at most: 32 of the longest,
/// or each of [`MAX_QUEUE`] at OpenSSH's 32 KiB. One call is let in alone
/// whatever its size, so none waits for ever.
pub const QUEUE_BYTES: u64 = 8 << 20;
/// The bytes from the channel that wait for the server at most.
pub const PIPE: usize = 1 << 20;

/// A rename over an existing name, as rename(2) does (T-134 needs it).
pub const POSIX_RENAME: &str = "posix-rename@openssh.com";
/// A file's data to the disk before its rename (T-134).
pub const FSYNC: &str = "fsync@openssh.com";
/// The limits above, so that a client sends reads and writes of their size.
pub const LIMITS: &str = "limits@openssh.com";
/// The extensions of the version reply, with their versions; podssh's own
/// digests (T-150) are for podssh's client, and other clients pass them by.
pub const EXTENSIONS: &[(&str, &str)] =
    &[(POSIX_RENAME, "1"), (FSYNC, "1"), (LIMITS, "1"), (SHA256, "1"), (SHA256_BLOCKS, "1")];

const SSH_FXP_INIT: u8 = 1;
const SSH_FXP_EXTENDED: u8 = 200;

/// Serve SFTP on the session channel `open`: its data becomes the server's
/// input, and the replies its data, until the client's EOF or close. `Err`
/// is the line for the client when it cannot start.
pub(in crate::server) fn start(open: &mut Open, settings: &Settings) -> Result<(), String> {
    let Some(write) = open.write.take() else {
        return Err("a program or a subsystem runs on this channel already".into());
    };
    let (to_server, from_client) = tokio::io::duplex(PIPE);
    open.give_input(Box::new(to_server));
    let home = env::workdir(&settings.base());
    let limit = settings.sftp_limit.unwrap_or(CALL_LIMIT);
    let mut closed = open.closed.clone();
    // The bytes each way and the status, for the audit log (T-116).
    let tally = open.tally.clone();
    tokio::spawn(async move {
        let ended = tokio::select! {
            ended = serve(from_client, tally.count(write.make_writer()), home, limit) => ended,
            // A client that closed the channel reads nothing more.
            () = super::child::turned(&mut closed) => return,
        };
        // The reason goes where sftp-server's own log line goes over sshd:
        // the channel's stderr.
        if let Err(why) = &ended {
            let line = format!("podssh serve: sftp: {why}\n");
            let _ = write.make_writer_ext(Some(1)).write_all(line.as_bytes()).await;
        }
        // The status that sshd sends when sftp-server exits: a client that
        // has none says -1, and OpenSSH's scp then exits 1 after a copy.
        tally.exited(crate::server::audit::Exit::Status(u32::from(ended.is_err())));
        let _ = write.exit_status(u32::from(ended.is_err())).await;
        let _ = write.eof().await;
        let _ = write.close().await;
    });
    Ok(())
}

/// A packet with its length.
fn encode(packet: Packet) -> Result<Bytes, String> {
    Bytes::try_from(packet).map_err(|e| format!("a reply did not encode: {}", podssh_ws::text::said(&e)))
}

/// The version reply: version 3, whatever the client asked, as
/// `sftp-server` answers, with the extensions served.
fn version() -> Packet {
    let extensions: HashMap<String, String> =
        EXTENSIONS.iter().map(|(name, v)| (name.to_string(), v.to_string())).collect();
    Packet::Version(Version { version: 3, extensions })
}

/// Whether `kind` is a request that a client may send.
fn is_request(kind: u8) -> bool {
    kind == SSH_FXP_INIT || (3..=20).contains(&kind) || kind == SSH_FXP_EXTENDED
}
