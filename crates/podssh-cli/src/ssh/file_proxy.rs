//! `ProxyCommand` of an `ssh_config` file (#462): the program and its
//! arguments, and the road through it once the user allowed the exact words
//! ([`super::consent`]).
//!
//! OpenSSH gives the words to a shell. podssh starts the program itself, so
//! what only a shell can do is refused by name and never passed on as text: a
//! `;` would else be an argument here and a second command there. The words
//! are split before a token is replaced, so no host and no user makes a new
//! argument, and a value that a shell would read as more than a name is
//! refused, as the program may be `sh -c '... %h'` (OpenSSH does so too).

use std::path::Path;
use std::time::Duration;

use super::args::SshArgs;
use super::consent::Asked;
use super::dial_program::LIMIT;
use super::given::Given;
use super::options::Settings;
use super::resolve::{Env, Transport};
use super::tokens::Tokens;
use super::transport_kind::Program;
use crate::relay_settings::Refusal;

const WAY_OUT: &str =
    "-o ProxyCommand=none makes podssh take its own road for this run, with the file's other settings";

/// What a value of `%h`, `%n` or `%r` must not hold (OpenSSH's
/// `valid_hostname` and `valid_ruser`).
const NOT_IN_A_NAME: &[char] = &['\'', '`', '"', '$', '\\', ';', '&', '<', '>', '|', '(', ')', '{', '}'];

/// The road of the `ProxyCommand` that a file gave, to the host of `tokens`.
/// `other`: the destination has a road of its own.
pub(super) fn road(
    given: &Given,
    args: &SshArgs,
    settings: &Settings,
    tokens: &Tokens,
    env: &Env,
    other: bool,
) -> Result<Transport, Refusal> {
    let at = given.place.shown();
    let refused = |why: String| Refusal::config(format!("{at}: ProxyCommand: {why}; {WAY_OUT}"));
    let named = args.direct
        || args.relay_host.is_some()
        || args.relay_addr.is_some()
        || args.relay_failover.is_some()
        || args.lease_file.is_some();
    if other || named {
        return Err(refused("the command line names another road".into()));
    }
    if let Some((file, _)) = at.rsplit_once(':') {
        super::config::only_ours(Path::new(file)).map_err(refused)?;
    }
    let mut words = words(&given.value, env.home.as_deref()).map_err(refused)?;
    #[cfg(windows)]
    {
        // The checked absolute path is what starts: a second lookup could
        // find another file.
        words[0] = crate::pipe::local::native_program(&words[0])
            .map_err(|refusal| refused(refusal.message.replace("ProxyCommand exec: ", "")))?;
    }
    for word in &mut words[1..] {
        *word = expanded(word, tokens).map_err(refused)?;
    }
    let asked = Asked {
        host: tokens.original.clone(),
        keyword: "ProxyCommand",
        command: given.value.clone(),
        at: at.to_string(),
        starts: words.clone(),
        batch: settings.batch_mode == Some(true),
    };
    env.consents.admit(asked, args.print_config).map_err(refused)?;
    let limit = settings.connect_timeout.map_or(LIMIT, Duration::from_secs);
    Ok(Transport::Exec(Program {
        words,
        share: args.share_carrier,
        carrier: false,
        env: args.dial_env.clone(),
        env_file: args.dial_env_file.clone(),
        machine: args.mux_key.clone(),
        limit,
    }))
}

/// The program and its arguments, their tokens as they stand; else what in
/// them needs a shell. `exec` before them, or `exec:` as on the command line,
/// changes nothing.
fn words(command: &str, home: Option<&Path>) -> Result<Vec<String>, String> {
    let command = command.trim();
    let command = command.strip_prefix("exec:").or_else(|| command.strip_prefix("exec ")).unwrap_or(command).trim();
    needs_no_shell(command)?;
    let tilde = command.starts_with("~/");
    let mut words = crate::pipe::address::words(command)?;
    if tilde {
        let home = home.ok_or("~ stands for a home, and none is known")?;
        words[0] = home.join(&words[0][2..]).display().to_string();
    }
    let program = &words[0];
    if program.is_empty() || program.contains('%') {
        return Err("the program is named literally, with no token".into());
    }
    if program.contains('=') && !program.contains('/') {
        return Err(format!("{program:?} sets a variable, which needs a shell; put it in a script"));
    }
    // From another directory it would be another file.
    let path = Path::new(program);
    if path.components().count() > 1 && !path.is_absolute() {
        return Err(format!("{program:?} depends on the working directory; give an absolute path, ~/PATH or a name"));
    }
    Ok(words)
}

/// Whether podssh's words are a shell's: no expansion, no operator, and no
/// escape outside single quotes. On Windows a `\` is part of a path.
fn needs_no_shell(command: &str) -> Result<(), String> {
    let mut quote = None;
    let mut start = true;
    for (i, c) in command.char_indices() {
        let bare = quote.is_none();
        let shell = match c {
            '\n' | '\r' | '\0' => true,
            '$' | '`' => quote != Some('\''),
            '\\' => quote != Some('\'') && !cfg!(windows),
            ';' | '&' | '|' | '<' | '>' | '(' | ')' | '*' | '?' | '[' | '{' => bare,
            '#' | '~' => bare && start && i > 0,
            _ => false,
        };
        if shell {
            return Err(format!(
                "{c:?} is for a shell, and podssh starts the program with none; put the command in a script and name \
                 that, or put {c:?} in single quotes where it is meant as text"
            ));
        }
        match quote {
            Some(q) if c == q => quote = None,
            None if c == '\'' || c == '"' => quote = Some(c),
            _ => {}
        }
        start = bare && c.is_whitespace();
    }
    Ok(())
}

/// `word` with `%h`, `%n`, `%p`, `%r` and `%%` replaced.
fn expanded(word: &str, tokens: &Tokens) -> Result<String, String> {
    let mut out = String::new();
    let mut chars = word.chars();
    while let Some(c) = chars.next() {
        if c != '%' {
            out.push(c);
            continue;
        }
        let value = match chars.next() {
            Some('%') => {
                out.push('%');
                continue;
            }
            Some('p') => {
                out.push_str(&tokens.port.to_string());
                continue;
            }
            Some('h') => &tokens.host,
            Some('n') => &tokens.original,
            Some('r') => &tokens.remote_user,
            Some(other) => return Err(format!("%{other} is no token of it, which takes %h, %n, %p, %r and %%")),
            None => return Err("a % with nothing after it; %% is a percent sign".into()),
        };
        // DOMAIN\user is a name of Windows, and a shell reads a last `\`.
        let shell = |c: char| NOT_IN_A_NAME.contains(&c) && !(c == '\\' && !value.ends_with('\\'));
        if value.starts_with('-') || value.chars().any(|c| shell(c) || c.is_whitespace() || c.is_control()) {
            return Err(format!("{value:?} is no plain name, and does not go into a command"));
        }
        out.push_str(value);
    }
    Ok(out)
}

#[cfg(test)]
#[path = "file_proxy_tests.rs"]
mod tests;
