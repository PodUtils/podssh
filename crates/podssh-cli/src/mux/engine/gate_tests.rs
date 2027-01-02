use super::*;

/// All paths refuse at the deadline itself.
#[tokio::test]
async fn the_end_of_the_time_is_looked_at_in_the_last_moment() {
    let gate = Gate::default();
    gate.set(None, Some(i64::MAX));
    assert!(gate.permission().await.is_ok() && gate.check().is_ok());
    gate.set(None, Some(0));
    let refused = [gate.permission().await.err(), gate.check().err(), Some(gate.shuts().await)];
    for why in refused.into_iter().map(Option::unwrap) {
        let text = "expired: the time of the machine ended at 1970-01-01T00:00:00Z";
        assert_eq!((why.code, why.kind, &*why.text), (EXPIRED, Kind::Refused, text));
    }
    let at = |seconds| std::time::UNIX_EPOCH + Duration::from_secs(seconds);
    assert!(!expired(Some(7), at(6)) && expired(Some(7), at(7)) && !expired(None, at(7)));
    assert!(!expired(Some(7), std::time::UNIX_EPOCH - Duration::from_secs(9)));
}

/// Many looks at once take turns, and each is a look of its own.
#[tokio::test]
async fn a_burst_of_looks_waits_for_its_turns() {
    let readers = Readers::default();
    let looks = (0..200).map(|n| {
        let readers = readers.clone();
        async move { readers.read(move || n, Duration::from_secs(20)).await }
    });
    let seen = futures_util::future::join_all(looks).await;
    assert_eq!(seen, (0..200).map(Ok).collect::<Vec<_>>());
}

/// One disk that answers nothing: its machine hears so in time, then at
/// once and with no thread more, and the looks of the others go on.
#[tokio::test]
async fn a_file_that_stalls_holds_only_its_own_machine() {
    let (stalled, well) = (Readers::default(), Readers::default());
    let (release, wait) = std::sync::mpsc::channel::<()>();
    let why = stalled.read(move || wait.recv().is_ok(), Duration::from_millis(20)).await;
    assert_eq!(why, Err(LATE));
    let ran = Arc::new(AtomicUsize::new(0));
    for _ in 0..1000 {
        let ran = ran.clone();
        let why = stalled.read(move || ran.fetch_add(1, Ordering::SeqCst), Duration::from_secs(20)).await;
        assert_eq!(why, Err(LATE));
    }
    assert_eq!(ran.load(Ordering::SeqCst), 0, "a thread for each look at a dead disk");
    assert_eq!(stalled.begin(Path::new("none")).end().as_deref(), Some(LATE));
    assert_eq!(well.read(|| 7, Duration::from_secs(20)).await, Ok(7));
    drop(release);
    let back = async {
        while stalled.read(|| (), Duration::from_secs(20)).await.is_err() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    };
    tokio::time::timeout(Duration::from_secs(20), back).await.expect("it looks again once the disk answers");
}

fn scratch() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("podssh-gate-{:016x}", rand::random::<u64>()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Whatever the file holds, it locks, and its reason is one printable line
/// of a bounded length.
#[test]
fn the_first_line_is_the_reason_and_each_file_locks() {
    let dir = scratch();
    let file = dir.join("lock");
    assert_eq!(locked(&file), None);
    assert_eq!(locked(&dir.join("none/lock")), None);
    let wide: Vec<u8> = "\u{feff}held by b\u{f6}b\r\nmore".encode_utf16().flat_map(u16::to_le_bytes).collect();
    for (bytes, want) in [
        (&b"held by bob\nsecond line\n"[..], "held by bob"),
        (b"held by bob\r\nsecond\r\n", "held by bob"),
        (b"  no line end  ", "no line end"),
        (b"\xef\xbb\xbfheld by bob\n", "held by bob"),
        (&wide, "held by b\u{f6}b"),
        (b"", NO_REASON),
        (b"\nsecond line\n", NO_REASON),
    ] {
        std::fs::write(&file, bytes).unwrap();
        assert_eq!(locked(&file).as_deref(), Some(want), "{bytes:?}");
    }
    std::fs::write(&file, b"a\x1b[2Jb\x00\xffc").unwrap();
    let said = locked(&file).unwrap();
    assert!(!said.chars().any(char::is_control) && said.starts_with('a') && said.ends_with('c'), "{said:?}");
    std::fs::write(&file, "\u{f6}".repeat(100_000)).unwrap();
    let said = locked(&file).unwrap();
    assert_eq!(said, "\u{f6}".repeat(MOST));
    std::fs::remove_file(&file).unwrap();
    std::fs::create_dir(&file).unwrap();
    assert!(locked(&file).is_some(), "a directory, which Windows does not open");
    let _ = std::fs::remove_dir_all(&dir);
}

/// One that nobody can read, a link to nothing, and a FIFO with nobody at
/// its other end.
#[cfg(unix)]
#[test]
fn a_file_that_cannot_be_read_locks_and_holds_nobody_up() {
    use std::os::unix::fs::PermissionsExt;
    let dir = scratch();
    let (link, fifo, shut) = (dir.join("link"), dir.join("fifo"), dir.join("shut"));
    std::os::unix::fs::symlink(dir.join("nothing"), &link).unwrap();
    let name = std::ffi::CString::new(fifo.to_str().unwrap()).unwrap();
    // SAFETY: a path of this test's own.
    assert_eq!(unsafe { libc::mkfifo(name.as_ptr(), 0o600) }, 0);
    std::fs::write(&shut, "a reason").unwrap();
    std::fs::set_permissions(&shut, std::fs::Permissions::from_mode(0o0)).unwrap();
    let none = Some("the lock file cannot be read: No such file or directory");
    assert_eq!((locked(&link).as_deref(), locked(&fifo).as_deref()), (none, Some(NO_REASON)));
    // Root reads it all the same.
    // SAFETY: geteuid cannot fail.
    let want = if unsafe { libc::geteuid() } == 0 {
        "a reason"
    } else {
        "the lock file cannot be read: Permission denied"
    };
    assert_eq!(locked(&shut).as_deref(), Some(want));
    let _ = std::fs::remove_dir_all(&dir);
}

/// What waits hears of the file within a second, and what waits for its
/// end too; the file is never remembered.
#[tokio::test]
async fn a_wait_ends_within_a_second_of_the_file() {
    let dir = scratch();
    let (gate, file) = (Gate::default(), dir.join("lock"));
    assert!(tokio::time::timeout(Duration::from_millis(50), gate.shuts()).await.is_err(), "no file is set");
    gate.set(Some(file.clone()), None);
    assert!(tokio::time::timeout(Duration::from_millis(50), gate.shuts()).await.is_err());
    for reason in ["one", "two"] {
        let write = async {
            tokio::time::sleep(Duration::from_millis(50)).await;
            std::fs::write(&file, reason).unwrap();
            tokio::time::Instant::now()
        };
        let (why, at) = tokio::join!(gate.shuts(), write);
        assert!(at.elapsed() < Duration::from_secs(1), "{:?}", at.elapsed());
        assert_eq!((why.code, why.kind, &*why.text), (LOCKED, Kind::Refused, &*text(reason)));
        assert!(gate.check().is_err());
        std::fs::remove_file(&file).unwrap();
        assert!(gate.check().is_ok(), "it is looked for each time");
        gate.opens().await;
    }
    let _ = std::fs::remove_dir_all(&dir);
}
