//! The flag row of the consent for a program of a file (#462), the same on each
//! command that connects.

use super::{row, FlagKind, FlagRow};

#[rustfmt::skip]
pub const ALLOW: FlagRow = row(None, "allow-proxy-command", None, FlagKind::Supported,
    "show the program that ProxyCommand or KnownHostsCommand of ssh_config starts for the host, and allow these exact words for it, now and later", None);
