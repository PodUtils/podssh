//! `KnownHostsCommand`: a program that gives known_hosts lines, asked at each
//! login. They count beside the files, as OpenSSH counts them: once before the
//! handshake, for the order of the algorithms (`ORDER`), and once for the key
//! that came (`HOSTNAME`). A program that fails ends the login: its lines may
//! have been the ones that revoke the key. How it runs is the caller's.

use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::Arc;

use russh::keys::PublicKeyOrCertificate;

use super::Policy;
use crate::known_hosts::{self, Entry};
use crate::options::{LogLevel, Options};

/// What the program is asked, for its `%` tokens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asked {
    /// `%I`: `ORDER` or `HOSTNAME`.
    pub invocation: &'static str,
    /// `%H`: the name that is looked up.
    pub name: String,
    /// `%t`, `%f` and `%K`: the key's type, its fingerprint and its base64;
    /// `NONE` before a key came.
    pub key: [String; 3],
    /// What it says on stderr is not shown.
    pub quiet: bool,
}

/// Its stdout, or why there is none.
pub type Answer = Pin<Box<dyn Future<Output = Result<Vec<u8>, String>> + Send>>;

#[derive(Clone)]
pub struct Command {
    /// The value of the keyword, and the program in it.
    given: String,
    program: String,
    ask: Arc<dyn Fn(Asked) -> Answer + Send + Sync>,
}

/// Its arguments can hold what no log should.
impl std::fmt::Debug for Command {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "KnownHostsCommand({})", self.program)
    }
}

impl Command {
    pub fn new(given: &str, program: &str, ask: impl Fn(Asked) -> Answer + Send + Sync + 'static) -> Command {
        Command { given: given.to_string(), program: program.to_string(), ask: Arc::new(ask) }
    }

    /// The value of the keyword as it was given.
    pub fn given(&self) -> &str {
        &self.given
    }
}

/// The program of a login, where it has one, and what it said for it.
#[derive(Debug, Clone, Default)]
pub struct Program {
    command: Option<Command>,
    /// Its stderr is kept from the user.
    quiet: bool,
    told: Vec<Entry>,
}

impl Program {
    pub(super) fn of(opts: &Options) -> Program {
        let quiet = opts.log_level == LogLevel::Quiet;
        Program { command: opts.known_hosts_command.clone(), quiet, told: Vec::new() }
    }
}

const LABEL: &str = "KnownHostsCommand ";

/// Whether an entry of `path` came from the program: then no file has it.
pub(crate) fn is_told(path: &Path) -> bool {
    path.to_string_lossy().starts_with(LABEL)
}

/// The tokens of the key that came.
fn tokens(key: Option<&PublicKeyOrCertificate>) -> [String; 3] {
    let none = || "NONE".to_string();
    let Some(key) = key else { return [none(), none(), none()] };
    let text = match key {
        PublicKeyOrCertificate::Certificate(cert) => cert.to_openssh().ok(),
        plain => plain.public_key().to_openssh().ok(),
    };
    let text = text.unwrap_or_default();
    let mut words = text.split_whitespace().map(String::from);
    let (kind, blob) = (words.next().unwrap_or_else(none), words.next().unwrap_or_else(none));
    [kind, known_hosts::fingerprint(&key.public_key()), blob]
}

impl Policy {
    /// Ask the program, where there is one, for the key that came, or before
    /// one came. The error is the refusal of the login. As in OpenSSH, only the
    /// files are read again for the host with no port.
    pub(crate) async fn ask_program(&mut self, came: Option<&PublicKeyOrCertificate>) -> Result<(), String> {
        self.program.told.clear();
        let Some(command) = self.program.command.clone() else { return Ok(()) };
        let invocation = if came.is_some() { "HOSTNAME" } else { "ORDER" };
        let asked = Asked { invocation, name: self.name.clone(), key: tokens(came), quiet: self.program.quiet };
        let lines = (command.ask)(asked).await;
        let lines = lines.map_err(|why| {
            format!("the host key of '{}' cannot be verified: {LABEL}{} {why}", self.name, command.program)
        })?;
        let path = PathBuf::from(format!("{LABEL}{}", command.program));
        self.program.told = known_hosts::parse_entries(&path, &lines, &self.name);
        Ok(())
    }

    /// What the program said of `name`.
    pub(super) fn told_of(&self, name: &str) -> &[Entry] {
        if name == self.name {
            &self.program.told
        } else {
            &[]
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;
    use crate::hostkey::{Offer, Verdict};
    use crate::log::Log;
    use crate::options::StrictHostKeyChecking;
    use russh::keys::PublicKey;

    const A: &str = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIFrY8o/Gih84gTH1Xe3+dWQIj69CTwHrBaBcbYacBdYS";
    const B: &str = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIFuCj635iAvbyqAVAq82WzngvdvUIT84jHdP+VKHDIxG";

    /// The verdict on the key A of `[h]:7` where the program gives `answer`
    /// for each name, and what it was asked.
    async fn verdict(answer: fn(&str) -> Result<String, String>) -> (Result<Verdict, String>, Vec<Asked>) {
        let asked: Arc<Mutex<Vec<Asked>>> = Arc::default();
        let seen = asked.clone();
        let command = Command::new("/p %H", "/p", move |ask| {
            let said = answer(&ask.name).map(String::into_bytes);
            seen.lock().unwrap().push(ask);
            Box::pin(async move { said })
        });
        let mut policy = Policy {
            name: "[h]:7".into(),
            strict: StrictHostKeyChecking::Yes,
            user_files: Vec::new(),
            no_user_file: None,
            global_files: Vec::new(),
            batch_mode: true,
            pin: None,
            fingerprints: Vec::new(),
            direct_road: true,
            program: Program { command: Some(command), ..Program::default() },
        };
        let key = PublicKey::from_openssh(A).unwrap();
        let came = PublicKeyOrCertificate::from(key.clone());
        let done = policy.ask_program(Some(&came)).await;
        let verdict = done.map(|()| policy.check_offer(&Offer::Key(key), &Log::new(LogLevel::Quiet)));
        let asked = asked.lock().unwrap().clone();
        (verdict, asked)
    }

    /// The program's lines are those of a file: a key, another key, one that is
    /// revoked. A line for the host with no port is none.
    #[tokio::test]
    async fn the_lines_of_the_program_decide_as_those_of_a_file() {
        type Row = (fn(&str) -> Result<String, String>, Result<(), &'static str>);
        let rows: [Row; 6] = [
            (|name| Ok(format!("# a\n{name} {A}\n")), Ok(())),
            (|name| Ok(format!("{name} {B}\n")), Err("has changed")),
            (|name| Ok(format!("{name} {A}\n@revoked {name} {A}\n")), Err("revoked at KnownHostsCommand /p:2")),
            (|_| Ok(format!("h {A}\n")), Err("no ED25519 host key is known")),
            (|_| Ok(format!("other {A}\n")), Err("no ED25519 host key is known")),
            (|_| Err("ended with exit code 3".into()), Err("KnownHostsCommand /p ended with exit code 3")),
        ];
        for (n, (answer, want)) in rows.into_iter().enumerate() {
            let (got, asked) = verdict(answer).await;
            let got = match got {
                Ok(Verdict::Accept) => Ok(()),
                Ok(Verdict::Reject(why)) | Err(why) => Err(why),
            };
            match (&got, want) {
                (Ok(()), Ok(())) => {}
                (Err(why), Err(words)) => {
                    assert!(why.contains(words) && !why.contains("of that file"), "row {n}: {why}");
                }
                _ => panic!("row {n}: {got:?}"),
            }
            assert_eq!(asked.len(), 1, "row {n}: {asked:?}");
            let key = PublicKey::from_openssh(A).unwrap();
            let words =
                ["ssh-ed25519".to_string(), known_hosts::fingerprint(&key), A.split(' ').nth(1).unwrap().into()];
            assert!(asked.iter().all(|ask| ask.invocation == "HOSTNAME" && ask.key == words), "row {n}: {asked:?}");
        }
    }
}
