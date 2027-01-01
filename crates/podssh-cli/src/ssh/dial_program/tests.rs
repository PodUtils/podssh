//! The program's side is `sh`: how it ends, what it says last, and that
//! nothing of it stays.

use std::path::PathBuf;

use super::*;

const LONG: Duration = Duration::from_secs(20);

fn sh(script: &str) -> Program {
    Program {
        words: ["sh", "-c", script].map(String::from).to_vec(),
        share: false,
        carrier: false,
        env: vec![],
        env_file: None,
        machine: None,
        limit: LONG,
    }
}

async fn dial_quiet(program: &Program) -> Result<Dialed, Failed> {
    dial(program, Said::new(false)).await
}

/// Each end before the server's first byte: the code of the program, its last
/// line as the reason, and the exit code of the command.
#[tokio::test]
async fn an_end_before_the_first_byte_keeps_the_code_and_the_last_line() {
    #[rustfmt::skip]
    let rows = [
        // (the program, its exit code, the reason, the exit code of podssh)
        ("echo one >&2; echo 'sign in again' >&2; exit 77", Some(77), "sign in again", EX_NOPERM),
        ("echo 'the pool is full' >&2; exit 75", Some(75), "the pool is full", EX_TEMPFAIL),
        ("printf 'no such lease' >&2; exit 78", Some(78), "no such lease", EX_CONFIG),
        ("printf 'step 1\\rstep 2\\r\\n\\n  \\n' >&2; exit 1", Some(1), "step 2", EX_UNAVAILABLE),
        ("printf 'a\\033[31m\\007b\\n' >&2; exit 1", Some(1), "a[31mb", EX_UNAVAILABLE),
        ("exit 3", Some(3), "sh: the program of ProxyCommand ended with exit code 3 before an SSH server answered", EX_UNAVAILABLE),
        ("exit 0", Some(0), "sh: the program of ProxyCommand ended with exit code 0 before an SSH server answered", EX_UNAVAILABLE),
        ("echo bye >&2; kill -KILL $$", None, "bye", EX_UNAVAILABLE),
        // Its child holds the stderr and the output.
        ("echo gone >&2; sleep 100 & exit 75", Some(75), "gone", EX_TEMPFAIL),
    ];
    for (script, exit, reason, code) in rows {
        let started = Instant::now();
        let failed = dial_quiet(&sh(script)).await.err().unwrap_or_else(|| panic!("{script}: a way"));
        assert_eq!((failed.exit(), failed.reason().as_str(), failed.code()), (exit, reason, code), "{script}");
        assert!(failed.line().starts_with("sh: ") && failed.line().ends_with(reason), "{}", failed.line());
        assert!(started.elapsed() < LONG / 2, "{script}: {:?}", started.elapsed());
    }
}

#[tokio::test]
async fn a_program_that_does_not_start_is_named_with_no_argument() {
    let words = ["/no/such/helper", "--token=secret"].map(String::from).to_vec();
    let failed = dial_quiet(&Program { words, ..sh("") }).await.err().unwrap();
    assert_eq!((failed.how, failed.code(), failed.exit()), (How::NotStarted, EX_CONFIG, None));
    assert!(failed.line().starts_with("helper: ") && !failed.line().contains("secret"), "{}", failed.line());
}

/// The program of the first hop of `-J` has a word of its own.
#[tokio::test]
async fn a_failed_program_is_named_by_the_word_that_gave_it() {
    for (carrier, word) in [(false, "ProxyCommand"), (true, "--jump-proxy")] {
        let failed = dial_quiet(&Program { carrier, ..sh("exit 3") }).await.err().unwrap();
        assert!(failed.reason().contains(&format!("the program of {word} ended")), "{}", failed.reason());
    }
}

/// A scratch directory whose files hold the pids that the programs wrote.
struct Pids(PathBuf);

impl Pids {
    fn new() -> Pids {
        let dir = std::env::temp_dir().join(format!("podssh-dial-{:016x}", rand::random::<u64>()));
        std::fs::create_dir_all(&dir).unwrap();
        Pids(dir)
    }

    /// `sh` that writes its pid and that of a child of its own, then `rest`.
    fn sh(&self, rest: &str) -> Program {
        let dir = self.0.display();
        sh(&format!("sleep 100 & echo $! >{dir}/child.new; mv {dir}/child.new {dir}/child; echo $$ >{dir}/own.new; mv {dir}/own.new {dir}/own; {rest}"))
    }

    async fn read(&self, name: &str) -> i32 {
        let path = self.0.join(name);
        until(|| path.exists()).await;
        std::fs::read_to_string(path).unwrap().trim().parse().unwrap()
    }

    /// Both are gone, and are no zombies of this process.
    async fn gone(&self) {
        for name in ["own", "child"] {
            let pid = self.read(name).await;
            // SAFETY: signal 0 asks only whether the pid is there.
            until(|| unsafe { libc::kill(pid, 0) } != 0).await;
        }
    }
}

impl Drop for Pids {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

async fn until(mut done: impl FnMut() -> bool) {
    let end = Instant::now() + LONG;
    while !done() {
        assert!(Instant::now() < end, "not within {LONG:?}");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

/// A program that never answers ends at the limit, one whose dial is dropped
/// at once, and one that answered with its stream: each with what it started.
#[tokio::test]
async fn nothing_of_a_program_outlives_its_way() {
    if std::path::Path::new("/dev/tty").exists() && std::fs::File::open("/dev/tty").is_ok() {
        eprintln!("did not run: at a terminal the program stays in the terminal's group");
        return;
    }
    let pids = Pids::new();
    let silent = Program { limit: Duration::from_millis(500), ..pids.sh("echo waiting >&2; wait") };
    let failed = dial_quiet(&silent).await.err().expect("no way");
    assert_eq!((failed.how, failed.reason().as_str(), failed.code()), (How::Silent, "waiting", EX_UNAVAILABLE));
    pids.gone().await;

    let pids = Pids::new();
    let program = pids.sh("wait");
    let started = Instant::now();
    tokio::select! {
        _ = dial_quiet(&program) => panic!("a way"),
        _ = pids.read("own") => {}
    }
    pids.gone().await;
    assert!(started.elapsed() < LONG / 2, "a dropped dial ends its program at once");

    let pids = Pids::new();
    let dialed = dial_quiet(&pids.sh("echo SSH-2.0-x; wait")).await.unwrap_or_else(|f| panic!("{f:?}"));
    let own = pids.read("own").await;
    // SAFETY: signal 0 asks only whether the pid is there.
    assert_eq!(unsafe { libc::kill(own, 0) }, 0, "it lives while its stream does");
    drop(dialed);
    pids.gone().await;
}

/// The bytes pass both ways, the first one too; a helper that leaves its
/// output to a child and exits with 0 is a way as well.
#[tokio::test]
async fn the_bytes_of_the_way_pass_both_ways() {
    for script in ["echo hello; cat", "exec 3<&0; (sleep 0.3; echo hello; cat) <&3 & exit 0"] {
        let mut dialed = dial_quiet(&sh(script)).await.unwrap_or_else(|f| panic!("{script}: {f:?}"));
        let data: Vec<u8> = (0..300_000u32).map(|n| n as u8).collect();
        let (mut read, mut write) = tokio::io::split(&mut dialed.stream);
        let mut got = vec![0u8; 6 + data.len()];
        let (wrote, came) = tokio::join!(write.write_all(&data), read.read_exact(&mut got));
        wrote.unwrap();
        came.unwrap();
        assert!(got[..6] == *b"hello\n" && got[6..] == data[..], "{script}");
    }
}

/// A program that reads nothing for minutes, as its line stands still, ends no
/// write of a mux; on the way of one command the write fails.
#[tokio::test]
async fn a_program_that_stands_still_ends_no_write_of_a_mux() {
    let limit = podssh_ws::client::WRITE_TIMEOUT;
    for stuck in [None, Some(limit)] {
        let program = sh("echo hello; sleep 100");
        let dialed = match stuck {
            None => dial_quiet(&program).await,
            Some(_) => dial_with(&program, Said::new(false), vec![], stuck).await,
        };
        let mut stream = dialed.unwrap().stream;
        stream.read_exact(&mut [0; 6]).await.unwrap();
        tokio::time::pause();
        let data = vec![b'x'; 4 << 20];
        let wrote = tokio::time::timeout(limit * 10, stream.write_all(&data)).await;
        tokio::time::resume();
        match stuck {
            None => assert!(wrote.is_err(), "{wrote:?}"),
            Some(_) => assert_eq!(wrote.unwrap().unwrap_err().kind(), std::io::ErrorKind::TimedOut),
        }
    }
}

/// The mux's name goes to its own program, and no other mux's does.
#[tokio::test]
async fn a_program_reads_the_name_of_its_mux() {
    for (machine, reads) in [(Some("box one"), "box one"), (None, "none")] {
        let program =
            Program { machine: machine.map(str::to_string), ..sh("echo \"${PODSSH_MUX_MACHINE-none}\" >&2; exit 1") };
        assert_eq!(dial_quiet(&program).await.err().unwrap().reason(), reads);
    }
}

/// What is held is shown once somebody asks, and is bounded; a word of long
/// ago is no reason of an end that is seen now.
#[test]
fn the_words_of_a_program_are_held_or_shown() {
    let mut heard = Heard::default();
    assert!(heard.take(b"one\ntwo").is_empty());
    assert_eq!((heard.held.as_slice(), heard.last.as_ref().unwrap().0.as_str()), (&b"one\ntwo"[..], "one"));
    heard.take(&vec![b'x'; HELD_MOST * 2]);
    assert_eq!((heard.held.len(), heard.line.len()), (HELD_MOST, LINE_MOST));
    let said = Said::new(true);
    assert_eq!(said.heard().take(b"now\n"), b"now\n");
    assert_eq!(said.lately(LONG).as_deref(), Some("now"));
    std::thread::sleep(Duration::from_millis(5));
    assert_eq!((said.lately(Duration::from_millis(1)), said.last().as_deref()), (None, Some("now")));
}

#[tokio::test]
async fn exec_environment_is_read_again_and_private() {
    let dir = Pids::new();
    let file = dir.0.join("env");
    podssh_relay::cache::create_new_private(&file).unwrap();
    let mut program = sh(r#"echo "$PRIVATE" >&2; printf '%s' "$PUBLIC$PRIVATE""#);
    program.env = vec!["PUBLIC=x".into(), "PATH".into()];
    program.env_file = Some(file.display().to_string());
    for value in ["a=b", "c=d"] {
        std::fs::write(&file, format!("PRIVATE={value}\r\n")).unwrap();
        let mut stream = dial_quiet(&program).await.unwrap().stream;
        let mut out = String::new();
        stream.read_to_string(&mut out).await.unwrap();
        assert_eq!(out, format!("x{value}"));
    }
    program.words[2] = r#"echo "$PRIVATE" >&2; exit 77"#.into();
    let failed = dial_quiet(&program).await.err().unwrap();
    assert_eq!(failed.exit(), Some(77));
    assert!(failed.said.is_none());
    std::fs::write(&file, "private-invalid").unwrap();
    let why = dial_quiet(&program).await.err().unwrap().line();
    assert!(!why.contains("private-invalid"));
}
