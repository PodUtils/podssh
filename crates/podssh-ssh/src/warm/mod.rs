//! A warm connection offered to other programs of this user (#459): a small
//! SSH server on the local stream of a mux, so that stock `ssh`, `scp`,
//! `sftp`, `rsync`, `git` and editors use a connection that is open already,
//! with a terminal. OpenSSH does a whole SSH login with it, on this machine,
//! which costs no round trip to the far end.
//!
//! - [`upstream`]: what the server asks of the warm connection.
//! - [`endpoint`]: the server, on any stream.
//! - [`over`]: an upstream on one connection of russh's client, and the
//!   forwards of `-R` that any upstream keeps.
//! - [`connect`]: the copy of stdin and stdout to the local stream, for
//!   `ProxyCommand`.
//! - [`host_block`]: the lines of `~/.ssh/config` that lead stock OpenSSH here.

pub mod connect;
pub mod endpoint;
pub mod host_block;
pub mod over;
mod session;
pub mod upstream;
