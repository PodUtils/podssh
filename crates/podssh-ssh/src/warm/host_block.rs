//! The lines of `~/.ssh/config` that lead stock OpenSSH to a mux, and the
//! line of the known_hosts file that they name.
//!
//! `ssh` takes the first value that it reads for an option, so the block
//! stands before any `Host *`, and sets each option whose other value would
//! cost time or break the login: a key or an agent is not looked for, as the
//! local stream admits this user alone.
//!
//! `ProxyCommand` is the rest of its line, with `%` tokens, and goes to the
//! user's shell (on Windows, to `CreateProcess`); each other value is split
//! into words with double quotes. So a path is quoted by two rules.
//!
//! Windows has two of them that read one block: its own `ssh.exe`, and that of
//! Git, which `git` takes and which gives the line to a `sh`. A path stands
//! there with `/`, in double quotes where it needs any, and without the prefix
//! `\\?\` of a resolved path: both take that.

use russh::keys::PublicKey;

/// The system whose `ssh` reads the block.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum System {
    Unix,
    Windows,
}

impl System {
    pub const HERE: System = if cfg!(windows) { System::Windows } else { System::Unix };
}

/// What the block names.
#[derive(Debug, Clone)]
pub struct Block<'a> {
    /// The name that the user gives to `ssh`, with no pattern in it.
    pub host: &'a str,
    /// The program and its words, which copy to the local stream.
    pub connect: &'a [&'a str],
    /// The name that the endpoint's key has in `known_hosts`.
    pub alias: &'a str,
    /// The file with [`known_hosts_line`] in it.
    pub known_hosts: &'a str,
}

/// The block for the `ssh` of `system`; `Err` for a name or a path that its
/// configuration cannot hold.
pub fn host_block(block: &Block, system: System) -> Result<String, String> {
    for (what, name) in [("machine's name", block.host), ("alias", block.alias)] {
        let plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-');
        if name.is_empty() || name.starts_with('-') || !name.chars().all(plain) {
            return Err(format!("the {what} {name:?} cannot stand in ssh's configuration: use letters, digits, . _ -"));
        }
    }
    if block.connect.is_empty() {
        return Err("no program is given for ProxyCommand".into());
    }
    let mut command = Vec::new();
    for word in block.connect {
        command.push(command_word(word, system)?);
    }
    let known_hosts = value(block.known_hosts, system)?;
    // AES-GCM first: the endpoint takes the client's first cipher, and this
    // is the fastest one of each OpenSSH with a processor of today.
    Ok(format!(
        "Host {host}
    ProxyCommand {command}
    HostKeyAlias {alias}
    UserKnownHostsFile {known_hosts}
    StrictHostKeyChecking yes
    PreferredAuthentications none
    PubkeyAuthentication no
    IdentityFile none
    IdentityAgent none
    UpdateHostKeys no
    Ciphers aes128-gcm@openssh.com,aes256-gcm@openssh.com,chacha20-poly1305@openssh.com
    ControlPath none
    ServerAliveInterval 0
    ForwardAgent no
    ForwardX11 no
",
        host = block.host,
        command = command.join(" "),
        alias = block.alias,
    ))
}

/// The line of `known_hosts` that pins the endpoint's key.
pub fn known_hosts_line(alias: &str, key: &PublicKey) -> Result<String, String> {
    let text = key.to_openssh().map_err(|e| format!("the local host key has no text: {e}"))?;
    let words: Vec<&str> = text.split_whitespace().take(2).collect();
    Ok(format!("{alias} {}\n", words.join(" ")))
}

fn one_line(word: &str) -> Result<(), String> {
    match word.chars().any(char::is_control) {
        true => Err(format!("{word:?} holds a control character, which ssh's configuration cannot")),
        false => Ok(()),
    }
}

/// A word of `ProxyCommand`.
fn command_word(word: &str, system: System) -> Result<String, String> {
    one_line(word)?;
    let word = &match system {
        System::Unix => word.to_string(),
        System::Windows => windows_path(word),
    };
    // ssh puts its own words in the place of `%` tokens.
    let word = word.replace('%', "%%");
    let plain = |c: char| c.is_ascii_alphanumeric() || "/._-=:,+@%".contains(c);
    match system {
        System::Unix if !word.is_empty() && word.chars().all(plain) => Ok(word),
        System::Unix => Ok(format!("'{}'", word.replace('\'', r"'\''"))),
        System::Windows if word.contains('"') => {
            Err(format!("{word:?} holds a double quote, which no path of Windows can"))
        }
        System::Windows if !word.is_empty() && word.chars().all(plain) => Ok(word),
        // Git's ssh gives the line to a `sh`, which reads both in double
        // quotes too, and nothing hides them from it and from Windows' ssh.
        System::Windows if word.contains(['$', '`']) => {
            Err(format!("{word:?} holds $ or `, which the shell of Git's ssh would read: use a path with neither"))
        }
        System::Windows => {
            // A backslash before the closing quote would escape it.
            let ending = word.len() - word.trim_end_matches('\\').len();
            Ok(format!("\"{word}{}\"", "\\".repeat(ending)))
        }
    }
}

/// `word`, where it is an absolute path of Windows, with `/` and with no prefix
/// of a resolved path; another word stays (`DOMAIN\user@host`).
fn windows_path(word: &str) -> String {
    let long = |rest: &str| rest.strip_prefix(r"UNC\").map_or_else(|| rest.to_string(), |share| format!(r"\\{share}"));
    let path = word.strip_prefix(r"\\?\").map_or_else(|| word.to_string(), long);
    let drive = matches!(path.as_bytes(), [letter, b':', b'\\' | b'/', ..] if letter.is_ascii_alphabetic());
    if drive || path.starts_with(r"\\") {
        path.replace('\\', "/")
    } else {
        path
    }
}

/// A path as the value of an option that takes words.
fn value(path: &str, system: System) -> Result<String, String> {
    one_line(path)?;
    if path.contains("${") {
        return Err(format!("{path:?} holds ${{, which ssh reads as a variable"));
    }
    // Windows takes either slash, and ssh reads some backslashes as escapes.
    let path = match system {
        System::Unix => path.replace('\\', r"\\"),
        System::Windows => windows_path(path),
    };
    Ok(format!("\"{}\"", path.replace('"', "\\\"").replace('%', "%%")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line<'a>(block: &'a str, option: &str) -> &'a str {
        block.lines().find_map(|l| l.trim().strip_prefix(option)).expect("the option is there").trim()
    }

    #[test]
    fn each_path_is_quoted_as_the_ssh_of_its_system_reads_it() {
        // (system, program, known_hosts, ProxyCommand's program, the file)
        let cases = [
            (System::Unix, "/usr/bin/podssh", "/home/a/kh", "/usr/bin/podssh", r#""/home/a/kh""#),
            (System::Unix, "/opt/my apps/podssh", "/home/a b/kh", "'/opt/my apps/podssh'", r#""/home/a b/kh""#),
            (System::Unix, "/o'b/100%/p", "/q\"x/100%", r"'/o'\''b/100%%/p'", r#""/q\"x/100%%""#),
            (
                System::Windows,
                r"C:\Program Files\podssh.exe",
                r"C:\Users\A B\mux\known_hosts",
                r#""C:/Program Files/podssh.exe""#,
                r#""C:/Users/A B/mux/known_hosts""#,
            ),
            (System::Windows, r"C:\p\podssh.exe", r"C:\k", "C:/p/podssh.exe", r#""C:/k""#),
            (System::Windows, r"C:\a & b\p.exe", r"C:\k", r#""C:/a & b/p.exe""#, r#""C:/k""#),
            (System::Windows, r"\\?\C:\p\podssh.exe", r"\\?\C:\k", "C:/p/podssh.exe", r#""C:/k""#),
            (System::Windows, r"\\?\UNC\pc\s\podssh.exe", r"\\pc\s\k", "//pc/s/podssh.exe", r#""//pc/s/k""#),
        ];
        for (system, program, known_hosts, command, file) in cases {
            let connect = [program, "mux", "connect", "box1"];
            let block = Block { host: "box1", connect: &connect, alias: "podssh-mux", known_hosts };
            let text = host_block(&block, system).expect("a block");
            assert_eq!(line(&text, "ProxyCommand "), format!("{command} mux connect box1"), "{system:?}");
            assert_eq!(line(&text, "UserKnownHostsFile "), file, "{system:?}");
        }
    }

    #[test]
    fn what_the_configuration_cannot_hold_is_refused() {
        let good = Block { host: "box1", connect: &["podssh"], alias: "podssh-mux", known_hosts: "/k" };
        let bad = [
            Block { host: "box *", ..good.clone() },
            Block { host: "", ..good.clone() },
            Block { host: "-oX", ..good.clone() },
            // ssh takes the part before @ as the login name, so no block matches.
            Block { host: "me@box1", ..good.clone() },
            Block { host: "a\nHost *", ..good.clone() },
            Block { connect: &[], ..good.clone() },
            Block { connect: &["podssh\nHost *"], ..good.clone() },
            Block { known_hosts: "/k\n", ..good.clone() },
            Block { known_hosts: "/${HOME}/k", ..good.clone() },
        ];
        for block in bad {
            assert!(host_block(&block, System::Unix).is_err(), "{block:?}");
        }
    }

    #[test]
    fn a_word_of_windows_is_read_alike_by_createprocess_and_by_sh() {
        for (word, written) in [
            (r"C:\a b\", r#""C:/a b/""#),
            // No path: its backslash stays, in quotes, or a sh would take it away.
            (r"DOM\ann@box", r#""DOM\ann@box""#),
            (r"a b\", r#""a b\\""#),
            ("ann@box", "ann@box"),
        ] {
            assert_eq!(command_word(word, System::Windows).unwrap(), written, "{word}");
        }
        for word in [r"C:\a $b\p.exe", r"C:\a`b\p.exe", r"C:\$HOME\p.exe", "a\"b"] {
            assert!(command_word(word, System::Windows).is_err(), "{word}");
        }
    }
}
