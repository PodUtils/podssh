//! Read once before connecting. Only active sessions need a queue.
use crate::ssh::args::SshArgs;
use podssh_ssh::io::Feed;
use std::io::{Read, Write};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Files {
    pub script: Option<String>,
    pub stdin: Option<String>,
    pub lf: bool,
}

fn read(path: &str) -> Result<Vec<u8>, String> {
    const MAX: u64 = 16 << 20;
    let mut data = Vec::new();
    std::fs::File::open(path)
        .and_then(|f| f.take(MAX + 1).read_to_end(&mut data))
        .map_err(|e| format!("{path}: {}", podssh_ws::text::said(&e)))?;
    if data.len() as u64 > MAX {
        return Err(format!("{path}: over 16 MiB"));
    }
    Ok(data)
}

// Independent readers are open before the file is unlinked. The whole upload is
// taken and counted first: an early EOF must never run a prefix of a script or
// supply partial input. It is cut from the file, as the head of busybox reads
// past its count from a pipe.
const RECEIVE: &str = r#"set -eu
umask 077
d=$(mktemp -d) || exit 1
trap 'rm -rf "$d"' EXIT
exec 3>"$d/a" 4<"$d/a" 5<"$d/a" 6<"$d/a" 8<"$d/a" 9>"$d/s" 7<"$d/s"
rm -rf "$d"
trap - EXIT
cat >&3 || exit 1
[ "$(($(wc -c <&8)))" -eq "$(($1 + $2 + $3 + 4))" ] || { echo 'incomplete script upload' >&2; exit 1; }
run=$(head -c "$1" <&4)
tail -c "+$(($1 + 1))" <&5 | head -c "$2" >&9 || exit 1
tail -c "+$(($1 + $2 + 1))" <&6 | head -c "$3" | eval "$run"
"#;

// A shell reading a script on stdin needs -s when it also gets arguments.
fn shell(words: &[String]) -> bool {
    let mut names = words.iter().map(|w| w.rsplit('/').next().unwrap_or(w));
    let mut name = names.next();
    if name == Some("env") {
        name = names.next();
        if name == Some("-S") {
            name = names.next();
        }
    }
    matches!(name, Some("sh" | "bash" | "dash" | "ksh" | "zsh"))
}

impl Files {
    pub fn prepare(&self, ssh: &mut SshArgs, err: &mut dyn Write) -> Result<Option<Vec<u8>>, String> {
        let stdin = self.stdin.as_deref().map(read).transpose()?;
        let Some(path) = &self.script else {
            if self.lf {
                return Err("--lf needs --script".into());
            }
            return Ok(stdin);
        };
        if ssh.snippet.is_some() {
            return Err("--script and --snippet both name a command".into());
        }
        let mut script = read(path)?;
        if script.contains(&0) {
            return Err("--script: NUL in the script".into());
        }
        if script.windows(2).any(|s| s == b"\r\n") {
            if self.lf {
                let mut i = 0;
                for j in 0..script.len() {
                    if script[j] != b'\r' || script.get(j + 1) != Some(&b'\n') {
                        script[i] = script[j];
                        i += 1;
                    }
                }
                script.truncate(i);
            } else {
                let _ = writeln!(err, "podssh: --script keeps CRLF unchanged (use --lf to convert)");
            }
        }
        let mut words = Vec::new();
        if let Some(rest) = script.strip_prefix(b"#!") {
            let line = rest.split(|b| *b == b'\n').next().unwrap_or_default();
            words.extend(
                std::str::from_utf8(line)
                    .map_err(|_| "--script: interpreter is not UTF-8")?
                    .split_ascii_whitespace()
                    .map(String::from),
            );
            if words.is_empty() {
                return Err("--script: missing interpreter after #!".into());
            }
        } else {
            words.push("sh".into());
        }
        let separate = stdin.is_some();
        if separate {
            words.push("/dev/fd/7".into());
        } else if shell(&words) {
            words.extend(["-s".into(), "--".into()]);
        } else {
            words.push("-".into());
        }
        words.append(&mut ssh.command);
        let quoted: Vec<_> = words.iter().map(|w| format!("'{}'", w.replace('\'', r"'\''"))).collect();
        if !separate {
            // The shell parses the closing brace before running either side of the pipe.
            let mut upload = b"{ printf '%s' '".to_vec();
            for byte in script {
                if byte == b'\'' {
                    upload.extend(br"'\''");
                } else {
                    upload.push(byte);
                }
            }
            upload.extend(format!("' | {}; }}", quoted.join(" ")).bytes());
            ssh.command = vec!["sh -s".into()];
            return Ok(Some(upload));
        }
        let invoke = format!("exec {} 3>&- 4<&- 5<&- 6<&- 8<&- 9>&-", quoted.join(" "));
        let input = stdin.unwrap_or_default();
        ssh.command = vec![format!(
            "sh -c '{}' sh {} {} {}",
            RECEIVE.replace('\'', r"'\''"),
            invoke.len(),
            script.len(),
            input.len()
        )];
        let mut upload = Vec::with_capacity(invoke.len() + script.len() + input.len() + 4);
        upload.extend(invoke.bytes());
        upload.extend(script);
        upload.extend(input);
        upload.extend(b"END\n");
        Ok(Some(upload))
    }
}
pub fn feed(bytes: &[u8]) -> Feed {
    let feed = Feed::new();
    for part in bytes.chunks(32768) {
        feed.put(part);
    }
    feed.end();
    feed
}
