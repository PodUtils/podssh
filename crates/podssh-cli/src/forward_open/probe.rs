//! The TCP ports that a host's processes listen on (T-1168): the script that
//! reads them and the parser of what it printed. The script probes before it
//! reads, and never assumes: `/proc/net/tcp` and `/proc/net/tcp6` where
//! they are readable (Linux), `ss` where `PATH` has it, and `netstat` only
//! where neither of the others is there: `netstat -ltn` (Linux's net-tools),
//! and BSD's `netstat -an -p tcp` where `uname` says Darwin or a BSD, or
//! where `-ltn` gave no LISTEN row (T-1229). The process of a socket is the one
//! whose `/proc/PID/fd` this user can read, so another user's sockets are
//! listed with no name. The parser takes bytes that a hostile or broken host
//! may write: a row that does not parse is counted and left out, a name is
//! made safe for a terminal, and the list has a bound.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

/// The first word of each line of the script's own: no row of `/proc` or of
/// `ss` starts with it.
pub const MARK: &str = "podssh-forward";

/// The most rows of each source that are read, here and on the host.
const ROWS: usize = 5000;
/// The most file descriptors of the host that are read for the names.
const FDS: usize = 50_000;
/// The most ports that are listed.
pub const MAX_PORTS: usize = 1024;
/// The longest process name that is shown.
const NAME_MAX: usize = 32;

/// The script, one line with no `'`, for the `sh -c '...'` of [`command`]. A
/// line `MARK SOURCE` begins each source, and `MARK done` ends the script, so
/// that an output that was cut is known.
pub fn script() -> String {
    format!(
        "m={MARK}; \
         if [ -r /proc/net/tcp ]; then \
         echo \"$m proc\"; head -n {ROWS} /proc/net/tcp 2>/dev/null; \
         echo \"$m proc6\"; head -n {ROWS} /proc/net/tcp6 2>/dev/null; \
         echo \"$m fds\"; ls -l /proc/[0-9]*/fd /proc/self/fd 2>/dev/null | head -n {FDS}; \
         echo \"$m comm\"; for c in /proc/[0-9]*/comm; do read -r n 2>/dev/null <\"$c\" || continue; \
         p=${{c#/proc/}}; echo \"${{p%/comm}} $n\"; done 2>/dev/null | head -n {FDS}; fi; \
         if command -v ss >/dev/null 2>&1; then echo \"$m ss\"; ss -ltnp 2>/dev/null | head -n {ROWS}; \
         elif [ ! -r /proc/net/tcp ] && command -v netstat >/dev/null 2>&1; then b=; \
         case $(uname -s 2>/dev/null) in Darwin|*BSD|DragonFly) b=1;; \
         *) echo \"$m netstat\"; t=$(netstat -ltn 2>/dev/null | head -n {ROWS}); printf \"%s\\n\" \"$t\"; \
         case $t in *LISTEN*) ;; *) b=1;; esac;; esac; \
         if [ -n \"$b\" ]; then echo \"$m bsd\"; netstat -an -p tcp 2>/dev/null | head -n {ROWS}; fi; fi; \
         echo \"$m done\""
    )
}

/// The command for the login shell: `sh -c 'SCRIPT'`, so that a login shell
/// that is not POSIX (csh, fish) only starts `sh`.
pub fn command() -> String {
    let script = script();
    debug_assert!(!script.contains('\''), "the script goes inside single quotes");
    format!("sh -c '{script}'")
}

/// Where a list came from, for the line that says what was read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Source {
    Proc,
    Ss,
    Netstat,
    /// BSD's `netstat -an -p tcp` (macOS, FreeBSD, OpenBSD).
    NetstatBsd,
}

impl Source {
    pub fn name(self) -> &'static str {
        match self {
            Source::Proc => "/proc/net/tcp",
            Source::Ss => "ss",
            Source::Netstat => "netstat -ltn",
            Source::NetstatBsd => "netstat -an -p tcp",
        }
    }
}

/// One listening socket, as a source gave it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Socket {
    addr: IpAddr,
    port: u16,
    inode: Option<u64>,
    process: Option<String>,
}

/// One port of the list: what the user picks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub port: u16,
    /// The host that the forward names on the far side: 127.0.0.1, or ::1
    /// where only IPv6 listens there, or the one address that the socket is
    /// bound to.
    pub target: String,
    /// The addresses it listens on, as shown: `*` for each address.
    pub bind: String,
    /// `name (pid)` where this user could read the process.
    pub process: Option<String>,
}

/// What the script printed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Found {
    pub entries: Vec<Entry>,
    /// The sources that gave rows or an answer, in order.
    pub sources: Vec<Source>,
    /// Rows that looked like sockets and did not parse.
    pub skipped: usize,
    /// The lines that are not blank that the sources of sockets printed,
    /// their headers among them: none is a source that said nothing.
    pub lines: usize,
    /// Whether the script reached its end.
    pub whole: bool,
    /// Ports left out for the bound of [`MAX_PORTS`].
    pub cut: usize,
}

/// A name that is safe for a terminal and for a line of a table.
fn safe(text: &str) -> String {
    text.chars()
        .take(NAME_MAX)
        .map(|c| if c.is_ascii_alphanumeric() || "._+@:/-".contains(c) { c } else { '?' })
        .collect()
}

/// The address and port of `/proc/net/tcp`'s `HEXADDR:HEXPORT`. The words of
/// the address are the kernel's native u32 of the network bytes, which a
/// little-endian host prints reversed; the other order is not read.
fn proc_address(field: &str, v6: bool) -> Option<(IpAddr, u16)> {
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
        let array: [u8; 16] = bytes.try_into().ok()?;
        IpAddr::V6(Ipv6Addr::from(array))
    } else {
        let array: [u8; 4] = bytes.try_into().ok()?;
        IpAddr::V4(Ipv4Addr::from(array))
    };
    Some((ip, port))
}

/// A row of `/proc/net/tcp` or `tcp6` in the state LISTEN: `None` for a row
/// of another state, `Some(Err)` for one that does not parse.
fn proc_row(line: &str, v6: bool) -> Option<Result<Socket, ()>> {
    let fields: Vec<&str> = line.split_whitespace().collect();
    // The header's first word is `sl`; a row's is `N:`.
    if !fields.first().is_some_and(|f| f.ends_with(':')) {
        return None;
    }
    // Another state, or a row too short to have one, is no listener.
    if fields.get(3) != Some(&"0A") {
        return None;
    }
    let parsed = (|| {
        let (addr, port) = proc_address(fields.get(1)?, v6)?;
        let inode = fields.get(9)?.parse::<u64>().ok()?;
        Some(Socket { addr, port, inode: Some(inode), process: None })
    })();
    Some(parsed.ok_or(()))
}

/// `ADDR:PORT` as `ss` and `netstat` write it: `[::]:22`, `*:80`,
/// `127.0.0.1:8080`, `fe80::1%eth0:53`.
fn host_port(field: &str) -> Option<(IpAddr, u16)> {
    let (host, port) = field.rsplit_once(':')?;
    let port = port.parse::<u16>().ok()?;
    let host = host.trim_start_matches('[').trim_end_matches(']');
    let host = host.split('%').next().unwrap_or(host);
    let ip = if host == "*" { IpAddr::V4(Ipv4Addr::UNSPECIFIED) } else { host.parse().ok()? };
    Some((ip, port))
}

/// `ADDR.PORT` as BSD's `netstat` writes it: `127.0.0.1.8080`, `*.22`,
/// `::1.631`, `fe80::1%lo0.631`; the port follows the last dot. `*` of a
/// `tcp6` row is IPv6's any address, of `tcp4` and `tcp46` IPv4's, which
/// takes a connection to 127.0.0.1.
fn bsd_host_port(field: &str, v6: bool) -> Option<(IpAddr, u16)> {
    let (host, port) = field.rsplit_once('.')?;
    let port = port.parse::<u16>().ok()?;
    let host = host.split('%').next().unwrap_or(host);
    let ip = match host {
        "*" if v6 => IpAddr::V6(Ipv6Addr::UNSPECIFIED),
        "*" => IpAddr::V4(Ipv4Addr::UNSPECIFIED),
        _ => host.parse().ok()?,
    };
    Some((ip, port))
}

/// A row of BSD's `netstat -an -p tcp`: `tcp4 0 0 127.0.0.1.8080 *.* LISTEN`.
/// A row in the form of Linux (`0.0.0.0:22`) is read too, for a `netstat`
/// that took the BSD flags and wrote its own form.
fn bsd_row(line: &str) -> Option<Result<Socket, ()>> {
    let fields: Vec<&str> = line.split_whitespace().collect();
    let proto = fields.first()?;
    if !proto.starts_with("tcp") || fields.get(5) != Some(&"LISTEN") {
        return None;
    }
    let local = fields.get(3)?;
    let parsed = bsd_host_port(local, *proto == "tcp6").or_else(|| host_port(local));
    Some(parsed.map(|(addr, port)| Socket { addr, port, inode: None, process: None }).ok_or(()))
}

/// The name and pid in `users:(("node",pid=123,fd=19))`.
fn ss_process(line: &str) -> Option<String> {
    let at = line.find("users:((\"")?;
    let rest = &line[at + "users:((\"".len()..];
    let (name, rest) = rest.split_once('"')?;
    let pid = rest.split("pid=").nth(1)?.split(|c: char| !c.is_ascii_digit()).next()?;
    (!pid.is_empty()).then(|| format!("{} ({pid})", safe(name)))
}

/// A row of `ss -ltnp` or `netstat -ltn`; `None` for a header or another
/// state, `Some(Err)` for a row of LISTEN that does not parse.
fn text_row(line: &str, ss: bool) -> Option<Result<Socket, ()>> {
    let fields: Vec<&str> = line.split_whitespace().collect();
    let local = if ss {
        if fields.first() != Some(&"LISTEN") {
            return None;
        }
        fields.get(3)
    } else {
        if !fields.first().is_some_and(|f| f.starts_with("tcp")) || fields.get(5) != Some(&"LISTEN") {
            return None;
        }
        fields.get(3)
    };
    let parsed = local.and_then(|l| host_port(l)).map(|(addr, port)| Socket {
        addr,
        port,
        inode: None,
        process: if ss { ss_process(line) } else { None },
    });
    Some(parsed.ok_or(()))
}

/// Read what [`script`] printed; stderr is not read, as it only carries what
/// the tools said of themselves.
pub fn parse(stdout: &[u8]) -> Found {
    let text = String::from_utf8_lossy(stdout);
    let mut found = Found::default();
    let mut section = "";
    let mut sockets: Vec<Socket> = Vec::new();
    let mut by_inode: HashMap<u64, u32> = HashMap::new();
    let mut names: HashMap<u32, String> = HashMap::new();
    let mut pid = None;
    let prefix = format!("{MARK} ");
    for line in text.lines() {
        if let Some(word) = line.strip_prefix(&prefix) {
            section = match word.trim() {
                w @ ("proc" | "proc6" | "fds" | "comm" | "ss" | "netstat" | "bsd") => w,
                "done" => {
                    found.whole = true;
                    ""
                }
                _ => "",
            };
            match section {
                "proc" => found.sources.push(Source::Proc),
                "ss" => found.sources.push(Source::Ss),
                "netstat" => found.sources.push(Source::Netstat),
                "bsd" => found.sources.push(Source::NetstatBsd),
                _ => {}
            }
            continue;
        }
        if matches!(section, "proc" | "proc6" | "ss" | "netstat" | "bsd") && !line.trim().is_empty() {
            found.lines += 1;
        }
        let row = match section {
            "proc" | "proc6" => proc_row(line, section == "proc6"),
            "ss" | "netstat" => text_row(line, section == "ss"),
            "bsd" => bsd_row(line),
            "fds" => {
                if let Some(head) = line.strip_prefix("/proc/").and_then(|l| l.strip_suffix("/fd:")) {
                    pid = head.parse::<u32>().ok();
                } else if let (Some(pid), Some((_, rest))) = (pid, line.rsplit_once("socket:[")) {
                    if let Ok(inode) = rest.trim_end_matches(']').parse::<u64>() {
                        by_inode.entry(inode).or_insert(pid);
                    }
                }
                None
            }
            "comm" => {
                if let Some((p, name)) = line.split_once(' ') {
                    if let Ok(p) = p.parse::<u32>() {
                        names.entry(p).or_insert_with(|| safe(name));
                    }
                }
                None
            }
            _ => None,
        };
        match row {
            Some(Ok(socket)) => sockets.push(socket),
            Some(Err(())) => found.skipped += 1,
            None => {}
        }
    }
    for socket in &mut sockets {
        let Some(pid) = socket.inode.and_then(|i| by_inode.get(&i)) else { continue };
        let name = names.get(pid).map_or("?", String::as_str);
        socket.process = Some(format!("{name} ({pid})"));
    }
    found.entries = entries(sockets, &mut found.cut);
    found
}

/// Why an empty list says nothing of the host's listeners, or `None` where
/// a source was read and its rows parsed, so that none listens is true.
pub fn unread(found: &Found) -> Option<String> {
    if !found.entries.is_empty() {
        return None;
    }
    if found.sources.is_empty() {
        return Some("/proc/net/tcp is not readable, and neither ss nor netstat is on the PATH of a command".into());
    }
    let names = found.sources.iter().map(|s| s.name()).collect::<Vec<_>>().join(" and ");
    if found.lines == 0 {
        Some(format!("{names} printed no line"))
    } else if found.skipped > 0 {
        Some(format!("{} rows of {names} in the state LISTEN did not parse", found.skipped))
    } else {
        None
    }
}

/// Whether a socket of this address takes a connection to loopback.
fn is_any(addr: &IpAddr) -> bool {
    addr.is_unspecified()
}

/// The sockets by port, each port once, in the order of the ports.
fn entries(sockets: Vec<Socket>, cut: &mut usize) -> Vec<Entry> {
    let mut by_port: BTreeMap<u16, Vec<Socket>> = BTreeMap::new();
    for socket in sockets {
        by_port.entry(socket.port).or_default().push(socket);
    }
    let mut out = Vec::new();
    for (port, group) in by_port {
        if out.len() >= MAX_PORTS {
            *cut += 1;
            continue;
        }
        let ok = |f: &dyn Fn(&IpAddr) -> bool| group.iter().any(|s| f(&s.addr));
        let target = if ok(&|a| matches!(a, IpAddr::V4(v) if v.is_unspecified() || v.is_loopback())) {
            "127.0.0.1".to_string()
        } else if ok(&|a| matches!(a, IpAddr::V6(v) if v.is_unspecified() || v.is_loopback())) {
            "::1".to_string()
        } else {
            group[0].addr.to_string()
        };
        let bind: BTreeSet<String> =
            group.iter().map(|s| if is_any(&s.addr) { "*".to_string() } else { s.addr.to_string() }).collect();
        let process = group.iter().find_map(|s| s.process.clone());
        out.push(Entry { port, target, bind: bind.into_iter().collect::<Vec<_>>().join(","), process });
    }
    out
}

/// The line of one entry for the table: the port, where it listens, and the process.
pub fn line(entry: &Entry, width: usize) -> String {
    let process = entry.process.as_deref().unwrap_or("-");
    format!("{:>5}  {:<width$}  {process}", entry.port, entry.bind)
}

/// The width of the bind column.
pub fn width(entries: &[Entry]) -> usize {
    entries.iter().map(|e| e.bind.len()).max().unwrap_or(0)
}

/// The entry that an answer names: a listed port, else a row number from 1.
/// `Ok(None)` is an answer that picks nothing (empty, `q`).
pub fn choose(answer: &str, entries: &[Entry]) -> Result<Option<usize>, String> {
    let word = answer.trim();
    if word.is_empty() || word.eq_ignore_ascii_case("q") {
        return Ok(None);
    }
    let Ok(n) = word.parse::<u32>() else {
        return Err(format!("{}: give a port of the list or its row number", podssh_ws::text::one_line(word)));
    };
    if let Some(at) = entries.iter().position(|e| u32::from(e.port) == n) {
        return Ok(Some(at));
    }
    match usize::try_from(n) {
        Ok(row) if row >= 1 && row <= entries.len() => Ok(Some(row - 1)),
        _ => Err(format!("{n} is no port of the list and no row of it")),
    }
}

#[cfg(test)]
#[path = "probe_tests.rs"]
mod tests;
