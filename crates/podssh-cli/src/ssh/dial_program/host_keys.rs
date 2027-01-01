//! The program of `-o KnownHostsCommand`, run at each login with no shell. Its
//! stdout is known_hosts lines, and goes nowhere else; its stdin is empty. It
//! has a limit of time and of output, and ends, with what it started, once it
//! said its lines or podssh ends ([`super::life`]).

use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;

use podssh_ssh::hostkey::command::{Asked, Command};
use tokio::io::AsyncReadExt;

use super::life::{self, Life};
use super::{Said, LAST};
use crate::ssh::consent::Asked as Asking;
use crate::ssh::given::{Given, Place};
use crate::ssh::resolve::Env;
use crate::ssh::tokens::Tokens;

/// How long the program may take; the handshake waits for it.
const LIMIT: Duration = Duration::from_secs(30);
/// The most that it may write: thousands of keys.
const MOST: u64 = 1 << 20;

/// The program as the keyword was given: one of a file needs that nobody else
/// can write the file, and the consent of the user to its exact words.
pub(in crate::ssh) fn given(
    given: &Given,
    tokens: &Tokens,
    env: &Env,
    (batch, shown): (bool, bool),
) -> Result<Command, String> {
    let command = command(&given.value, tokens)?;
    if let Place::Line { at, .. } = &given.place {
        let refuse = |why: String| {
            format!(
                "-o KnownHostsCommand={}: {why}; -o KnownHostsCommand=none goes on with the file's other settings",
                given.value
            )
        };
        if let Some((file, _)) = at.rsplit_once(':') {
            crate::ssh::config::only_ours(std::path::Path::new(file)).map_err(refuse)?;
        }
        let asked = Asking {
            host: tokens.original.clone(),
            keyword: "KnownHostsCommand",
            command: given.value.clone(),
            at: at.clone(),
            starts: split(&given.value)?,
            batch,
        };
        env.consents.admit(asked, shown).map_err(refuse)?;
    }
    Ok(command)
}

/// The program of the keyword's value, with the tokens of its connection. A
/// value that no login could use is refused here, before anything connects.
fn command(value: &str, tokens: &Tokens) -> Result<Command, String> {
    let refuse = |why: String| format!("-o KnownHostsCommand={value}: {why}");
    #[cfg_attr(not(windows), allow(unused_mut))]
    let mut words = split(value).map_err(refuse)?;
    // As OpenSSH: no search by a name that a directory of PATH could take.
    if !std::path::Path::new(&words[0]).is_absolute() {
        return Err(refuse(format!("name the program {} by its whole path", words[0])));
    }
    #[cfg(windows)]
    {
        words[0] = crate::pipe::local::native_program(&words[0])
            .map_err(|refusal| refuse(refusal.message.replace("ProxyCommand exec: ", "")))?;
    }
    let before = Asked { invocation: "ORDER", name: String::new(), key: Default::default(), quiet: true };
    filled(&words, tokens, &before)?;
    let (words, tokens) = (Arc::new(words), Arc::new(tokens.clone()));
    let program = super::name_of(&words[0]);
    Ok(Command::new(value, &program, move |asked| {
        let (words, tokens) = (words.clone(), tokens.clone());
        Box::pin(async move { run(&filled(&words, &tokens, &asked)?, asked.quiet).await })
    }))
}

/// The words of `value` as OpenSSH's client splits them (its `argv_split`): a
/// backslash before a quote or another backslash, and before a space outside
/// quotes, is an escape, and each other one is itself, as in a path of
/// Windows. No shell has a say.
fn split(value: &str) -> Result<Vec<String>, String> {
    let (mut words, mut word, mut quote) = (Vec::new(), None::<String>, None);
    let mut rest = value.chars().peekable();
    while let Some(c) = rest.next() {
        if quote.is_none() && matches!(c, ' ' | '\t') {
            words.extend(word.take());
            continue;
        }
        let word = word.get_or_insert_default();
        match c {
            '\\' => {
                let escapes = |next: &char| matches!(next, '\'' | '"' | '\\') || (quote.is_none() && *next == ' ');
                word.push(rest.next_if(escapes).unwrap_or(c));
            }
            '\'' | '"' if quote.is_none() => quote = Some(c),
            c if quote == Some(c) => quote = None,
            c => word.push(c),
        }
    }
    if let Some(quote) = quote {
        return Err(format!("a quote {quote} that is not closed"));
    }
    words.extend(word);
    if words.is_empty() {
        Err("names no program".into())
    } else {
        Ok(words)
    }
}

/// `words` with the tokens of `asked`; the program stands as it was given.
fn filled(words: &[String], tokens: &Tokens, asked: &Asked) -> Result<Vec<String>, String> {
    let [kind, fingerprint, key] = &asked.key;
    let own = [('H', &*asked.name), ('I', asked.invocation), ('t', kind), ('f', fingerprint), ('K', key)];
    let rest = words[1..].iter().map(|word| {
        let filled = tokens.known_hosts_command(word, &own)?;
        // A `HostKeyAlias` or a `User` of a file is no option of the program.
        if filled.starts_with('-') && word.starts_with('%') {
            return Err(format!("{filled:?} in the place of {word} would be an option of the program"));
        }
        Ok(filled)
    });
    std::iter::once(Ok(words[0].clone())).chain(rest).collect()
}

async fn run(words: &[String], quiet: bool) -> Result<Vec<u8>, String> {
    let failed = |e: std::io::Error| format!("did not start: {}", podssh_ws::text::said(&e));
    crate::detach::keep_own_handles();
    let mut cmd = tokio::process::Command::new(&words[0]);
    cmd.args(&words[1..]).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
    let leads = life::prepare(&mut cmd, false);
    let mut child = cmd.spawn().map_err(failed)?;
    let mut stdout = child.stdout.take().ok_or("has no stdout")?;
    // Ends the program where this wait is given up.
    let mut life = Life::of(child, leads).map_err(failed)?;
    let said = Said::new(!quiet);
    let hearing = life.stderr().map(|errors| tokio::spawn(said.clone().hear(errors)));
    let mut lines = Vec::new();
    let work = async {
        (&mut stdout)
            .take(MOST + 1)
            .read_to_end(&mut lines)
            .await
            .map_err(|e| format!("broke: {}", podssh_ws::text::said(&e)))?;
        if lines.len() as u64 > MOST {
            return Err(format!("wrote more than {} KiB", MOST >> 10));
        }
        match life.exited(LIMIT).await {
            Some(status) if status.success() => Ok(()),
            Some(status) => Err(match status.code() {
                Some(code) => format!("ended with exit code {code}"),
                None => format!("was ended by {status}"),
            }),
            None => Err("cannot be waited for".into()),
        }
    };
    let done = tokio::time::timeout(LIMIT, work).await;
    let done = done.unwrap_or_else(|_| Err(format!("was not done within {} s", LIMIT.as_secs())));
    life.end();
    if let Some(hearing) = hearing {
        let _ = tokio::time::timeout(LAST, hearing).await;
    }
    match (done, said.last()) {
        (Ok(()), _) => Ok(lines),
        (Err(why), Some(said)) => Err(format!("{why}: {said}")),
        (Err(why), None) => Err(why),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tokens() -> Tokens {
        Tokens { host: "h.example".into(), port: 7, remote_user: "ann".into(), ..Tokens::default() }
    }

    #[test]
    fn a_value_that_no_login_could_use_is_refused_before_the_connection() {
        let there = if cfg!(windows) { r"C:\Windows\System32\where.exe" } else { "/bin/echo" };
        for (value, why) in [
            ("keys %H".to_string(), "whole path"),
            (format!("{there} %Q"), "%Q is not a token"),
            (format!("{there} 'x"), "not closed"),
            (format!("{there} %"), "% at the end"),
        ] {
            let got = command(&value, &tokens()).unwrap_err();
            assert!(got.starts_with("-o KnownHostsCommand=") && got.contains(why), "{got}");
        }
        let fine = command(&format!("{there} %H %I %t %f %K %h %p %r %%"), &tokens()).unwrap();
        assert!(!format!("{fine:?}").contains("%H"), "{fine:?}");
    }

    /// The rules of OpenSSH's test of `argv_split`
    /// (`regress/unittests/misc/test_argv.c`), and a path of Windows.
    #[test]
    fn the_words_are_those_of_openssh() {
        #[rustfmt::skip]
        let rows: &[(&str, &[&str])] = &[
            ("leamas", &["leamas"]), (" leamas mundt ", &["leamas", "mundt"]), ("\t leamas", &["leamas"]),
            (r"\", &[r"\"]), (r"\\", &[r"\"]), ("''", &[""]), (r#""""#, &[""]), ("' '", &[" "]),
            (r#""\\\\""#, &[r"\\"]), (r"'\\\\'", &[r"\\"]), (r"leamas\ mundt", &["leamas mundt"]),
            (r#""\"smiley\"""#, &[r#""smiley""#]), (r"leamas'\ 'mundt", &[r"leamas\ mundt"]),
            (r"'lea\' mas'", &["lea' mas"]), (r#"'"smiley"' x"#, &[r#""smiley""#, "x"]),
            (r"C:\dir\keys.exe a", &[r"C:\dir\keys.exe", "a"]), ("a#b # c", &["a#b", "#", "c"]),
        ];
        for (value, want) in rows {
            assert_eq!(
                split(value).as_deref(),
                Ok(&want.iter().map(|w| w.to_string()).collect::<Vec<_>>()[..]),
                "{value}"
            );
        }
        for (value, why) in
            [("'x", "not closed"), (r#"x "y\""#, "not closed"), ("", "no program"), (" \t", "no program")]
        {
            assert!(split(value).unwrap_err().contains(why), "{value}");
        }
    }

    /// Each token of OpenSSH, one word for one word: a name cannot make a new
    /// argument.
    #[test]
    fn a_word_stays_one_word() {
        let key = ["ssh-ed25519", "SHA256:x", "AAAA"].map(String::from);
        let asked = Asked { invocation: "HOSTNAME", name: "a b;c".into(), key, quiet: true };
        let words = ["/p%H", "%H", "%I-%t", "%f %K", "%h:%p", "%r", "%%"].map(String::from);
        let got = filled(&words, &tokens(), &asked).unwrap();
        assert_eq!(got, ["/p%H", "a b;c", "HOSTNAME-ssh-ed25519", "SHA256:x AAAA", "h.example:7", "ann", "%"]);
        // Nor an option.
        let asked = Asked { name: "--config=/r/x".into(), ..asked };
        assert!(filled(&words, &tokens(), &asked).unwrap_err().contains("option of the program"));
        assert_eq!(filled(&words[..1], &tokens(), &asked).unwrap(), ["/p%H"]);
        let own = ["/p", "-%H"].map(String::from);
        assert_eq!(filled(&own, &tokens(), &asked).unwrap(), ["/p", "---config=/r/x"]);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_program_that_fails_gives_its_reason_and_no_lines() {
        let sh = |script: &str| ["/bin/sh", "-c", script].map(String::from);
        assert_eq!(run(&sh("echo one; echo two >&2"), true).await, Ok(b"one\n".to_vec()));
        for (script, why) in [
            ("echo one; echo no key >&2; exit 3", "ended with exit code 3: no key"),
            ("kill -9 $$", "was ended by signal: 9"),
            ("exec yes", "wrote more than 1024 KiB"),
        ] {
            let got = run(&sh(script), true).await.unwrap_err();
            assert!(got.starts_with(why), "{script}: {got}");
        }
        let got = run(&["/nonexistent/keys".into()], true).await.unwrap_err();
        assert!(got.starts_with("did not start: "), "{got}");
    }

    /// One that hangs is ended with what it started, at the limit.
    #[cfg(target_os = "linux")]
    #[tokio::test(start_paused = true)]
    async fn a_program_that_hangs_is_ended_at_the_limit() {
        let file = std::env::temp_dir().join(format!("podssh-khc-{:016x}", rand::random::<u64>()));
        let script = format!("echo $$ >{}; sleep 700", file.display());
        // The clock of the test stands until the program is there.
        let began = std::time::Instant::now();
        let ran = tokio::spawn(async move { run(&["/bin/sh", "-c", &script].map(String::from), true).await });
        while !std::fs::read_to_string(&file).is_ok_and(|text| text.ends_with('\n')) {
            assert!(began.elapsed() < Duration::from_secs(10), "it did not start");
            tokio::task::yield_now().await;
        }
        let pid: i32 = std::fs::read_to_string(&file).unwrap().trim().parse().unwrap();
        assert_eq!(ran.await.unwrap(), Err("was not done within 30 s".to_string()));
        while std::path::Path::new(&format!("/proc/{pid}/cmdline")).exists()
            && !std::fs::read(format!("/proc/{pid}/cmdline")).unwrap_or_default().is_empty()
        {
            assert!(began.elapsed() < Duration::from_secs(20), "it runs still");
            tokio::task::yield_now().await;
        }
        let _ = std::fs::remove_file(&file);
    }
}
