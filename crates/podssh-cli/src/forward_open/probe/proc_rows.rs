//! The rows of the far host's `/proc/net/tcp` and `tcp6` (T-1241): where this binary is built for
//! Linux they are read by `pod_hostprobe::net::listen`, the one parser of PodUtils/podcrates; the
//! crate is empty on another target, so the older reader stays there and reads the same rows.

use super::Socket;
use std::net::IpAddr;

/// Whether a line is a row in the state LISTEN: the header's first word is `sl`, a row's is `N:`,
/// and another state, or a row too short to have one, is no listener. The rows that pass and do
/// not parse are the ones counted, so a line of no table is never a count.
fn is_listen_row(line: &str) -> bool {
    let mut fields = line.split_whitespace();
    fields.next().is_some_and(|f| f.ends_with(':')) && fields.nth(2) == Some("0A")
}

/// The listeners of one section's text; the rows that look like listeners and do not parse are
/// added to `skipped`.
#[cfg(target_os = "linux")]
pub(super) fn sockets(text: &str, v6: bool, skipped: &mut usize) -> Vec<Socket> {
    use pod_hostprobe::net::listen::{parse_with, Family, Order};
    let kept: String = text.lines().filter(|l| is_listen_row(l)).flat_map(|l| [l, "\n"]).collect();
    let family = if v6 { Family::V6 } else { Family::V4 };
    // Little-endian always: the far host's CPU is not this one's, and a big-endian far host is not read.
    let parsed = parse_with(kept.as_bytes(), family, super::ROWS, Order::Little);
    *skipped += parsed.bad;
    parsed
        .rows
        .into_iter()
        .map(|r| Socket { addr: r.addr, port: r.port, inode: Some(r.inode), process: None })
        .collect()
}

#[cfg(not(target_os = "linux"))]
pub(super) fn sockets(text: &str, v6: bool, skipped: &mut usize) -> Vec<Socket> {
    let mut out = Vec::new();
    for line in text.lines().filter(|l| is_listen_row(l)) {
        let fields: Vec<&str> = line.split_whitespace().collect();
        let parsed = (|| {
            let (addr, port) = address(fields.get(1)?, v6)?;
            let inode = fields.get(9)?.parse::<u64>().ok()?;
            Some(Socket { addr, port, inode: Some(inode), process: None })
        })();
        match parsed {
            Some(socket) => out.push(socket),
            None => *skipped += 1,
        }
    }
    out
}

/// The address and port of `HEXADDR:HEXPORT`: the words of the address are the kernel's native u32
/// of the network bytes, which a little-endian host prints reversed.
#[cfg(not(target_os = "linux"))]
fn address(field: &str, v6: bool) -> Option<(IpAddr, u16)> {
    let (addr, port) = field.split_once(':')?;
    if port.len() != 4 {
        return None;
    }
    let port = u16::from_str_radix(port, 16).ok()?;
    let words = if v6 { 4 } else { 1 };
    if addr.len() != 8 * words || !addr.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let mut bytes = Vec::with_capacity(16);
    for at in 0..words {
        let word = u32::from_str_radix(&addr[8 * at..8 * at + 8], 16).ok()?;
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    let ip = if v6 {
        IpAddr::V6(<[u8; 16]>::try_from(bytes).ok()?.into())
    } else {
        IpAddr::V4(<[u8; 4]>::try_from(bytes).ok()?.into())
    };
    Some((ip, port))
}
