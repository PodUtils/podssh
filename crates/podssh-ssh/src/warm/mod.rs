//! What a warm connection gives to those who share it.
//!
//! - [`sessions`]: its session channels, some of them open before anybody
//!   asks.
//! - [`upstream`]: the one shape in which a mux hands sessions, forwards and
//!   streams to its clients.
//! - [`listeners`]: the listeners on the far side; [`helper`] carries them
//!   where its sshd forbids them.
//! - [`endpoint`]: a small SSH server on the local stream of a mux (#459), so
//!   that stock `ssh`, `scp`, `sftp`, `rsync`, `git` and editors use the
//!   connection, with a terminal. OpenSSH does a whole SSH login with it, on
//!   this machine, which costs no round trip to the far end.
//! - [`over`]: an upstream on one connection of russh's client, and the
//!   listeners of `-R` that it keeps.
//! - [`connect`]: the copy of stdin and stdout to the local stream, for
//!   `ProxyCommand`.
//! - [`hang_up`]: the end of a command whose client went.
//! - [`host_block`]: the lines of `~/.ssh/config` that lead stock OpenSSH here.

pub mod bounded;
pub mod connect;
pub mod endpoint;
pub mod hang_up;
pub mod helper;
pub mod host_block;
pub mod listeners;
pub mod over;
mod russh_open;
mod session;
pub mod sessions;
pub mod upstream;
