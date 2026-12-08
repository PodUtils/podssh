//! `podssh-ts`: podssh's tailnet adapter over the vendored `tailscale` fork.
//!
//! The engine boundary: `TsConfig` in, `TsNode` out. Selection, CLI and ops
//! live in `podssh-cli`; this crate never learns SSH and the transport never
//! learns tailscale.

pub mod chain;
pub mod classify;
pub mod config;
pub mod control;
pub mod echo;
pub mod keys;
pub mod node;
pub mod pipe;
pub mod secret;
pub mod status;
pub mod trace;
pub mod wait;
