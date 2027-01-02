//! The command line of `podssh job` (T-193, T-197): the words and the flags
//! as parsed, and the action that they ask for, or why they are refused
//! (64) before anything connects.

use std::time::Duration;

use clap::ArgMatches;

use crate::ssh::args::SshArgs;

/// The subcommands, in the order of the manual.
pub const SUBCOMMANDS: &[&str] =
    &["start", "submit", "list", "status", "activity", "log", "wait", "events", "fetch", "stop"];
/// The hex digits of an ID.
pub const ID_LEN: usize = 8;
/// The most jobs of the queue that `--slots` lets run at once.
pub const MOST_SLOTS: u32 = 64;

/// `job`'s command line as parsed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct JobArgs {
    pub parse_error: Option<String>,
    pub subcommand: Option<String>,
    /// The host; for `submit`, a list of hosts too.
    pub host: Option<String>,
    /// The words after the host: an ID and a directory, or the command
    /// after `--`.
    pub words: Vec<String>,
    /// Whether `--` came on the command line: a command must follow it, so
    /// that no word of it is read as a flag of podssh.
    pub dashed: bool,
    /// `--slots N` of `submit`, `--timeout D` of `wait`, `--files GLOB` of
    /// `fetch` and `--json` of `list`, as typed (T-197).
    pub slots: Option<String>,
    pub timeout: Option<String>,
    pub files: Option<String>,
    pub json: bool,
    /// `--no-tmux` of `start` and `submit` (T-481): the job runs under
    /// nohup, for a host where tmux cannot be installed.
    pub no_tmux: bool,
    /// `--follow`, `--from-end` and `--jsonl` of `log` (T-485).
    pub since: Option<String>,
    pub limit: Option<String>,
    pub argv: bool,
    pub shell: bool,
    pub env: Vec<String>,
    pub cwd: Option<String>,
    pub log_max: Option<String>,
    pub split: bool,
    pub request_id: Option<String>,
    pub stdout: bool,
    pub stderr: bool,
    pub follow: bool,
    pub from_end: bool,
    pub jsonl: bool,
    /// `--status-protocol` and `--notify-url URL` of `events` (T-1171).
    pub status_protocol: bool,
    pub notify_url: Option<String>,
    /// `--notify-url-file FILE` (T-1186): the URL on its first line.
    pub notify_file: Option<String>,
    /// The connection flags, read as `ssh` reads them: `job`'s rows share
    /// their ids. The destination is the host.
    pub ssh: SshArgs,
    /// `(flag as written, what to use instead, why)`, as each verb carries
    /// them, so that a `Refused` row added later refuses.
    pub refused: Vec<(String, &'static str, &'static str)>,
}

impl JobArgs {
    /// Read the values out of `job`'s matches; `dashed` when the command
    /// line held `--`.
    pub fn from_matches(m: &ArgMatches, dashed: bool, refused: Vec<(String, &'static str, &'static str)>) -> Self {
        let one = |id: &str| m.try_get_one::<String>(id).ok().flatten().cloned();
        let flag = |id: &str| m.try_get_one::<bool>(id).ok().flatten().copied().unwrap_or(false);
        let words = m.try_get_many::<String>("words").ok().flatten().map(|v| v.cloned().collect()).unwrap_or_default();
        JobArgs {
            parse_error: None,
            subcommand: one("subcommand"),
            host: one("host"),
            words,
            dashed,
            slots: one("slots"),
            timeout: one("timeout"),
            files: one("files"),
            json: flag("json"),
            no_tmux: flag("no-tmux"),
            since: one("since"),
            limit: one("limit"),
            argv: flag("argv"),
            shell: flag("shell"),
            env: m.get_many::<String>("env").into_iter().flatten().cloned().collect(),
            cwd: one("cwd"),
            log_max: one("log-max"),
            split: flag("split"),
            request_id: one("id"),
            stdout: flag("stdout"),
            stderr: flag("stderr"),
            follow: flag("follow"),
            from_end: flag("from-end"),
            jsonl: flag("jsonl"),
            status_protocol: flag("status-protocol"),
            notify_url: one("notify-url"),
            notify_file: one("notify-url-file"),
            ssh: SshArgs::from_matches(m),
            refused,
        }
    }
}

/// What a command line of `job` asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Start the command now, keeping literal arguments in options; `plain` with `--no-tmux` (T-481).
    Start {
        options: super::launch::Options,
        request_id: Option<String>,
        json: bool,
        command: String,
        plain: bool,
    },
    /// Queue the command (T-197); `slots`, the jobs of the queue that may
    /// run at once, when `--slots` gives it.
    Submit {
        command: String,
        slots: Option<u32>,
        plain: bool,
    },
    List {
        json: bool,
    },
    Status(String),
    Activity,
    Log(String, &'static str, Option<u64>, Option<u32>),
    /// `log --follow` (T-485): the output as it comes, from the start or,
    /// with `--from-end`, from its size now; `jsonl`, one object for each
    /// line; `timeout` at most.
    Follow {
        id: String,
        stream: &'static str,
        since: Option<u64>,
        from_end: bool,
        jsonl: bool,
        timeout: Option<Duration>,
    },
    /// Wait for the end of the job, `timeout` at most (T-197).
    Wait {
        id: String,
        timeout: Option<Duration>,
    },
    /// `events` (T-1170): the job's states as JSON lines until it ends,
    /// `timeout` at most.
    ///
    /// `osc`, with `--status-protocol` (T-1171): the far script reads
    /// OSC 7501 in the output, and a job that it says blocked is `blocked`;
    /// `notify`, the URL of `--notify-url`, gets a POST for each of them.
    Events {
        id: String,
        timeout: Option<Duration>,
        osc: bool,
        notify: Option<String>,
    },
    /// Copy the job's output, and the files of `files`, into `dir`, else
    /// `./podssh-job-ID` (T-197).
    Fetch {
        id: String,
        dir: Option<String>,
        files: Option<String>,
    },
    Stop(String, bool),
}

/// An ID as `start` and `submit` printed it: 8 hex digits, in either case.
pub fn id(text: &str) -> Result<String, String> {
    if text.len() == ID_LEN && text.bytes().all(|b| b.is_ascii_hexdigit()) {
        Ok(text.to_ascii_lowercase())
    } else {
        Err(format!("{text}: an ID is the {ID_LEN} hex digits that podssh job start or submit printed"))
    }
}

/// A new ID: 8 random hex digits.
pub fn new_id() -> String {
    format!("{:08x}", rand::random::<u32>())
}

/// The time now, in milliseconds since 1970, which orders the jobs.
pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

/// The value of `--slots`: 1 to [`MOST_SLOTS`].
pub fn slots(text: &str) -> Result<u32, String> {
    match text.trim().parse::<u32>() {
        Ok(n) if (1..=MOST_SLOTS).contains(&n) => Ok(n),
        _ => Err(format!("--slots {text}: give the jobs that may run at once, 1 to {MOST_SLOTS}")),
    }
}

/// The pattern of `--files`: the words of a shell's pattern, each under the
/// home directory of the host, so that each file that it names has a place
/// under the local directory.
pub fn files(text: &str) -> Result<String, String> {
    let outside = text.split_whitespace().any(|w| w.starts_with('/') || w.split('/').any(|c| c == ".."));
    if text.trim().is_empty() || outside || text.contains(['\n', '\0']) {
        return Err(format!(
            "--files {text}: give a pattern of files under the home directory of the host, such as 'build/*.log'"
        ));
    }
    Ok(text.to_string())
}

/// The command of `start` and `submit`: the words after `--`.
fn command(sub: &str, words: &[String], dashed: bool) -> Result<String, String> {
    if words.is_empty() {
        return Err(format!("give the command after --: podssh job {sub} HOST -- COMMAND"));
    }
    if !dashed {
        return Err(format!(
            "give the command after --, so that no word of it is read as a flag: podssh job {sub} HOST -- COMMAND"
        ));
    }
    let command = words.join(" ");
    if command.contains(['\n', '\0']) {
        return Err("the command holds a newline or a NUL, which no word of a far shell can carry".into());
    }
    Ok(command)
}

/// The value of `--timeout`, of `wait` and of `log --follow`.
fn timeout(args: &JobArgs) -> Result<Option<Duration>, String> {
    // The parser's words name podssh already; the report names the verb.
    let parse = |raw: &str| crate::non_interactive::parse_duration("--timeout", raw);
    args.timeout.as_deref().map(parse).transpose().map_err(|r| r.message.trim_start_matches("podssh: ").to_string())
}

/// The action of `args`, or why the command line is refused (64).
pub fn action(args: &JobArgs) -> Result<Action, String> {
    if let Some(message) = &args.parse_error {
        return Err(message.clone());
    }
    let Some(sub) = args.subcommand.as_deref() else {
        return Err(format!("give what to do and the host: podssh job {} HOST", SUBCOMMANDS.join("|")));
    };
    if !SUBCOMMANDS.contains(&sub) {
        return Err(format!("{sub} is not a command of podssh job: give {}", SUBCOMMANDS.join(", ")));
    }
    if args.host.is_none() {
        return Err(format!("give the host: podssh job {sub} HOST"));
    }
    // Each flag of some subcommands is refused with another, as a typo.
    for (given, flag, only) in [
        (args.slots.is_some(), "--slots", &["submit"][..]),
        (args.timeout.is_some(), "--timeout", &["wait", "log --follow", "events"][..]),
        (args.files.is_some(), "--files", &["fetch"][..]),
        (args.argv, "--argv", &["start"][..]),
        (args.shell, "--shell", &["start"][..]),
        (!args.env.is_empty(), "--env", &["start"][..]),
        (args.cwd.is_some(), "--cwd", &["start"][..]),
        (args.log_max.is_some(), "--log-max", &["start"][..]),
        (args.split, "--split", &["start"][..]),
        (args.request_id.is_some(), "--id", &["start"][..]),
        (args.json, "--json", &["list", "start", "stop", "status", "activity"][..]),
        (args.no_tmux, "--no-tmux", &["start", "submit"][..]),
        (args.since.is_some(), "--since", &["log"][..]),
        (args.stdout, "--stdout", &["log"][..]),
        (args.stderr, "--stderr", &["log"][..]),
        (args.follow, "--follow", &["log"][..]),
        (args.from_end, "--from-end", &["log --follow"][..]),
        (args.jsonl, "--jsonl", &["log --follow"][..]),
        (args.status_protocol, "--status-protocol", &["events"][..]),
        (args.notify_url.is_some(), "--notify-url", &["events"][..]),
        (args.notify_file.is_some(), "--notify-url-file", &["events"][..]),
    ] {
        // `log --follow` is `log` with the flag.
        let fits = |one: &&str| *one == sub || (*one == "log --follow" && sub == "log" && args.follow);
        if given && !only.iter().any(fits) {
            let with = if sub == "log" && only.contains(&"log --follow") { "log without --follow" } else { sub };
            return Err(format!("{flag} goes with podssh job {}, not with {with}", only.join(" or ")));
        }
    }
    if args.since.is_some() && (args.from_end || args.jsonl) {
        return Err("--since selects byte records and an absolute start".into());
    }
    let since = args
        .since
        .as_deref()
        .map(|word| {
            word.parse::<u64>()
                .ok()
                .filter(|n| *n < i64::MAX as u64)
                .ok_or_else(|| "--since needs a nonnegative byte offset below 2^63-1".to_owned())
        })
        .transpose()?;
    let limit = args
        .limit
        .as_deref()
        .map(|raw| {
            if sub != "log" || args.follow || since.is_none() {
                return Err("--limit needs log --since without --follow".to_owned());
            }
            raw.parse::<u32>().ok().filter(|n| *n > 0).ok_or_else(|| "--limit needs a positive byte count".into())
        })
        .transpose()?;
    let stream = match (args.stdout, args.stderr) {
        (true, true) => return Err("choose one of --stdout and --stderr".into()),
        (true, false) => "stdout",
        (false, true) => "stderr",
        _ => "out",
    };
    let (words, plain) = (args.words.as_slice(), args.no_tmux);
    match (sub, words) {
        ("start", _) => Ok(Action::Start {
            command: if (args.argv || (!args.shell && words.len() > 1)) && words.iter().any(|w| w.contains('\n')) {
                // Only the display row is single-line. The runner gets the original words.
                let display = words.iter().map(|w| w.replace('\n', "\\n")).collect::<Vec<_>>();
                command(sub, &display, args.dashed)?
            } else {
                command(sub, words, args.dashed)?
            },
            options: super::launch::options(args)?,
            plain,
            json: args.json,
            request_id: args.request_id.as_deref().map(id).transpose()?,
        }),
        ("submit", _) => {
            let slots = args.slots.as_deref().map(slots).transpose()?;
            Ok(Action::Submit { command: command(sub, words, args.dashed)?, slots, plain })
        }
        ("status", [one]) => Ok(Action::Status(id(one)?)),
        ("activity", []) => Ok(Action::Activity),
        ("list", []) => Ok(Action::List { json: args.json }),
        ("list", [extra, ..]) => Err(format!("list takes no word after the host: {extra}")),
        ("log", [one]) if args.follow => Ok(Action::Follow {
            id: id(one)?,
            stream,
            since,
            from_end: args.from_end,
            jsonl: args.jsonl,
            timeout: timeout(args)?,
        }),
        ("log", [one]) => Ok(Action::Log(id(one)?, stream, since, limit)),
        ("stop", [one]) => Ok(Action::Stop(id(one)?, args.json)),
        ("wait", [one]) => Ok(Action::Wait { id: id(one)?, timeout: timeout(args)? }),
        ("events", [one]) => {
            if args.notify_url.is_some() && args.notify_file.is_some() {
                return Err("give --notify-url or --notify-url-file, not both".into());
            }
            if let Some(url) = &args.notify_url {
                super::notify::check(url)?;
            }
            if (args.notify_url.is_some() || args.notify_file.is_some()) && !args.status_protocol {
                let flag = if args.notify_file.is_some() { "--notify-url-file" } else { "--notify-url" };
                return Err(format!("{flag} fires on a blocked job, which only --status-protocol reads"));
            }
            let (osc, notify) = (args.status_protocol, args.notify_url.clone());
            Ok(Action::Events { id: id(one)?, timeout: timeout(args)?, osc, notify })
        }
        ("fetch", [one, rest @ ..]) if rest.len() <= 1 => {
            let files = args.files.as_deref().map(files).transpose()?;
            Ok(Action::Fetch { id: id(one)?, dir: rest.first().cloned(), files })
        }
        ("fetch", _) => Err("give one ID, and a directory or none: podssh job fetch HOST ID [DIR]".into()),
        _ => Err(format!("give one ID: podssh job {sub} HOST ID")),
    }
}
