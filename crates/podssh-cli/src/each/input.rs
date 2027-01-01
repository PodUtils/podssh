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
        .map_err(|e| format!("{path}: {e}"))?;
    if data.len() as u64 > MAX {
        return Err(format!("{path}: over 16 MiB"));
    }
    Ok(data)
}

// Read exactly the script prefix, leaving original stdin at the next byte.
// An anonymous file also works for interpreters which seek in their source.
const SPLIT: &str = r#"import os,sys,tempfile
f=tempfile.TemporaryFile()
n=int(sys.argv[1])
while n:
 b=os.read(0,min(n,65536))
 if not b: sys.exit(255)
 f.write(b)
 n-=len(b)
f.seek(0)
os.set_inheritable(f.fileno(),True)
a=sys.argv[3:]
a[int(sys.argv[2])]='/dev/fd/'+str(f.fileno())
os.execvp(a[0],a)"#;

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
        if let Some(bytes) = stdin {
            let index = words.len();
            words.push(String::new());
            words.splice(
                ..0,
                ["python3".into(), "-c".into(), SPLIT.into(), script.len().to_string(), index.to_string()],
            );
            script.extend(bytes);
        } else if shell(&words) {
            words.extend(["-s".into(), "--".into()]);
        } else {
            words.push("-".into());
        }
        words.append(&mut ssh.command);
        ssh.command = words.into_iter().map(|w| format!("'{}'", w.replace('\'', r"'\''"))).collect();
        Ok(Some(script))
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
