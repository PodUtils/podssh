//! `-o KnownHostsCommand`, beside stock ssh on the same command line, and in a
//! mux, which asks the program again at each new login. Processes against
//! OpenSSH's sshd; where a host has none each test says so and passes.
#![cfg(target_os = "linux")]

mod cleanup;
#[path = "mux_engine/kit.rs"]
mod kit;
mod live_harness;
#[allow(dead_code)]
#[path = "mux_engine/way.rs"]
mod way;

use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

use kit::{kit, ran, text, until, Kit};

/// The other end's key line, `KIND BLOB`.
fn host_key(k: &Kit) -> String {
    let key = std::fs::read_to_string(k.dir.join("sshd_host_key.pub")).unwrap();
    key.split_whitespace().take(2).collect::<Vec<_>>().join(" ")
}

/// The program: it notes its words, and gives the lines of the file `lines`,
/// then does `after`. Its value for the keyword.
fn program(k: &Kit, after: &str) -> String {
    use std::os::unix::fs::PermissionsExt;
    let (path, dir) = (k.dir.join("keys.sh"), k.dir.display());
    let script = format!("#!/bin/sh\necho \"$*\" >>{dir}/calls\ncat {dir}/lines\n{after}\n");
    std::fs::write(&path, script).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).unwrap();
    format!("KnownHostsCommand={} %I %H %t %f %K %h %p %r %n %k %u %j. %%", path.display())
}

fn calls(k: &Kit) -> Vec<String> {
    let text = std::fs::read_to_string(k.dir.join("calls")).unwrap_or_default();
    text.lines().map(String::from).collect()
}

/// Somebody who says yes to each question, and notes that one came.
fn asker(k: &Kit) -> std::path::PathBuf {
    let path = k.dir.join("ask.sh");
    std::fs::write(&path, format!("#!/bin/sh\necho asked >>{}/calls\necho yes\n", k.dir.display())).unwrap();
    std::fs::set_permissions(&path, std::os::unix::fs::PermissionsExt::from_mode(0o700)).unwrap();
    path
}

/// `echo in` by stock ssh or by podssh, with `more` options, which hold first.
fn login(k: &Kit, stock: bool, more: &[&str]) -> Output {
    let mut cmd = Command::new(if stock { "ssh" } else { env!("CARGO_BIN_EXE_podssh") });
    if !stock {
        cmd.args(["ssh", "--direct"]);
    }
    let key = k.dir.join("key");
    cmd.arg("-i").arg(&key).args(["-p", &k.port.to_string()]).args(more);
    for option in ["BatchMode=yes", "StrictHostKeyChecking=yes", "GlobalKnownHostsFile=/dev/null", "IdentitiesOnly=yes"]
    {
        cmd.args(["-o", option]);
    }
    cmd.arg("-o").arg(format!("UserKnownHostsFile={}", k.dir.join("known").display()));
    cmd.args([&format!("{}@127.0.0.1", live_harness::this_user()), "echo in"]);
    cmd.env("HOME", &k.dir)
        .env("XDG_CONFIG_HOME", k.dir.join("settings"))
        .env("PODSSH_CACHE_DIR", k.dir.join("cache"))
        .env("SSH_ASKPASS", asker(k))
        .env("SSH_ASKPASS_REQUIRE", "force")
        .env_remove("SSH_AUTH_SOCK");
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    ran(cmd, b"")
}

/// Somebody is there, and podssh asks.
const ASK: &[&str] = &["-o", "BatchMode=no", "-o", "StrictHostKeyChecking=ask"];

/// One case for both programs.
struct Case {
    what: &'static str,
    /// The program's lines, and what it does after them.
    lines: String,
    after: &'static str,
    /// The lines of the user's file.
    file: String,
    more: &'static [&'static str],
    /// Whether stock ssh logs in, and podssh; and podssh's reason if not.
    stock: bool,
    podssh: bool,
    reason: &'static str,
}

impl Case {
    fn new(what: &'static str, lines: &str, file: &str, goes_on: bool, reason: &'static str) -> Case {
        let (lines, file) = (lines.to_string(), file.to_string());
        Case { what, lines, after: "", file, more: &[], stock: goes_on, podssh: goes_on, reason }
    }

    fn after(self, after: &'static str) -> Case {
        Case { after, ..self }
    }

    fn more(self, more: &'static [&'static str]) -> Case {
        Case { more, ..self }
    }

    /// Both ends, the words that the program heard, and the user's file after.
    fn run(&self, k: &Kit) {
        let value = program(k, self.after);
        let mut heard = Vec::new();
        for stock in [true, false] {
            std::fs::write(k.dir.join("lines"), &self.lines).unwrap();
            std::fs::write(k.dir.join("known"), &self.file).unwrap();
            let _ = std::fs::remove_file(k.dir.join("calls"));
            let out = login(k, stock, &[self.more, &["-F", "none", "-o", &value]].concat());
            let err = text(&out.stderr);
            let goes_on = if stock { self.stock } else { self.podssh };
            let want = if goes_on { (Some(0), "in\n") } else { (Some(255), "") };
            assert_eq!((out.status.code(), &*text(&out.stdout)), want, "{}, stock {stock}: {err}", self.what);
            assert!(stock || goes_on || err.contains(self.reason), "{}: {err}", self.what);
            heard.push((calls(k), std::fs::read_to_string(k.dir.join("known")).unwrap()));
        }
        // podssh asks the server for a certificate only where a CA is named
        // for the host, so the key that comes can be the plain one.
        let named = [&self.lines, &self.file].iter().any(|text| text.contains("@cert-authority ["));
        if self.stock == self.podssh && (named || !k.dir.join("ca").exists()) {
            assert_eq!(heard[0], heard[1], "{}: the words of each call, and the file after it", self.what);
        }
        assert!(heard[1].0[0].starts_with("ORDER ") && heard[1].0[0].contains(" NONE NONE NONE "), "{:?}", heard[1]);
    }
}

/// The same command line gives the same end by both, and the program hears the
/// same words from both.
#[test]
fn the_program_decides_as_it_does_for_stock_ssh() {
    let Some(k) = kit("khc-stock", "") else { return };
    let (key, name) = (host_key(&k), format!("[127.0.0.1]:{}", k.port));
    let other = std::fs::read_to_string(k.dir.join("key.pub")).unwrap();
    let other = other.split_whitespace().take(2).collect::<Vec<_>>().join(" ");
    let hashed = {
        let file = k.dir.join("hashed");
        std::fs::write(&file, format!("{name} {key}\n")).unwrap();
        let made = Command::new("ssh-keygen").arg("-H").arg("-f").arg(&file).output().unwrap();
        assert!(made.status.success());
        std::fs::read_to_string(&file).unwrap()
    };
    assert!(hashed.starts_with("|1|"), "{hashed}");
    let (good, bare) = (format!("{name} {key}\n"), format!("127.0.0.1 {key}\n"));
    let revoked = format!("@revoked {name} {key}\n");
    let cases = [
        Case::new("the key", &good, "", true, ""),
        Case::new("words on stderr", &good, "", true, "").after("echo looked up >&2"),
        Case::new("a hashed name", &hashed, "", true, ""),
        Case::new("no end of the line", good.trim_end(), "", true, ""),
        Case::new("lines of Windows", &good.replace('\n', "\r\n"), "", true, ""),
        Case::new("a pattern, and one that takes it back", &format!("*,!{name} {key}\n"), "", false, "key is known"),
        // A file's line of the bare host holds on each port; the program's does not.
        Case::new("the host with no port", &bare, "", false, "host key is known"),
        Case::new("the host with no port in the file", "", &bare, true, ""),
        Case::new("lines that are none", &format!("# x\n\nbroken\n{good}"), "", true, ""),
        Case::new("nothing, and the file has it", "", &good, true, ""),
        Case::new("another key", &format!("{name} {other}\n"), "", false, "has changed"),
        Case::new("another key, and the file has the right one", &format!("{name} {other}\n"), &good, true, ""),
        Case::new("the right key, and the file has another", &good, &format!("{name} {other}\n"), true, ""),
        Case::new("a revoked key", &format!("{good}{revoked}"), "", false, "revoked"),
        Case::new("a revoked key, which the file has", &revoked, &good, false, "revoked"),
        Case::new("a key that the file revokes", &good, &revoked, false, "revoked"),
        // The bare host of the file is asked last, whatever the program said.
        Case::new("a revoked key, and the bare host in the file", &revoked, &bare, false, "revoked"),
        Case::new("another key, and the bare host in the file", &format!("{name} {other}\n"), &bare, false, "changed"),
        Case::new("a key that the file revokes for the bare host", &good, &format!("@revoked {bare}"), true, ""),
        // Lines that say less than they seem to.
        Case::new("a mark that nobody knows", &format!("@trusted {name} {key}\n"), "", false, "host key is known"),
        Case::new("a CA's mark before the key itself", &format!("@cert-authority {name} {key}\n"), "", false, ""),
        Case::new(
            "a blob of another type",
            &format!("{name} {}\n", key.replace("ssh-ed25519", "ssh-rsa")),
            "",
            false,
            "",
        ),
        Case::new("half a key", &format!("{name} {}\n", &key[..key.len() - 9]), "", false, ""),
        Case::new("words after the key", &format!("{name} {key} a b\n"), "", true, ""),
        Case::new("blanks before the line", &format!(" \t{name} {key}\n"), "", true, ""),
        Case::new("a revoked key after blanks", &format!("{good} \t@revoked *\t{key}\n"), "", false, "revoked"),
        // Stock ssh knows no mark before a tab, and takes the key.
        Case {
            stock: true,
            ..Case::new("a mark before a tab", &format!("{good}@revoked\t* {key}\n"), "", false, "revoked")
        },
        Case::new("nothing at all", "", "", false, "host key is known"),
        Case::new("the key, and a failure", &good, &good, false, "keys.sh ended with exit code 3: no answer")
            .after("echo no answer >&2; exit 3"),
        Case::new("the key, and a signal", &good, &good, false, "keys.sh was ended by signal: 9").after("kill -9 $$"),
        // An unknown key goes into the file, one that the program gave does not.
        Case::new("a new key", "", "", true, "").more(&["-o", "StrictHostKeyChecking=accept-new"]),
        Case::new("a key to record that the program has", &good, "", true, "")
            .more(&["-o", "StrictHostKeyChecking=accept-new"]),
        Case::new("a revoked key to record", &revoked, "", false, "revoked")
            .more(&["-o", "StrictHostKeyChecking=accept-new"]),
        Case::new("another key to record", &format!("{name} {other}\n"), "", false, "has changed")
            .more(&["-o", "StrictHostKeyChecking=accept-new"]),
        // Where a person is asked: both ask for a key that nobody knows, and for
        // no other one.
        Case::new("a new key to ask for", "", "", true, "").more(ASK),
        Case::new("a key to ask for that the program has", &good, "", true, "").more(ASK),
        Case::new("a key for the bare host alone to ask for", &bare, "", true, "").more(ASK),
        Case::new("a revoked key to ask for", &revoked, "", false, "revoked").more(ASK),
        Case::new("another key to ask for", &format!("{name} {other}\n"), "", false, "has changed").more(ASK),
        Case::new("a failure, with somebody to ask", "", "", false, "exit code 1").more(ASK).after("exit 1"),
        Case::new("a name of its own", &format!("vault {key}\n"), "", true, "").more(&["-o", "HostKeyAlias=vault"]),
        Case::new("the address, where a name is given", &good, "", false, "key is known")
            .more(&["-o", "HostKeyAlias=vault"]),
        // podssh is the stricter one: it takes no revoked and no changed key.
        Case { stock: true, ..Case::new("a revoked key with no check", &revoked, "", false, "revoked") }
            .more(&["-o", "StrictHostKeyChecking=no"]),
        Case {
            stock: true,
            ..Case::new("another key with no check", &format!("{name} {other}\n"), "", false, "changed")
        }
        .more(&["-o", "StrictHostKeyChecking=no"]),
    ];
    for case in &cases {
        case.run(&k);
    }
    // A program that does not start: stock ssh goes on with the files alone
    // where it is not there, and podssh does not, as it may be the one that
    // revokes the key. One that cannot run ends both.
    std::fs::write(k.dir.join("known"), &good).unwrap();
    std::fs::write(k.dir.join("plain"), "no program").unwrap();
    for (path, stock_ends) in [(k.dir.join("nowhere"), 0), (k.dir.join("plain"), 255)] {
        let value = format!("KnownHostsCommand={}", path.display());
        for (stock, code) in [(true, stock_ends), (false, 255)] {
            let out = login(&k, stock, &["-F", "none", "-o", &value]);
            assert_eq!(out.status.code(), Some(code), "{value}, stock {stock}: {}", text(&out.stderr));
            assert!(stock || text(&out.stderr).contains("did not start"), "{}", text(&out.stderr));
        }
    }
    // A value that no login can use is refused before anything connects.
    for value in ["KnownHostsCommand=keys.sh %H", "KnownHostsCommand=/bin/echo %Q", "KnownHostsCommand=/bin/echo 'x"] {
        let out = login(&k, false, &["-F", "none", "-o", value]);
        assert_eq!(out.status.code(), Some(64), "{value}: {}", text(&out.stderr));
    }
    // The program of a file needs a consent; `none` goes past it and asks
    // nobody, and so does another program of the command line.
    std::fs::write(k.dir.join("known"), &good).unwrap();
    std::fs::write(k.dir.join("lines"), "").unwrap();
    let _ = std::fs::remove_file(k.dir.join("calls"));
    let value = program(&k, "");
    let config = k.dir.join("of-a-file");
    std::fs::write(&config, format!("Host *\n {}\n", value.replacen('=', " ", 1))).unwrap();
    std::fs::set_permissions(&config, std::os::unix::fs::PermissionsExt::from_mode(0o600)).unwrap();
    let config = config.display().to_string();
    let out = login(&k, false, &["-F", &config]);
    assert_eq!(out.status.code(), Some(78), "{}", text(&out.stderr));
    assert!(text(&out.stderr).contains("--allow-proxy-command"), "{}", text(&out.stderr));
    let out = login(&k, false, &["-F", &config, "-o", "KnownHostsCommand=none"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert_eq!(calls(&k), Vec::<String>::new(), "nobody was asked");
    let out = login(&k, false, &["-F", &config, "-o", &value]);
    assert_eq!((out.status.code(), calls(&k).len()), (Some(0), 2), "{}", text(&out.stderr));
    // With the consent it decides as stock ssh has it from the same file.
    std::fs::write(k.dir.join("known"), "").unwrap();
    std::fs::write(k.dir.join("lines"), &good).unwrap();
    let out = login(&k, false, &["-F", &config, "--allow-proxy-command"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    for (lines, code) in [(&good, 0), (&revoked, 255)] {
        std::fs::write(k.dir.join("lines"), lines).unwrap();
        for stock in [true, false] {
            let out = login(&k, stock, &["-F", &config]);
            assert_eq!(out.status.code(), Some(code), "stock {stock}: {}", text(&out.stderr));
        }
    }
}

/// The lines of a CA: a host certificate of the CA that the program names is
/// taken, and one whose CA it revokes is not.
#[test]
fn the_program_names_and_revokes_a_ca() {
    let Some(mut k) = kit("khc-ca", "") else { return };
    let dir = k.dir.clone();
    let run = |words: &[&str]| {
        let out = Command::new("ssh-keygen").args(words).current_dir(&dir).output().unwrap();
        assert!(out.status.success(), "{words:?}: {}", text(&out.stderr));
    };
    run(&["-q", "-t", "ed25519", "-N", "", "-f", "ca"]);
    run(&["-q", "-s", "ca", "-I", "host", "-h", "-n", "127.0.0.1", "sshd_host_key.pub"]);
    let config = dir.join("sshd_config");
    let mut lines = std::fs::read_to_string(&config).unwrap();
    lines.push_str(&format!("HostCertificate {}\n", dir.join("sshd_host_key-cert.pub").display()));
    std::fs::write(&config, lines).unwrap();
    k.stop_server();
    k.start_server();
    let word = |file: &str| {
        let key = std::fs::read_to_string(dir.join(file)).unwrap();
        key.split_whitespace().take(2).collect::<Vec<_>>().join(" ")
    };
    let (ca, plain, name) = (word("ca.pub"), host_key(&k), format!("[127.0.0.1]:{}", k.port));
    let named = format!("@cert-authority {name} {ca}\n");
    for case in [
        Case::new("a CA", &named, "", true, ""),
        Case::new("no CA", "", "", false, "host key is known"),
        Case::new("a CA of another host", &format!("@cert-authority other {ca}\n"), "", false, "host key is known"),
        Case::new("a CA with no mark", &format!("{name} {ca}\n"), "", false, "has changed"),
        Case::new("a CA and its revocation", &format!("{named}@revoked * {ca}\n"), "", false, "revoked"),
        Case::new("a revoked CA that the file names", &format!("@revoked * {ca}\n"), &named, false, "revoked"),
        Case::new("the plain key of the certificate", &format!("{name} {plain}\n"), "", true, ""),
        Case::new("a CA, and the plain key revoked", &format!("{named}@revoked * {plain}\n"), "", false, "revoked"),
        Case::new("a CA, and a failure", &named, "", false, "ended with exit code 1").after("exit 1"),
    ] {
        case.run(&k);
    }
}

/// A mux of one host, and a machine of a home: each new login asks again, so
/// a key that is revoked meanwhile is refused, and one that is well again is
/// taken. No word of the program reaches a client's stdout.
#[test]
fn a_mux_asks_the_program_at_each_new_login() {
    for machine in [false, true] {
        let Some(k) = kit(if machine { "khc-home" } else { "khc-mux" }, "MaxStartups 100\n") else { return };
        let (lines, value) = (k.dir.join("lines"), program(&k, "echo spoken >&2"));
        std::fs::write(&lines, "").unwrap();
        let way = way::way(&k, "");
        if machine {
            let words = way::start_words(&k, &way, &["-o", &value]);
            let key = host_key(&k);
            let add = ["add", "box", "--host-key", &key, "--"].map(String::from);
            let add: Vec<&str> = add.iter().chain(&words[1..]).map(String::as_str).collect();
            for words in [&add[..], &["start", "box", "--wait", "30"]] {
                let out = ran(k.mux(words), b"");
                assert_eq!(out.status.code(), Some(0), "{words:?}: {}", text(&out.stderr));
            }
        } else {
            let out = way::start(&k, &way, &["-o", &value]);
            assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
            assert!(!text(&out.stdout).contains("spoken"), "{}", text(&out.stdout));
        }
        let exec = || k.exec(&["-n", "box", "echo here"], b"");
        assert_eq!(text(&exec().stdout), "here\n");
        let first = calls(&k).len();
        assert!(first >= 2, "{:?}", calls(&k));

        std::fs::write(&lines, format!("@revoked * {}\n", host_key(&k))).unwrap();
        let cut = || {
            let pid = *way::pids(&k).last().unwrap();
            // SAFETY: a signal to the way that this test's own mux started.
            assert_eq!(unsafe { libc::kill(pid, libc::SIGKILL) }, 0);
        };
        cut();
        let mut out = exec();
        until("the refusal", || {
            out = exec();
            out.status.code() == Some(77)
        });
        let err = text(&out.stderr);
        assert!(err.contains("revoked at KnownHostsCommand keys.sh:1"), "machine {machine}: {err}");
        assert!(calls(&k).len() > first);

        std::fs::write(&lines, "").unwrap();
        let since = Instant::now();
        until("it is well again", || exec().stdout == b"here\n");
        assert!(since.elapsed() < Duration::from_secs(30));

        // One that fails later refuses the login, and says why.
        program(&k, "echo gone >&2; exit 4");
        cut();
        until("the refusal of a failure", || {
            out = exec();
            out.status.code() == Some(77)
        });
        let err = text(&out.stderr);
        assert!(err.contains("KnownHostsCommand keys.sh ended with exit code 4: gone"), "machine {machine}: {err}");
        if machine {
            assert_eq!(ran(k.mux(&["stop", "--all"]), b"").status.code(), Some(0));
        }
    }
}
