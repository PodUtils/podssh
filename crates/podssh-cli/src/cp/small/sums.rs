//! The far digests of many small files by one command (T-1309), where the
//! server is not podssh's own: `sha256sum`, `shasum` or `openssl` with each
//! path as an argument. A server that runs no command gives each file once more.

use std::cell::Cell;
use std::collections::HashMap;
use std::time::Duration;

use podssh_ssh::sftp::Sftp;
use podssh_ssh::Connection;
use tokio::sync::OnceCell;

use super::super::digest::{self, Sum};
use super::super::lanes::Slot;
use super::super::link::Meter;
use super::fetch::{fetch, Fetched};
use super::Not;

/// As `digest::SCRIPT`, for each argument: a line for each file, in any order.
const SCRIPT: &str = "if command -v sha256sum >/dev/null 2>&1; then echo sha256sum; exec sha256sum \"$@\"; \
elif command -v shasum >/dev/null 2>&1; then echo shasum; exec shasum -a 256 \"$@\"; \
elif command -v openssl >/dev/null 2>&1; then echo openssl; exec openssl dgst -sha256 -r \"$@\"; fi; exit 127";

/// The bytes of one command at most: Linux takes 128 KiB in one argument, and
/// the login shell gets the whole command as one.
const MOST_LINE: usize = 96 << 10;

/// The far side as the digests need it.
pub(super) struct Far<'a> {
    handle: &'a Connection,
    sftp: &'a Sftp,
    /// The directory of a relative path, asked once.
    home: OnceCell<Option<String>>,
    /// The server ran no such command: it is not asked again.
    none: Cell<bool>,
}

type Checked = Vec<(Slot, Fetched, Option<Not>)>;

impl<'a> Far<'a> {
    pub(super) fn new(handle: &'a Connection, sftp: &'a Sftp) -> Far<'a> {
        Far { handle, sftp, home: OnceCell::new(), none: Cell::new(false) }
    }

    /// Each file of `batch` with how it was checked, or why it was not.
    pub(super) async fn compare(&self, batch: Vec<(Slot, Fetched)>) -> Checked {
        let (mut out, mut left) = (Checked::new(), batch);
        while !left.is_empty() {
            let words = self.words(&left).await;
            let now: Vec<(Slot, Fetched)> = left.drain(..words.len().max(1)).collect();
            let found = match words.is_empty() || self.none.get() {
                true => None,
                false => self.ask(&words).await,
            };
            match found {
                Some((sums, tool)) => {
                    for ((slot, mut got), (path, _)) in now.into_iter().zip(&words) {
                        let same = sums.get(path) == Some(&got.sum);
                        got.how = same.then(|| tool.clone());
                        out.push((slot, got, (!same).then(|| Not::plain("the digests differ"))));
                    }
                }
                None => out.extend(futures_util::future::join_all(now.into_iter().map(|one| self.again(one))).await),
            }
        }
        out
    }

    /// The first paths of `left` that fit in one command: each as the server
    /// names it, and as a word of its shell.
    async fn words(&self, left: &[(Slot, Fetched)]) -> Vec<(String, String)> {
        let home = self.home.get_or_init(|| async { self.sftp.realpath(".").await.ok() }).await;
        let (mut words, mut room) = (Vec::new(), MOST_LINE);
        for (_, got) in left {
            let path = match (got.path.starts_with('/'), home) {
                (true, _) => got.path.clone(),
                (false, Some(home)) => format!("{}/{}", home.trim_end_matches('/'), got.path),
                (false, None) => break,
            };
            // A tool writes a name with one of these in another way.
            let odd = path.contains(['\\', '\n', '\r']);
            let Some(word) = podssh_ssh::exec::shell_word(&path).filter(|w| !odd && w.len() < room) else { break };
            room -= word.len() + 1;
            words.push((path, word));
        }
        words
    }

    /// The digest of each path by one command, and the tool's name.
    async fn ask(&self, words: &[(String, String)]) -> Option<(HashMap<String, Sum>, String)> {
        let joined = words.iter().map(|(_, word)| word.as_str()).collect::<Vec<_>>().join(" ");
        let command = format!("sh -c '{SCRIPT}' sh {joined}");
        let cap = 4096 + joined.len() + 80 * words.len();
        let got = podssh_ssh::exec::capture(self.handle, &command, Duration::from_secs(60), cap).await.ok();
        // A file that went away gives a status of its own, and the others a line.
        let read = got.and_then(|got| read_lines(&got.stdout));
        self.none.set(read.is_none());
        read
    }

    /// One file read a second time.
    async fn again(&self, (slot, mut got): (Slot, Fetched)) -> (Slot, Fetched, Option<Not>) {
        let size = got.data.len() as u64;
        match fetch(self.sftp, &got.path, size, &Meter::new(None)).await {
            Ok(second) if second.sum == got.sum => {
                got.how = Some(digest::READ_AGAIN.to_string());
                (slot, got, None)
            }
            Ok(_) => (slot, got, Some(Not::plain("the digests differ"))),
            Err(not) => (slot, got, Some(not)),
        }
    }
}

/// The digests by name, after the line that names the tool.
fn read_lines(stdout: &[u8]) -> Option<(HashMap<String, Sum>, String)> {
    let text = String::from_utf8_lossy(stdout);
    let mut lines = text.lines();
    let tool = lines.find(|line| matches!(line.trim(), "sha256sum" | "shasum" | "openssl"))?.trim().to_string();
    let sums = lines
        .filter_map(|line| {
            // "HEX  NAME" and "HEX *NAME".
            let (hex, name) = (line.get(..64)?, line.get(66..)?);
            Some((name.to_string(), digest::from_hex(hex)?))
        })
        .collect();
    Some((sums, tool))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_digests_of_many_files_are_read_by_their_names() {
        let hex = |c: char| c.to_string().repeat(64);
        let text = format!("Welcome\nsha256sum\n{}  /a b\n{} */c\nno line of it\n", hex('a'), hex('0'));
        let (sums, tool) = read_lines(text.as_bytes()).unwrap();
        assert_eq!((tool.as_str(), sums.len()), ("sha256sum", 2));
        assert_eq!((sums["/a b"], sums["/c"]), ([0xaa; 32], [0; 32]));
        assert!(read_lines(b"sh: not allowed\n").is_none());
        assert!(!SCRIPT.contains('\''), "it goes inside single quotes");
    }
}
