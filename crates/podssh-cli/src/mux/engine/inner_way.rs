//! The way to the server's own address from the server itself: the address as
//! a session tells it, and the command that carries bytes to it where the
//! server forwards nothing.

use std::net::IpAddr;

use crate::cp::byexec;

/// What the session that copies bytes runs: the host, the port, the host as
/// socat writes it, and the program of python.
const COPY: &str = "if command -v socat >/dev/null 2>&1; then exec socat - \"TCP:$3:$2\"; fi; \
                    if command -v python3 >/dev/null 2>&1; then exec python3 -c \"$4\" \"$1\" \"$2\"; fi; \
                    if command -v nc >/dev/null 2>&1; then exec nc \"$1\" \"$2\"; fi; \
                    exec bash -c \"exec 3<>/dev/tcp/$1/$2; cat <&3 & exec cat >&3\"";
/// In one line, as a login shell may take no line break in a word.
const PYTHON: &str = r#"exec("import socket,sys,os,threading\ns=socket.create_connection((sys.argv[1],int(sys.argv[2])))\ndef up():\n while 1:\n  d=os.read(0,65536)\n  if not d: break\n  s.sendall(d)\n s.shutdown(1)\nthreading.Thread(target=up,daemon=True).start()\nwhile 1:\n d=s.recv(65536)\n if not d: break\n sys.stdout.buffer.write(d)\n sys.stdout.buffer.flush()\n")"#;

/// The third and fourth word of `$SSH_CONNECTION`, in the last line that has
/// them: a login script may print more.
pub(super) fn server_address(said: &str) -> Option<(IpAddr, u16)> {
    said.lines().rev().find_map(|line| {
        let words: Vec<&str> = line.split_whitespace().collect();
        let [_, _, ip, port] = words[..] else { return None };
        Some((ip.split('%').next()?.parse().ok()?, port.parse().ok()?))
    })
}

pub(super) fn copy_command(ip: IpAddr, port: u16) -> Result<String, String> {
    let (host, port) = (ip.to_string(), port.to_string());
    let bracketed = if ip.is_ipv6() { format!("[{host}]") } else { host.clone() };
    byexec::command(COPY, &[&host, &port, &bracketed, PYTHON])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_address_is_read_from_the_last_line_that_has_one() {
        let ip = |text: &str| text.parse::<IpAddr>().unwrap();
        assert_eq!(server_address("10.0.0.9 5022 10.0.0.1 22\n"), Some((ip("10.0.0.1"), 22)));
        assert_eq!(
            server_address("Welcome to this host now\nfe80::2%eth0 50 fe80::1%eth0 2222\r\n"),
            Some((ip("fe80::1"), 2222))
        );
        for none in ["", "\n", "This account is closed", "10.0.0.9 5022 10.0.0.1", "a b c d"] {
            assert_eq!(server_address(none), None, "{none:?}");
        }
    }

    #[test]
    fn the_command_that_copies_has_no_line_break_and_names_both_forms() {
        let command = copy_command("::1".parse().unwrap(), 2222).unwrap();
        assert!(!command.contains('\n') && command.contains("'::1' '2222' '[::1]'"), "{command}");
    }
}
