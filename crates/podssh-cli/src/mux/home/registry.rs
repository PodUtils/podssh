//! The machines and the standing tunnels of a home, in one file. It is
//! changed under a lock and replaced whole, so a reader sees the old text or
//! the new one. A file that cannot be read is named and never written over.
//! Fields that a newer podssh wrote are kept.

use std::time::Duration;

use pod_core::lock::{FileLock, Mode};
use podssh_ssh::russh::keys::ssh_key;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use super::answer::{Done, Fail, SCHEMA};
use super::place::{read, replace, said, Home, Who};
use crate::mux::engine::gate;

/// The longest name of a machine, in characters.
pub const NAME_MOST: usize = 64;
/// How long a change waits for another one.
const WAIT: Duration = Duration::from_secs(10);

type Other = Map<String, Value>;

/// The settings of one machine; 0 is no limit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// How long a connection that nobody uses stays; 0: as long as it can.
    pub idle_limit_s: u64,
    /// How long a machine that does not answer keeps its connection.
    pub silent_limit_s: u64,
    /// An explicit limit also applies while a session waits for a road.
    pub silent_given: bool,
    /// How long one try to reach it may take.
    pub dial_limit_s: u64,
    /// How long a try may have no answer of an SSH server.
    pub answer_limit_s: u64,
    /// It was given: then it stays, else it grows with each such try.
    pub answer_given: bool,
    /// Sessions that are opened ahead.
    pub spares: u32,
    /// From this second since 1970 on nothing new goes to the machine.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub valid_until: Option<i64>,
    /// While this file is there, the machine takes no new work.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lock_file: Option<String>,
    #[serde(flatten)]
    pub other: Other,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            idle_limit_s: 0,
            silent_limit_s: 600,
            silent_given: false,
            dial_limit_s: 240,
            answer_limit_s: 30,
            answer_given: false,
            spares: 3,
            valid_until: None,
            lock_file: None,
            other: Other::new(),
        }
    }
}

/// One machine: how `podssh ssh` would be called for it, and its pin.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Machine {
    /// No two machines that had this name one after the other share it, so
    /// nothing that waited for the one before goes out for this one.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub revision: u64,
    pub name: String,
    #[serde(default)]
    pub aliases: Vec<String>,
    /// The words after `podssh ssh`: the connection flags and the host.
    pub args: Vec<String>,
    /// The words of each further way, in the order of their use.
    #[serde(default)]
    pub fallbacks: Vec<Vec<String>>,
    /// The one host key that is taken, as a public key's line.
    pub host_key: String,
    #[serde(default)]
    pub settings: Settings,
    #[serde(flatten)]
    pub other: Other,
}

impl Machine {
    /// What a program compares to know whether this is the machine that it
    /// added. The form is part of the contract (`docs/cli.md`) and never
    /// changes: a later setting adds its name and its value at the end, and
    /// only where that is not its default.
    pub fn settings_hash(&self) -> String {
        use sha2::{Digest, Sha256};
        let s = &self.settings;
        let mut canonical = vec![
            json!(self.name),
            json!(self.aliases),
            json!(self.args),
            json!(self.fallbacks),
            json!(self.host_key),
            json!(s.silent_limit_s),
            json!(s.silent_given),
            json!(s.dial_limit_s),
            json!(s.spares),
            json!(s.lock_file),
        ];
        if s.idle_limit_s > 0 {
            canonical.extend([json!("idle_limit"), json!(s.idle_limit_s)]);
        }
        if let Some(end) = s.valid_until {
            canonical.extend([json!("valid_until"), json!(end)]);
        }
        if s.answer_given {
            canonical.extend([json!("answer_limit"), json!(s.answer_limit_s)]);
        }
        crate::net::token::hex(&Sha256::digest(Value::from(canonical).to_string().as_bytes()))
    }

    /// This one where `old` is now by the same name, with what only the home
    /// knows of that; and whether they differ. Other words or another key are
    /// another machine: what waits for the one is not for the other.
    pub fn in_place_of(mut self, old: &Machine, revisions: &mut u64) -> (Machine, Installed) {
        self.revision = old.revision;
        self.other.clone_from(&old.other);
        self.settings.other.clone_from(&old.settings.other);
        if self == *old {
            return (self, Installed::Unchanged);
        }
        if (&self.args, &self.fallbacks, &self.host_key) != (&old.args, &old.fallbacks, &old.host_key) {
            *revisions += 1;
            self.revision = *revisions;
        }
        (self, Installed::Changed)
    }

    /// Its name, and its aliases.
    pub fn names(&self) -> Vec<&str> {
        std::iter::once(&self.name).chain(&self.aliases).map(String::as_str).collect()
    }

    /// The reason of its lock file, where that is there now.
    pub fn locked(&self) -> Option<String> {
        self.settings.lock_file.as_deref().and_then(|file| gate::locked(file.as_ref()))
    }

    /// `SHA256:...` of the pin.
    pub fn fingerprint(&self) -> Option<String> {
        let key = ssh_key::PublicKey::from_openssh(&self.host_key).ok()?;
        Some(key.fingerprint(ssh_key::HashAlg::Sha256).to_string())
    }
}

/// What [`Registry::install`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Installed {
    Added,
    Changed,
    Unchanged,
}

impl Installed {
    pub fn word(self) -> &'static str {
        match self {
            Installed::Added => "added",
            Installed::Changed => "changed",
            Installed::Unchanged => "unchanged",
        }
    }
}

/// One standing tunnel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tunnel {
    pub machine: String,
    /// `R`, `L` or `D`.
    pub kind: String,
    /// As after `-R`, `-L` or `-D` of `podssh ssh`.
    pub spec: String,
    #[serde(flatten)]
    pub other: Other,
}

fn is_zero(n: &u64) -> bool {
    *n == 0
}

/// How the machines share processes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Processes {
    /// One for all: little memory, and a fault that ends it ends all.
    #[default]
    One,
    Each,
    /// The engine and the guard in the same process.
    Solo,
}

/// The whole file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Registry {
    pub schema: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub env_keep: Option<String>,
    /// The home ends once nothing used it for so long; 0: it does not.
    #[serde(default)]
    pub until_idle_s: u64,
    /// The process that the home is for, by its number and its birth: the
    /// home ends with it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub while_pid: Option<(u32, String)>,
    /// The [`Machine::revision`] of the next one; it rises with each machine
    /// that is removed or replaced.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub revisions: u64,
    /// `one` process for all machines, or `each` one of its own.
    #[serde(default)]
    pub processes: Processes,
    /// How many machines are dialed at once; none: as many as goes well.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dials: Option<u32>,
    #[serde(default)]
    pub machines: Vec<Machine>,
    #[serde(default)]
    pub tunnels: Vec<Tunnel>,
    #[serde(flatten)]
    pub other: Other,
}

impl Default for Registry {
    fn default() -> Registry {
        Registry {
            schema: SCHEMA,
            env_keep: None,
            until_idle_s: 0,
            while_pid: None,
            revisions: 0,
            processes: Processes::One,
            dials: None,
            machines: Vec::new(),
            tunnels: Vec::new(),
            other: Other::new(),
        }
    }
}

/// Whether two names are one; `fold`: the case does not count.
fn same_with(fold: bool, a: &str, b: &str) -> bool {
    if fold {
        a.to_lowercase() == b.to_lowercase()
    } else {
        a == b
    }
}

pub fn same(a: &str, b: &str) -> bool {
    same_with(cfg!(windows), a, b)
}

/// A name as it is taken: free text of one line.
pub fn check_name(name: &str) -> Done<()> {
    let count = name.chars().count();
    let why = if name.is_empty() {
        "it is empty"
    } else if count > NAME_MOST {
        "it is longer than 64 characters"
    } else if name.chars().any(char::is_control) {
        "it holds a control character"
    } else if name.trim() != name {
        "it starts or ends with a space"
    } else if name.starts_with('-') {
        "it starts with -"
    } else {
        return Ok(());
    };
    Err(Fail::usage(format!("the name {name:?} is not taken: {why}")))
}

/// A pin as it is kept: the kind and the key, with no comment.
pub fn check_key(text: &str) -> Done<String> {
    let mut words = text.split_whitespace();
    let (kind, key) = (words.next().unwrap_or_default(), words.next().unwrap_or_default());
    let line = format!("{kind} {key}");
    match ssh_key::PublicKey::from_openssh(&line) {
        Ok(_) => Ok(line),
        Err(e) => Err(Fail::config(format!("the host key is no public key such as \"ssh-ed25519 AAAA...\": {e}"))),
    }
}

impl Registry {
    /// The registry of `home`; an empty one where there is no file.
    pub fn load(home: &Home) -> Done<Registry> {
        let path = home.registry();
        let shown = path.display();
        let Some(text) = read(&path).map_err(|e| Fail::config(format!("{shown}: {}", said(&e))))? else {
            return Ok(Registry::default());
        };
        let damaged =
            |why: String| Fail::config(format!("{shown} is damaged ({why}); it is left as it is: repair or move it"));
        let value: Value = serde_json::from_str(&text).map_err(|e| damaged(e.to_string()))?;
        match value.get("schema").and_then(Value::as_u64) {
            Some(SCHEMA) => {}
            Some(n) => return Err(Fail::config(format!("{shown} has the version {n}; this podssh reads {SCHEMA}"))),
            None => return Err(damaged("no schema".into())),
        }
        serde_json::from_value(value).map_err(|e| damaged(e.to_string()))
    }

    /// Load, change and write the registry as one step. An error of `act`
    /// writes nothing.
    pub fn change<T>(home: &Home, act: impl FnOnce(&mut Registry) -> Done<T>) -> Done<T> {
        let lock = home.file("registry.lock");
        let _held =
            FileLock::lock_within(&lock, Mode::Exclusive, WAIT).map_err(|e| Fail::busy(podssh_ws::text::said(&e)))?;
        let before = Registry::load(home)?;
        let mut after = before.clone();
        let done = act(&mut after)?;
        if after != before || !home.registry().exists() {
            let text = serde_json::to_string_pretty(&after).map_err(|e| Fail::internal(e.to_string()))?;
            let path = home.registry();
            replace(&path, format!("{text}\n").as_bytes())
                .map_err(|e| Fail::config(format!("{}: {}", path.display(), said(&e))))?;
        }
        Ok(done)
    }

    /// The machine of `name`, which may be an alias.
    pub fn find(&self, name: &str) -> Option<&Machine> {
        let own = self.machines.iter().find(|m| same(&m.name, name));
        own.or_else(|| self.machines.iter().find(|m| m.aliases.iter().any(|a| same(a, name))))
    }

    pub fn at(&self, name: &str) -> Done<usize> {
        let found = self.find(name).ok_or_else(|| Fail::no_machine(name))?;
        self.machines.iter().position(|m| m.name == found.name).ok_or_else(|| Fail::no_machine(name))
    }

    /// Whether `names` belong to no machine but the one at `but`.
    pub fn check_free(&self, names: &[&str], but: Option<usize>) -> Done<()> {
        for (at, name) in names.iter().enumerate() {
            check_name(name)?;
            if names[..at].iter().any(|n| same(n, name)) {
                return Err(Fail::usage(format!("the name {name:?} is given twice")));
            }
            let taken = self.machines.iter().enumerate().find(|(n, m)| {
                Some(*n) != but && std::iter::once(&m.name).chain(&m.aliases).any(|own| same(own, name))
            });
            if let Some((_, other)) = taken {
                let text = format!(
                    "the name {name:?} belongs to the machine {:?}; podssh mux change alters it, add --replace \
                     replaces it",
                    other.name
                );
                return Err(Fail { kind: super::answer::Kind::Refused, ..Fail::config(text) });
            }
        }
        Ok(())
    }

    /// Put `machine` in its place by its name: whether anything differs. The
    /// same again is no fault; another one needs `replace`.
    pub fn install(&mut self, machine: Machine, replace: bool) -> Done<Installed> {
        let at = self.machines.iter().position(|m| same(&m.name, &machine.name));
        self.check_free(&machine.names(), at)?;
        let Some(at) = at else {
            self.machines.push(Machine { revision: self.revisions, ..machine });
            return Ok(Installed::Added);
        };
        let (machine, done) = machine.in_place_of(&self.machines[at], &mut self.revisions);
        if done == Installed::Changed {
            if !replace {
                self.check_free(&machine.names(), None)?;
            }
            self.machines[at] = machine;
        }
        Ok(done)
    }

    /// The process that serves the machine `name`.
    pub fn who<'a>(&self, name: &'a str) -> Who<'a> {
        match self.processes {
            Processes::One | Processes::Solo => Who::All,
            Processes::Each => Who::Machine(name),
        }
    }

    /// The processes that this home should have: none of a name is that of
    /// all machines.
    pub fn units(&self, home: &Home) -> Vec<Option<String>> {
        let names = self.machines.iter().filter(|m| !home.off(&m.name).exists()).map(|m| m.name.clone());
        match self.processes {
            Processes::One | Processes::Solo if self.machines.is_empty() => Vec::new(),
            Processes::One | Processes::Solo => vec![None],
            Processes::Each => names.map(Some).collect(),
        }
    }

    pub fn names(&self) -> Vec<String> {
        self.machines.iter().map(|m| m.name.clone()).collect()
    }

    /// The tunnels of one machine.
    pub fn tunnels_of(&self, name: &str) -> Vec<Tunnel> {
        self.tunnels.iter().filter(|t| same(&t.machine, name)).cloned().collect()
    }
}

#[cfg(test)]
#[path = "registry_tests.rs"]
pub(super) mod tests;
