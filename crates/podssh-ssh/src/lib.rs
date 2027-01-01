//! podssh-ssh — the native SSH client behind `podssh ssh`.
//!
//! The SSH protocol itself is `russh` (aws-lc-rs backend; strict key exchange
//! and the post-quantum hybrid key exchange are in its default lists). What
//! this crate adds is what a constrained host needs around it:
//!
//! - a byte stream from the relay ([`relay_stream`]), or any stream the caller
//!   opened (a TCP connection, or a channel of a previous hop for `-J`);
//! - host-key checking against OpenSSH `known_hosts` files ([`known_hosts`],
//!   [`hostkey`]);
//! - the authentication chain, with prompts that work through the controlling
//!   terminal or `SSH_ASKPASS`, and refuse with a remedy when neither exists
//!   ([`auth`], [`prompt`]);
//! - the local terminal: raw mode, window size, `~` escapes ([`terminal`],
//!   [`escape`], [`session`]);
//! - exit codes that follow OpenSSH: the remote status, and 255 for podssh's
//!   own failures; a signal gives 128 + its number, where OpenSSH gives 255
//!   ([`mod@run`]);
//! - keys made and read in OpenSSH's formats, for hosts with no working
//!   `ssh-keygen` ([`keygen`]), and a host-key probe that never logs in
//!   ([`probe`]);
//! - a shell that the far end keeps after `~d`, joined again by a later
//!   login ([`keep`]).
//! - ZMODEM inside a terminal session, for a server that gives a shell and
//!   nothing else ([`zmodem`]).
//! - a run in two halves, for `podssh ssh --upgrade`: the login, then the
//!   request on its connection ([`upgrade`]).
//! - security keys (FIDO2 `sk-` keys): made, and signing in the device,
//!   after a probe of the way to it ([`sk`]).
//! - keys sealed to the machine: made in a TPM 2.0, and signing only while
//!   the measured boot state is the recorded one ([`tpm`]).
//! - the key that each host took last, signed in the first request of the
//!   next login ([`accepted`]).
//! - the server of `podssh serve`: russh's server over a stream it is
//!   given, its host key in a state file, and the authorized keys
//!   ([`server`]).

// The key that each host took last, kept across runs (T-664).
pub mod accepted;
mod agent_bind;
// Ed25519 signatures of plain bytes by the SSH agent, for a bearer (T-834).
pub mod agent_ed25519;
// The lists of ssh_config's keywords of a restriction (T-505).
mod agent_forward;
pub mod algorithms;
// The first names of each host's last KEXINIT, for a guess (T-752).
mod answer;
pub mod auth;
mod auth_end;
pub mod cert;
pub mod convert;
pub mod credential_store;
pub mod elevate;
pub mod escape;
pub mod escape_command;
mod escape_run;
pub mod exec;
pub mod kex_first;
// `--expect` and `--send` of a session with a pty (T-191).
pub mod expect;
pub mod forward;
// The far end's screen as frames, in place of each byte of its pty (T-303).
pub mod frames;
// A guest of a jump host as a target: `vsock://` and `podvm://` (T-1085).
pub mod guest;
pub mod handler;
// What a handshake saw, for its line when it does not finish (T-588).
pub mod handshake;
pub mod hostcert;
pub mod hostkey;
// The warning of a changed host key, worded by the road (T-1132).
mod hostkey_changed;
// The reach of each later hop of `-J` (T-462).
mod hop;
pub mod io;
pub mod keep;
// The offset of a kept shell's output that this client has (T-895).
pub mod keep_count;
pub mod keep_record;
pub mod key_file;
// A key, certificate or signature file, read within 1 MiB (T-966).
pub mod key_text;
pub mod keygen;
pub mod keys;
pub mod known_hosts;
pub mod local;
// `LocalCommand` after the login (T-191).
pub mod line;
pub mod local_command;
pub mod log;
// What a far host that lacks a tool has that could install it (T-481).
pub mod missing;
pub mod mux;
pub mod notice;
mod open_fetch;
pub mod open_serve;
pub mod open_wire;
pub mod options;
pub mod outcome;
// Each channel's window, held while a key waits (T-661).
pub mod pace;
pub mod persist;
// Local echo and its guesses for a far end with a high round trip (T-160).
pub mod predict;
// An algorithm policy and its verdict on a peer's KEXINIT (T-838).
pub mod policy;
// What the far server allows, for `podssh health --preflight` (T-482).
pub mod preflight;
pub mod probe;
pub mod prompt;
pub mod record;
// The server's own text of a refused channel (T-1111).
pub mod refusal;
pub mod relay_stream;
pub mod remember;
pub mod remote;
mod remote_join;
pub mod remote_spec;
// How long the reply to a request may take, by the road's own measure.
mod reply;
pub mod retry;
mod rsa_key;
pub use rsa_key::{seeded_login_key, throwaway_login_key};
pub mod run;
mod run_words;
// podssh's last messages, for the report of a failure (T-195).
pub mod said;
// The server of `podssh serve`, over a stream that it is given (T-107).
pub mod server;
pub mod session;
pub mod sftp;
pub mod signals;
pub mod sk;
pub mod socks;
pub mod sshsig;
pub mod sshsig_cert;
pub mod tally;
pub mod terminal;
// Keys sealed to the machine: a TPM 2.0 key gated by PCRs (T-839).
pub mod tpm;
// One reading of a channel that did not open after the login (T-464).
pub mod unopened;
pub mod upgrade;
// A stream to a guest's vsock, for serve's `--allow-vsock` (T-1085).
pub mod vsock;
// What a warm connection gives to those who share it: open sessions first.
pub mod warm;
pub mod x11;
pub mod zmodem;

/// A connection to one hop, logged in.
pub type Connection = russh::client::Handle<handler::Client>;

pub use local::LocalForward;
pub use log::Log;
pub use options::{
    Agent, Elevate, Hop, LogLevel, Method, Options, RemoteForward, RemoteListen, RemoteTarget, Request, RequestTty,
    StdioTarget, StrictHostKeyChecking,
};
pub use relay_stream::{RelayEnd, RelayStatus};
pub use run::{run, EXIT_FAILURE};
// The russh that podssh links, for the agent of `podssh agent` (T-034).
pub use russh;
