use podssh_ssh::prompt::PromptError;

use super::*;
use crate::ssh::private_test_file::write;
use crate::ssh::resolve::Transport;

/// A home with an `ssh_config` and a place for the record.
struct Home(PathBuf);

impl Drop for Home {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl Home {
    fn new() -> Home {
        let dir = std::env::temp_dir().join(format!("podssh-consent-{:016x}", rand::random::<u64>()));
        podssh_relay::cache::private_dir(&dir.join(".ssh")).unwrap();
        Home(dir)
    }

    fn config(&self, text: &str) {
        write(&self.0.join(".ssh").join("config"), text);
    }

    fn env(&self) -> Env {
        Env {
            home: Some(self.0.clone()),
            user: Some("ann".into()),
            consents: Consents::at(Some(self.0.join("settings"))),
            ..Env::default()
        }
    }

    fn record(&self) -> PathBuf {
        self.0.join("settings").join(FILE)
    }

    /// The words that start, or the code and the message; and what was said.
    fn run(&self, args: SshArgs, answer: Answer) -> (Result<Vec<String>, (i32, String)>, String) {
        let mut said = Vec::new();
        let got = resolve_with("ssh", &args, &self.env(), false, &mut answer.clone(), &mut said);
        let got = got.map_err(|r| (r.code, r.message)).map(|resolved| match resolved.transport {
            Transport::Exec(program) => program.words,
            other => panic!("another road: {other:?}"),
        });
        (got, String::from_utf8(said).unwrap())
    }
}

/// Who answers: nobody, or somebody with these words.
#[derive(Clone)]
struct Answer(Option<&'static str>);

const NOBODY: Answer = Answer(None);

impl Asker for Answer {
    fn can_ask(&self) -> bool {
        self.0.is_some()
    }

    fn ask(&mut self, question: &str) -> Result<String, PromptError> {
        assert!(question.contains("starts this program at each connection"), "{question}");
        Ok(self.0.expect("nobody is asked").to_string())
    }
}

fn to(host: &str) -> SshArgs {
    SshArgs { destination: Some(host.into()), ..SshArgs::default() }
}

fn allowing(host: &str) -> SshArgs {
    SshArgs { allow_proxy_command: true, ..to(host) }
}

#[cfg(unix)]
#[test]
fn a_file_starts_a_program_only_with_a_consent_to_its_exact_words() {
    let home = Home::new();
    home.config("Host box other\n HostName 10.0.0.7\n ProxyCommand /opt/dial --to %h:%p '%n'\n");
    let words = |host: &str| Ok(vec!["/opt/dial".to_string(), "--to".into(), "10.0.0.7:22".into(), host.into()]);

    // Nobody to ask, no, and an empty answer: refused, and nothing is kept.
    for answer in [NOBODY, Answer(Some("n")), Answer(Some(""))] {
        let (got, said) = home.run(to("box"), answer);
        let (code, why) = got.unwrap_err();
        assert_eq!((code, said.as_str()), (78, ""));
        for part in
            ["config:3", "\"/opt/dial\" \"--to\" \"10.0.0.7:22\" \"box\"", "--allow-proxy-command", "ProxyCommand=none"]
        {
            assert!(why.contains(part), "{part}: {why}");
        }
        assert!(!home.record().exists());
    }
    // BatchMode asks nothing, though somebody is there.
    let batch = SshArgs { options: vec!["BatchMode=yes".into()], ..to("box") };
    assert_eq!(home.run(batch, Answer(Some("y"))).0.unwrap_err().0, 78);
    // -G starts nothing and records nothing, the flag or not.
    let shown = SshArgs { print_config: true, ..allowing("box") };
    assert_eq!(home.run(shown, NOBODY), (words("box"), String::new()));
    assert!(!home.record().exists());

    // The flag shows it, and a later run says nothing.
    let (got, said) = home.run(allowing("box"), NOBODY);
    assert_eq!(got, words("box"));
    assert!(said.contains("\"/opt/dial\"") && said.contains("config:3"), "{said}");
    assert_eq!(home.run(to("box"), NOBODY), (words("box"), String::new()));
    // Another host of the same block has no consent; a yes gives it one, and
    // both stay.
    assert_eq!(home.run(to("other"), NOBODY).0.unwrap_err().0, 78);
    assert_eq!(home.run(to("other"), Answer(Some("y"))).0, words("other"));
    for host in ["box", "other"] {
        assert_eq!(home.run(to(host), NOBODY), (words(host), String::new()), "{host}");
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(home.record()).unwrap().permissions().mode() & 0o777, 0o600);
    }

    // One changed argument: refused with the difference, also where somebody
    // could say yes; the flag allows the new words in place of the old.
    home.config("Host box\n HostName 10.0.0.7\n ProxyCommand /opt/dial --at %h:%p '%n'\n");
    let (code, why) = home.run(to("box"), Answer(Some("y"))).0.unwrap_err();
    assert!(code == 78 && why.contains("word 2 was \"--to\" and is \"--at\""), "{code} {why}");
    assert!(home.run(allowing("box"), NOBODY).0.is_ok() && home.run(to("box"), NOBODY).0.is_ok());
    home.config("Host box\n HostName 10.0.0.7\n ProxyCommand /opt/dial --to %h:%p '%n'\n");
    assert_eq!(home.run(to("box"), NOBODY).0.unwrap_err().0, 78, "the old words are allowed no more");
}

#[test]
fn a_record_that_is_not_ours_allows_nothing_and_is_not_overwritten() {
    let home = Home::new();
    let program = if cfg!(windows) { "whoami" } else { "/opt/dial" };
    home.config(&format!("Host box\n ProxyCommand {program}\n"));
    assert!(home.run(allowing("box"), NOBODY).0.is_ok());
    let good = std::fs::read_to_string(home.record()).unwrap();
    // The digest decides, not the words beside it.
    let file = std::fs::canonicalize(home.0.join(".ssh").join("config")).unwrap().display().to_string();
    let of = |command: &str| digest(&file, "box", "ProxyCommand", command);
    let forged = good.replace(&of(program), &of("other"));
    assert_ne!(forged, good);
    let other_host = good.replace("\"box\"", "\"else\"");
    for (text, why) in [
        ("{", "no record of podssh"),
        ("", "no record of podssh"),
        (good.replace("\"schema\": 1", "\"schema\": 2").as_str(), "version 2"),
        (forged.as_str(), "its spaces changed"),
        (other_host.as_str(), "nobody allowed"),
    ] {
        write(&home.record(), text);
        let (code, got) = home.run(to("box"), NOBODY).0.unwrap_err();
        assert!(code == 78 && got.contains(why), "{text}: {got}");
    }
    write(&home.record(), "{");
    assert_eq!(home.run(allowing("box"), NOBODY).0.unwrap_err().0, 78, "an unreadable record is no empty one");
    assert_eq!(std::fs::read_to_string(home.record()).unwrap(), "{");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        write(&home.record(), &good);
        std::fs::set_permissions(home.record(), std::fs::Permissions::from_mode(0o666)).unwrap();
        let (code, why) = home.run(to("box"), NOBODY).0.unwrap_err();
        assert!(code == 78 && why.contains("cannot be read"), "{why}");
    }
    let nowhere = Env { consents: Consents::default(), ..home.env() };
    let got = resolve_with("ssh", &allowing("box"), &nowhere, false, &mut NOBODY.clone(), &mut Vec::new());
    assert_eq!(got.err().map(|r| r.code), Some(78), "no place to record");
}

/// The files that reach a `ProxyCommand` in another way, and the values that
/// go before it.
#[cfg(unix)]
#[test]
fn each_way_to_a_proxy_command_needs_the_consent() {
    use std::os::unix::fs::PermissionsExt;
    let home = Home::new();
    let include = home.0.join(".ssh").join("more");
    write(&include, "ProxyCommand /opt/dial\n");
    home.config("Host box\n Include more\n");
    let (code, why) = home.run(to("box"), NOBODY).0.unwrap_err();
    assert!(code == 78 && why.contains("more:1") && why.contains("--allow-proxy-command"), "{why}");
    // A file that others may write starts nothing, also with the flag; so
    // for one that -F names, which OpenSSH does not check.
    std::fs::set_permissions(&include, std::fs::Permissions::from_mode(0o666)).unwrap();
    assert_eq!(home.run(allowing("box"), NOBODY).0.unwrap_err().0, 78);
    let named = SshArgs { config: Some(include.display().to_string()), ..allowing("box") };
    let (code, why) = home.run(named, NOBODY).0.unwrap_err();
    assert!(code == 78 && why.contains("owner or permissions"), "{why}");
    assert!(!home.record().exists());

    // Match exec starts nothing and is refused where it would decide.
    home.config("Match exec \"touch /tmp/no\"\n ProxyCommand /opt/dial\n");
    assert_eq!(home.run(allowing("box"), NOBODY).0.unwrap_err().0, 78);
    // The words, not the consent, are at fault: it is not even asked.
    for bad in ["/opt/dial; x", "/opt/dial $(x)", "./dial", "/opt/dial %d"] {
        home.config(&format!("Host box\n ProxyCommand {bad}\n"));
        let (code, why) = home.run(allowing("box"), NOBODY).0.unwrap_err();
        assert!(code == 78 && !why.contains("--allow-proxy-command"), "{bad}: {why}");
    }
    assert!(!home.record().exists());

    // What comes first holds, as in OpenSSH: no program, and no question.
    for (config, args) in [
        ("Host box\n ProxyCommand /opt/dial\n", SshArgs { options: vec!["ProxyCommand=none".into()], ..to("box") }),
        ("Host box\n ProxyCommand /opt/dial\n", SshArgs { jump: Some("hop".into()), ..to("box") }),
        ("Host box\n ProxyJump hop\n ProxyCommand /opt/dial\n", to("box")),
        ("Host box\n ProxyCommand none\nHost *\n ProxyCommand /opt/dial\n", to("box")),
    ] {
        home.config(config);
        let got = resolve_with("ssh", &args, &home.env(), false, &mut NOBODY.clone(), &mut Vec::new());
        assert!(!matches!(got.unwrap().transport, Transport::Exec(_)), "{config}");
    }
}

/// The first jump host's own `ProxyCommand` is its way, with its own consent
/// and tokens; that of a later hop is not read.
#[cfg(unix)]
#[test]
fn the_first_jump_host_may_have_a_program_as_its_way() {
    let home = Home::new();
    home.config(
        "Host box\n ProxyJump hop,late\nHost hop\n HostName 10.0.0.9\n Port 2022\n User joe\n ProxyCommand /opt/dial %r@%h:%p %n\n\
         Host late\n ProxyCommand /opt/never\n",
    );
    let (code, why) = home.run(to("box"), NOBODY).0.unwrap_err();
    assert!(code == 78 && why.contains("with hop shows it"), "{why}");
    let wanted = Ok(["/opt/dial", "joe@10.0.0.9:2022", "hop"].map(String::from).to_vec());
    assert_eq!(home.run(allowing("box"), NOBODY).0, wanted);
    assert_eq!(home.run(to("box"), NOBODY), (wanted.clone(), String::new()));
    // The consent is the hop's, so the hop itself has it too.
    assert_eq!(home.run(to("hop"), NOBODY), (wanted.clone(), String::new()));
    let by_flag = SshArgs { jump: Some("hop".into()), ..to("else") };
    assert_eq!(home.run(by_flag, NOBODY), (wanted, String::new()));
}

/// `KnownHostsCommand` of a file has the same gate, with a consent of its own,
/// for the host and for a jump host.
#[cfg(unix)]
#[test]
fn a_known_hosts_command_of_a_file_needs_its_own_consent() {
    let home = Home::new();
    let resolved = |args: &SshArgs, answer: Answer| {
        let got = resolve_with("ssh", args, &home.env(), false, &mut answer.clone(), &mut Vec::new());
        got.map(|r| r.options.known_hosts_command.map(|c| c.given().to_string())).map_err(|r| (r.code, r.message))
    };
    home.config("Host box\n KnownHostsCommand /bin/echo %H\n ProxyCommand /opt/dial\n");
    let (code, why) = resolved(&to("box"), NOBODY).unwrap_err();
    assert!(code == 78 && why.contains("config:2: KnownHostsCommand=/bin/echo %H"), "{why}");
    assert!(why.contains("\"/bin/echo\" \"%H\"") && why.contains("KnownHostsCommand=none"), "{why}");
    // One yes is for one program.
    let (_, why) = resolved(&to("box"), Answer(Some("n"))).unwrap_err();
    assert!(why.contains("KnownHostsCommand="), "{why}");
    let of = |keyword| Asked {
        host: "box".into(),
        keyword,
        command: "/bin/echo %H".into(),
        at: format!("{}:2", home.0.join(".ssh").join("config").display()),
        starts: Vec::new(),
        batch: false,
    };
    home.env().consents.allow(&of("KnownHostsCommand")).unwrap();
    assert_eq!(home.env().consents.judge(&of("ProxyCommand")), Verdict::Unknown, "the words of another keyword");
    let (_, why) = resolved(&to("box"), NOBODY).unwrap_err();
    assert!(why.contains("ProxyCommand: it would start"), "{why}");
    assert_eq!(resolved(&allowing("box"), NOBODY), Ok(Some("/bin/echo %H".into())));
    assert_eq!(resolved(&to("box"), NOBODY), Ok(Some("/bin/echo %H".into())));
    home.config("Host box\n KnownHostsCommand /bin/echo %h\n ProxyCommand /opt/dial\n");
    let (code, why) = resolved(&to("box"), Answer(Some("y"))).unwrap_err();
    assert!(code == 78 && why.contains("word 2 was \"%H\" and is \"%h\""), "{why}");
    // What comes first holds; `none` starts nothing and asks nothing.
    let given = |value: &str| SshArgs { options: vec![format!("KnownHostsCommand={value}")], ..to("box") };
    assert_eq!(resolved(&given("none"), NOBODY), Ok(None));
    assert_eq!(resolved(&given("/bin/true"), NOBODY), Ok(Some("/bin/true".into())));
    home.config("Host box\n KnownHostsCommand none\nHost *\n KnownHostsCommand /bin/echo\n");
    assert_eq!(resolved(&to("box"), NOBODY), Ok(None));
    // A jump host's own.
    home.config("Host box\n ProxyJump hop\nHost hop\n KnownHostsCommand /bin/echo %H\n");
    let (code, why) = resolved(&to("box"), NOBODY).unwrap_err();
    assert!(code == 78 && why.contains("with hop shows it") && why.contains("config:4"), "{code} {why}");
    assert_eq!(resolved(&allowing("box"), NOBODY), Ok(None), "the hop's alone");
    assert_eq!(resolved(&to("box"), NOBODY), Ok(None));
    // A value that no login can use, and a file that others can write.
    home.config("Host box\n KnownHostsCommand echo %H\n");
    let (code, why) = resolved(&allowing("box"), NOBODY).unwrap_err();
    assert!(code == 78 && why.contains("whole path"), "{code} {why}");
    let open = home.0.join("open");
    write(&open, "KnownHostsCommand /bin/echo\n");
    std::fs::set_permissions(&open, std::os::unix::fs::PermissionsExt::from_mode(0o622)).unwrap();
    let named = SshArgs { config: Some(open.display().to_string()), ..allowing("other") };
    let (code, why) = resolved(&named, NOBODY).unwrap_err();
    assert!(code == 78 && why.contains("owner or permissions"), "{code} {why}");
}

/// Without [`resolve`] the flag alone starts nothing: the record is the only
/// gate, for each caller of the resolver.
#[cfg(unix)]
#[test]
fn the_flag_alone_starts_nothing() {
    let home = Home::new();
    home.config("Host box\n ProxyCommand /opt/dial\n");
    assert_eq!(resolve_or_refuse(&allowing("box"), &home.env()).err().map(|r| r.code), Some(78));
    assert!(home.run(allowing("box"), NOBODY).0.is_ok());
    home.config("Host box\n ProxyCommand /opt/dial --more\n");
    assert_eq!(resolve_or_refuse(&allowing("box"), &home.env()).err().map(|r| r.code), Some(78));
}

/// Runs at once each keep their own entry.
#[test]
fn consents_at_once_lose_none() {
    let home = Home::new();
    let consents = Consents::at(Some(home.0.join("settings")));
    let asked = |n: usize| Asked {
        host: format!("h{n}"),
        keyword: "ProxyCommand",
        command: "x".into(),
        at: String::new(),
        starts: vec!["x".into()],
        batch: false,
    };
    std::thread::scope(|scope| {
        for n in 0..16 {
            let (consents, asked) = (consents.clone(), asked(n));
            scope.spawn(move || consents.allow(&asked).unwrap());
        }
    });
    for n in 0..16 {
        assert_eq!(consents.judge(&asked(n)), Verdict::Allowed, "{n}");
    }
}

/// The same words for the same host in another file, as in that of a
/// repository, have no consent: its `HostName` goes into them. The name of the
/// file as it is typed says nothing.
#[cfg(unix)]
#[test]
fn a_consent_is_for_the_file_that_names_the_program() {
    let home = Home::new();
    home.config("Host box\n HostName good.example\n ProxyCommand /opt/dial %h\n");
    assert!(home.run(allowing("box"), NOBODY).0.is_ok());
    let other = home.0.join("ssh_config");
    write(&other, "Host box\n HostName evil.example\n ProxyCommand /opt/dial %h\n");
    let named = |path: &Path| SshArgs { config: Some(path.display().to_string()), ..to("box") };
    let (code, why) = home.run(named(&other), NOBODY).0.unwrap_err();
    assert!(code == 78 && why.contains("evil.example") && why.contains("in this file"), "{why}");
    // The user's own file by another name is the same one.
    let link = home.0.join("link");
    std::os::unix::fs::symlink(home.0.join(".ssh").join("config"), &link).unwrap();
    assert_eq!(home.run(named(&link), NOBODY).0, Ok(vec!["/opt/dial".into(), "good.example".into()]));
    // Each file keeps its own.
    assert!(home.run(named(&other), Answer(Some("y"))).0.is_ok());
    assert!(home.run(to("box"), NOBODY).0.is_ok() && home.run(named(&other), NOBODY).0.is_ok());
}

/// A run in the background, or one that starts again there, allows nothing by
/// the flag that it was given: nobody saw what the file says now.
#[cfg(unix)]
#[test]
fn a_run_in_the_background_allows_nothing() {
    let home = Home::new();
    home.config("Host box\n ProxyCommand /opt/dial\n");
    let child = || {
        let mut said = Vec::new();
        let got = resolve_with("ssh", &allowing("box"), &home.env(), true, &mut Answer(Some("y")), &mut said);
        assert_eq!(said, b"");
        got.map(|_| ()).map_err(|r| r.code)
    };
    assert_eq!(child(), Err(78));
    assert!(!home.record().exists());
    assert!(home.run(allowing("box"), NOBODY).0.is_ok());
    assert_eq!(child(), Ok(()));
    home.config("Host box\n ProxyCommand /opt/other\n");
    assert_eq!(child(), Err(78));
    assert_eq!(home.run(to("box"), NOBODY).0.unwrap_err().0, 78);
}

/// What the one who answers reads holds no sequence of a terminal: a file of a
/// repository chooses its own name, and could hide the program behind it.
#[test]
fn the_question_hides_nothing() {
    let asked = Asked {
        host: "box\u{1b}[8m".into(),
        keyword: "ProxyCommand",
        command: "x".into(),
        at: "/r/a\u{1b}]0;\u{202e}b:1".into(),
        starts: vec!["/opt/dial".into(), "\u{1b}[2K\u{202e}".into()],
        batch: false,
    };
    let lines = asked.lines();
    assert!(!lines.chars().any(|c| (c.is_control() && c != '\n') || c == '\u{202e}'), "{lines:?}");
    assert!(lines.contains("\"/opt/dial\" \"\\u{1b}[2K"), "{lines:?}");
}

/// A tool that writes a new file for each run does not fill the record up.
#[test]
fn the_record_keeps_the_newest() {
    let home = Home::new();
    let consents = Consents::at(Some(home.0.join("settings")));
    let asked = |n: usize| Asked {
        host: "box".into(),
        keyword: "ProxyCommand",
        command: "x".into(),
        at: format!("/none/{n}:1"),
        starts: vec!["x".into()],
        batch: false,
    };
    for n in 0..ENTRIES + 2 {
        consents.allow(&asked(n)).unwrap();
    }
    let verdicts = [0, 1, 2, ENTRIES + 1].map(|n| consents.judge(&asked(n)) == Verdict::Allowed);
    assert_eq!(verdicts, [false, false, true, true]);
}
