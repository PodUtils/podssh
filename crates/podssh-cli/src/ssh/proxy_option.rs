//! Choose the road once, while the source of the option is still known.
use super::{words, Given, Place};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProxyCommand {
    None,
    Builtin(Given),
    Exec(String),
    /// A program that a file names: it starts only with the consent of
    /// [`crate::ssh::consent`].
    File(Given),
}

impl ProxyCommand {
    /// The program with its words as given, for `-G`; a file's has no say
    /// where the command line has a `-J` (`jumps`).
    pub(crate) fn program(&self, jumps: bool) -> Option<String> {
        match self {
            ProxyCommand::Exec(command) => Some(format!("exec:{command}")),
            ProxyCommand::File(given) if !jumps => Some(given.value.clone()),
            _ => None,
        }
    }

    pub(super) fn parse(name: &str, value: &str, place: &Place) -> Result<Self, String> {
        let parsed = if let (Some(command), Place::CommandLine) = (value.strip_prefix("exec:"), place) {
            ProxyCommand::Exec(command.to_owned())
        } else if value.starts_with("exec:") {
            // A program by its words, also where it is a podssh.
            ProxyCommand::File(Given::new(name, value, place))
        } else if value.eq_ignore_ascii_case("none") {
            ProxyCommand::None
        } else {
            match runs_podssh_proxy(value) {
                Some(true) => ProxyCommand::Builtin(Given::new(name, value, place)),
                None if *place != Place::CommandLine => ProxyCommand::File(Given::new(name, value, place)),
                other => return Err(proxy_refused(name, value, other.is_some(), place)),
            }
        };
        Ok(parsed)
    }
}

/// The refusal of a `ProxyCommand` that runs another program, or podssh's
/// proxy with flags that podssh ssh would not see (T-043). A file's names
/// the flag that goes past it and keeps the file's other settings (Q70).
fn proxy_refused(name: &str, value: &str, podssh: bool, place: &Place) -> String {
    let why = if podssh {
        format!(
            "-o {name}={value}: podssh ssh reaches the host through the relay itself; it accepts \
             `podssh proxy %h %p` alone here, so give podssh ssh the other flags"
        )
    } else {
        format!("-o {name}: use none or `podssh proxy %h %p`. Only the command line accepts `exec:PROGRAM` with a strict host key file")
    };
    match place {
        Place::CommandLine if podssh => why,
        Place::CommandLine => {
            format!("{why}; to use OpenSSH with a relay, give ssh `-o ProxyCommand='podssh proxy %h %p'`")
        }
        Place::Line { .. } => format!(
            "{why}; -o ProxyCommand=none makes podssh ssh take its own road for this run, with the file's other \
             settings"
        ),
    }
}

/// Whether a `ProxyCommand` runs podssh's own proxy: `Some(true)` for
/// `[exec] podssh proxy %h %p`, with podssh by any path; `Some(false)` for
/// podssh's proxy with other words, whose flags podssh ssh would not see;
/// `None` for another program.
fn runs_podssh_proxy(value: &str) -> Option<bool> {
    let mut words: Vec<String> = words(value);
    if words.first().is_some_and(|w| w == "exec") {
        words.remove(0);
    }
    let program = words.first()?.rsplit(['/', '\\']).next()?.to_ascii_lowercase();
    if !matches!(program.as_str(), "podssh" | "podssh.exe") || words.get(1).map(String::as_str) != Some("proxy") {
        return None;
    }
    Some(words[2..] == ["%h", "%p"])
}
