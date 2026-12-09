//! A line of `sftp`, from a batch or the prompt, as OpenSSH reads it: an
//! optional `-` (an error does not end the batch) and `@` (the line is not
//! echoed), then the words of a command, with quotes and backslashes.

use super::listing::Flags;

/// One line that names a command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    /// `-`: an error of this command does not end a batch.
    pub keep_going: bool,
    /// Not `@`: a batch prints the line before it runs it.
    pub echo: bool,
    pub command: Command,
}

/// The commands of `podssh sftp`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// `preserve`: `-p` or `-P`, the times too (T-146); `recursive`: `-r`
    /// or `-R`, a directory with what it holds (T-298).
    Get {
        remote: String,
        local: Option<String>,
        preserve: bool,
        recursive: bool,
    },
    Put {
        local: String,
        remote: Option<String>,
        preserve: bool,
        recursive: bool,
    },
    Rename {
        from: String,
        to: String,
    },
    Rm(String),
    Mkdir {
        path: String,
        parents: bool,
    },
    Rmdir(String),
    /// `flags`: each switch of `-1afhlnrSt`, as OpenSSH reads them (T-471).
    Ls {
        path: Option<String>,
        flags: Flags,
    },
    Cd(Option<String>),
    Lcd(Option<String>),
    Pwd,
    Lpwd,
    Chmod {
        mode: u32,
        path: String,
    },
    Df {
        path: Option<String>,
        human: bool,
        inodes: bool,
    },
    /// `symlink` and `ln -s`: a link at `link` that names `target`, which is
    /// kept as it was typed, as OpenSSH's sftp keeps it (T-1051).
    Symlink {
        target: String,
        link: String,
    },
    /// `chown` and `chgrp`: the owner, or with `group` the group, by number.
    Chown {
        id: u32,
        path: String,
        group: bool,
    },
    /// `lls`: the names of a directory here, one a line.
    Lls(Option<String>),
    /// `lmkdir`: a directory here.
    Lmkdir(String),
    Help,
    Version,
    Bye,
}

/// The commands of OpenSSH's sftp that podssh has not built yet: each is
/// refused with 70, as EXIT STATUS gives a command that is not implemented
/// (T-1051). `ln` with no `-s` is a hard link, which needs
/// `hardlink@openssh.com`.
const NOT_YET: &[&str] = &["progress", "lumask", "copy", "cp", "lchdir"];

/// The end of the line that refuses a command of [`NOT_YET`].
const NOT_BUILT: &str = "not implemented yet in podssh sftp";

/// The exit code of a line that `parse_line` refused: 70 for a command that
/// podssh does not have, 64 for each other fault of the line (T-1051).
pub fn refusal_code(why: &str) -> i32 {
    if why.ends_with(NOT_BUILT) {
        crate::exit_codes::EXIT_NOT_IMPLEMENTED
    } else {
        crate::exit_codes::EXIT_USAGE
    }
}

/// The commands that `help` lists, with their forms.
pub const HELP: &[(&str, &str)] = &[
    ("get [-afpR] remote [local]", "copy a file here, verified by its digest; -p keeps its times, -R a directory"),
    ("put [-afpR] local [remote]", "copy a file there, verified by its digest; -p keeps its times, -R a directory"),
    ("reget, reput", "the same: each goes on from a part that a run left"),
    ("rename old new", "rename a file on the server"),
    ("rm path", "remove a file; * and ? match in the last name"),
    ("mkdir [-p] path", "make a directory"),
    ("rmdir path", "remove an empty directory"),
    ("ls [-1afhlnrSt] [path]", "list; -l OpenSSH's long form, -n numbers, -h sizes, -t -S -r -f orders, -a, -1"),
    ("cd [path], lcd [path]", "change the directory there, or here"),
    ("pwd, lpwd", "print the directory there, or here"),
    ("chmod mode path", "set the permission bits, in octal"),
    ("chown uid path, chgrp gid path", "set the owner, or the group, by number"),
    ("symlink old new, ln -s old new", "make a link at new that names old"),
    ("lls [path], lmkdir path", "list a directory here, or make one"),
    ("df [-hi] [path]", "the space of a file system (statvfs@openssh.com)"),
    ("help, version", "this list; the SFTP version"),
    ("bye, exit, quit", "end"),
    ("ln, lumask, progress, copy, lchdir", "not implemented: refused with exit 70"),
];

/// The prefixes of a line: whether a failure leaves the batch going (`-`),
/// whether the batch prints the line (no `@`), and the rest. A line that
/// does not parse keeps them too, as OpenSSH's sftp reads them first.
pub fn prefixes(text: &str) -> (bool, bool, &str) {
    let mut rest = text.trim();
    let (mut keep_going, mut echo) = (false, true);
    loop {
        if let Some(r) = rest.strip_prefix('-').filter(|_| !keep_going) {
            keep_going = true;
            rest = r;
        } else if let Some(r) = rest.strip_prefix('@').filter(|_| echo) {
            echo = false;
            rest = r;
        } else {
            break;
        }
    }
    (keep_going, echo, rest)
}

/// Read a line; `None` for an empty line or a comment.
pub fn parse_line(text: &str) -> Result<Option<Line>, String> {
    let trimmed = text.trim();
    if trimmed.is_empty() || trimmed.starts_with('#') {
        return Ok(None);
    }
    let (keep_going, echo, rest) = prefixes(trimmed);
    let words = words(rest)?;
    let Some((name, args)) = words.split_first() else { return Ok(None) };
    Ok(Some(Line { keep_going, echo, command: command(name, args)? }))
}

/// The words of a line: blanks separate them; `'…'` is taken as it is;
/// `"…"` and an unquoted `\` escape the next character.
pub fn words(text: &str) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    let mut word: Option<String> = None;
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        match c {
            c if c.is_whitespace() => out.extend(word.take()),
            '\'' => {
                let w = word.get_or_insert_with(String::new);
                loop {
                    match chars.next() {
                        Some('\'') => break,
                        Some(c) => w.push(c),
                        None => return Err("a quote ' is not closed".into()),
                    }
                }
            }
            '"' => {
                let w = word.get_or_insert_with(String::new);
                loop {
                    match chars.next() {
                        Some('"') => break,
                        Some('\\') => w.push(chars.next().ok_or("a line ends with \\")?),
                        Some(c) => w.push(c),
                        None => return Err("a quote \" is not closed".into()),
                    }
                }
            }
            '\\' => word.get_or_insert_with(String::new).push(chars.next().ok_or("a line ends with \\")?),
            c => word.get_or_insert_with(String::new).push(c),
        }
    }
    out.extend(word);
    Ok(out)
}

/// The switches at the head of `args` (`-la`), and the words after them.
fn switches<'a>(name: &str, args: &'a [String], known: &str) -> Result<(String, &'a [String]), String> {
    let mut seen = String::new();
    let mut i = 0;
    while let Some(word) = args.get(i).filter(|w| w.len() > 1 && w.starts_with('-')) {
        for c in word[1..].chars() {
            if !known.contains(c) {
                return Err(format!("{name}: -{c} is not an option of {name}"));
            }
            seen.push(c);
        }
        i += 1;
    }
    Ok((seen, &args[i..]))
}

fn command(name: &str, args: &[String]) -> Result<Command, String> {
    let arity = |want: std::ops::RangeInclusive<usize>, got: &[String], form: &str| {
        if want.contains(&got.len()) {
            Ok(())
        } else {
            Err(format!("{name}: the form is {form}"))
        }
    };
    let opt = |list: &[String], i: usize| list.get(i).cloned();
    Ok(match name {
        "get" | "reget" | "put" | "reput" => {
            let (seen, rest) = switches(name, args, "afpPrR")?;
            arity(1..=2, rest, &format!("{name} [-afpR] path [path]"))?;
            let (preserve, recursive) = (seen.contains(['p', 'P']), seen.contains(['r', 'R']));
            if name.ends_with("get") {
                Command::Get { remote: rest[0].clone(), local: opt(rest, 1), preserve, recursive }
            } else {
                Command::Put { local: rest[0].clone(), remote: opt(rest, 1), preserve, recursive }
            }
        }
        "rename" => {
            arity(2..=2, args, "rename old new")?;
            Command::Rename { from: args[0].clone(), to: args[1].clone() }
        }
        "rm" => {
            arity(1..=1, args, "rm path")?;
            Command::Rm(args[0].clone())
        }
        "mkdir" => {
            let (seen, rest) = switches(name, args, "p")?;
            arity(1..=1, rest, "mkdir [-p] path")?;
            Command::Mkdir { path: rest[0].clone(), parents: seen.contains('p') }
        }
        "rmdir" => {
            arity(1..=1, args, "rmdir path")?;
            Command::Rmdir(args[0].clone())
        }
        "ls" | "dir" => {
            let (seen, rest) = switches(name, args, "1afhlnrSt")?;
            arity(0..=1, rest, "ls [-1afhlnrSt] [path]")?;
            Command::Ls { path: opt(rest, 0), flags: Flags::parse(&seen) }
        }
        "cd" | "chdir" => {
            arity(0..=1, args, "cd [path]")?;
            Command::Cd(opt(args, 0))
        }
        "lcd" => {
            arity(0..=1, args, "lcd [path]")?;
            Command::Lcd(opt(args, 0))
        }
        "pwd" => Command::Pwd,
        "lpwd" => Command::Lpwd,
        "chmod" => {
            let (_, rest) = switches(name, args, "h")?;
            arity(2..=2, rest, "chmod mode path")?;
            let mode = u32::from_str_radix(&rest[0], 8)
                .ok()
                .filter(|m| *m <= 0o7777)
                .ok_or_else(|| format!("chmod: {:?} is not a mode in octal", rest[0]))?;
            Command::Chmod { mode, path: rest[1].clone() }
        }
        "symlink" | "ln" => {
            let (seen, rest) = switches(name, args, "s")?;
            if name == "ln" && !seen.contains('s') {
                return Err(format!("ln: ln -s makes a symbolic link; a hard link is {NOT_BUILT}"));
            }
            arity(2..=2, rest, &format!("{name}{} oldpath newpath", if name == "ln" { " -s" } else { "" }))?;
            Command::Symlink { target: rest[0].clone(), link: rest[1].clone() }
        }
        "chown" | "chgrp" => {
            let (_, rest) = switches(name, args, "h")?;
            let what = if name == "chown" { "uid" } else { "gid" };
            arity(2..=2, rest, &format!("{name} {what} path"))?;
            let id = rest[0]
                .parse::<u32>()
                .map_err(|_| format!("{name}: {:?} is not a number; podssh sftp sets the {what} by number", rest[0]))?;
            Command::Chown { id, path: rest[1].clone(), group: name == "chgrp" }
        }
        "lls" | "ldir" => {
            let (_, rest) = switches(name, args, "")?;
            arity(0..=1, rest, "lls [path]")?;
            Command::Lls(opt(rest, 0))
        }
        "lmkdir" => {
            arity(1..=1, args, "lmkdir path")?;
            Command::Lmkdir(args[0].clone())
        }
        "df" => {
            let (seen, rest) = switches(name, args, "hi")?;
            arity(0..=1, rest, "df [-hi] [path]")?;
            Command::Df { path: opt(rest, 0), human: seen.contains('h'), inodes: seen.contains('i') }
        }
        "help" | "?" => Command::Help,
        "version" => Command::Version,
        "bye" | "exit" | "quit" => Command::Bye,
        name if name.starts_with('!') => return Err("! runs a local command, which podssh sftp does not".into()),
        name if NOT_YET.contains(&name) => return Err(format!("{name}: {NOT_BUILT}")),
        name => return Err(format!("{name}: not a command of sftp; help lists them")),
    })
}

/// Whether `name` matches `pattern`, where `*` matches any run and `?` one
/// character.
pub fn matches(pattern: &str, name: &str) -> bool {
    let (p, n): (Vec<char>, Vec<char>) = (pattern.chars().collect(), name.chars().collect());
    let (mut pi, mut ni, mut star, mut mark) = (0, 0, None, 0);
    while ni < n.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == n[ni]) {
            pi += 1;
            ni += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some(pi);
            mark = ni;
            pi += 1;
        } else if let Some(s) = star {
            pi = s + 1;
            mark += 1;
            ni = mark;
        } else {
            return false;
        }
    }
    p[pi..].iter().all(|c| *c == '*')
}

/// Whether a path's last name holds a pattern.
pub fn is_pattern(path: &str) -> bool {
    path.rsplit('/').next().is_some_and(|last| last.contains(['*', '?']))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(text: &str) -> Line {
        parse_line(text).expect("parses").expect("a command")
    }

    #[test]
    fn the_prefixes_and_the_quotes_are_read_as_openssh_reads_them() {
        assert_eq!(
            line("-rm /tmp/blah*"),
            Line { keep_going: true, echo: true, command: Command::Rm("/tmp/blah*".into()) }
        );
        assert_eq!(line("@-pwd"), Line { keep_going: true, echo: false, command: Command::Pwd });
        assert!(!line("-@pwd").echo);
        assert_eq!(
            line(r#"put 'a b' "c \"d\"""#).command,
            Command::Put { local: "a b".into(), remote: Some(r#"c "d""#.into()), preserve: false, recursive: false }
        );
        assert_eq!(
            line(r"get a\ b").command,
            Command::Get { remote: "a b".into(), local: None, preserve: false, recursive: false }
        );
        assert_eq!(parse_line("   "), Ok(None));
        assert_eq!(parse_line("# a comment"), Ok(None));
        assert!(parse_line("put 'a").is_err());
    }

    #[test]
    fn each_command_takes_its_form_and_refuses_another() {
        assert_eq!(line("mkdir -p a/b").command, Command::Mkdir { path: "a/b".into(), parents: true });
        assert_eq!(line("ls -la").command, Command::Ls { path: None, flags: Flags::parse("la") });
        // Each switch of OpenSSH's ls (T-471), in one word or apart.
        assert_eq!(line("ls -l -t -r d").command, Command::Ls { path: Some("d".into()), flags: Flags::parse("ltr") });
        assert_eq!(line("dir -1aSfhn").command, Command::Ls { path: None, flags: Flags::parse("1aSfhn") });
        assert_eq!(line("chmod 640 f").command, Command::Chmod { mode: 0o640, path: "f".into() });
        assert_eq!(
            line("reget a b").command,
            Command::Get { remote: "a".into(), local: Some("b".into()), preserve: false, recursive: false }
        );
        // -p and -P keep the times (T-146).
        let get = |remote: &str, p, r| Command::Get { remote: remote.into(), local: None, preserve: p, recursive: r };
        assert_eq!(line("get -p a").command, get("a", true, false));
        assert_eq!(
            line("put -fP a").command,
            Command::Put { local: "a".into(), remote: None, preserve: true, recursive: false }
        );
        // -r and -R copy a directory (T-298).
        assert_eq!(line("get -r d").command, get("d", false, true));
        assert_eq!(line("reget -pR d").command, get("d", true, true));
        assert_eq!(
            line("put -R d far").command,
            Command::Put { local: "d".into(), remote: Some("far".into()), preserve: false, recursive: true }
        );
        assert_eq!(line("exit").command, Command::Bye);
        for (bad, says) in [
            ("get -x d", "not an option of get"),
            ("rename a", "the form is"),
            ("chmod 999 f", "octal"),
            ("ls -z", "not an option"),
            ("lumask 022", "not implemented yet"),
            ("ln a b", "a hard link is not implemented yet"),
            ("chown root f", "not a number"),
            ("symlink a", "the form is"),
            ("!ls", "local command"),
            ("frobnicate", "not a command"),
        ] {
            let why = parse_line(bad).expect_err(bad);
            assert!(why.contains(says), "{bad}: {why}");
        }
    }

    /// The commands of T-1051, and the code of each refusal: 70 for a
    /// command that podssh does not have, 64 for a line at fault.
    #[test]
    fn the_links_the_owners_and_the_local_commands_parse_and_the_rest_is_70() {
        let link = Command::Symlink { target: "a".into(), link: "b".into() };
        assert_eq!(line("symlink a b").command, link);
        assert_eq!(line("ln -s a b").command, link);
        assert_eq!(line("chown 1000 f").command, Command::Chown { id: 1000, path: "f".into(), group: false });
        assert_eq!(line("chgrp 50 f").command, Command::Chown { id: 50, path: "f".into(), group: true });
        assert_eq!(line("lls").command, Command::Lls(None));
        assert_eq!(line("lmkdir d").command, Command::Lmkdir("d".into()));
        for (bad, code) in [("lumask 022", 70), ("progress", 70), ("ln a b", 70), ("chown x f", 64), ("frob", 64)] {
            let why = parse_line(bad).expect_err(bad);
            assert_eq!(refusal_code(&why), code, "{bad}: {why}");
        }
        assert!(HELP.iter().any(|(form, _)| form.contains("symlink")), "help lists each");
    }

    /// The prefixes of each line, whether it parses or not (T-1131): the
    /// batch prints the line as written unless `@`, and `-` goes on.
    #[test]
    fn the_prefixes_are_read_whether_the_line_parses_or_not() {
        for (text, keep_going, echo) in [
            ("-rm nonexist", true, true),
            ("@pwd", false, false),
            ("-@pwd", true, false),
            ("@-frobnicate", true, false),
            ("  -lumask 022", true, true),
            ("rm x", false, true),
            ("--rm x", true, true),
        ] {
            let (k, e, _) = prefixes(text);
            assert_eq!((k, e), (keep_going, echo), "{text:?}");
        }
        assert_eq!(prefixes("-rm nonexist").2, "rm nonexist");
    }

    #[test]
    fn a_pattern_matches_as_a_shell_matches_one_name() {
        assert!(matches("blah*", "blah.txt") && matches("*", "") && matches("a?c", "abc"));
        assert!(matches("*.log", "x.y.log") && !matches("*.log", "x.log.gz") && !matches("a?c", "ac"));
        assert!(is_pattern("dir/*.txt") && !is_pattern("di*r/x.txt"));
    }
}
