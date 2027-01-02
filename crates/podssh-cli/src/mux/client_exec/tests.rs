//! What a client of `exec` may say of its command, in each order of events.

use super::exchange::exchange;
use super::frame::Frames;
use super::term::CHUNK;
use super::*;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

/// A command that ends with its input unread ran once: the broken write of
/// that input is no reason to send it again.
#[tokio::test]
async fn a_command_that_ends_before_its_input_is_not_sent_again() {
    let dir = std::env::temp_dir().join(format!("podssh-mux-once-{:016x}", rand::random::<u64>()));
    podssh_relay::cache::private_dir(&dir).unwrap();
    let path = dir.join("s").to_str().unwrap().to_string();
    let engine = tokio::net::UnixListener::bind(&path).unwrap();
    let ran = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let count = ran.clone();
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = engine.accept().await {
            count.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            let _ = stream.read(&mut [0; 64]).await;
            let end = Ended { code: 7, signal: None, lost: false, why: None };
            let reply = frame::ok(serde_json::Map::new());
            for (kind, body) in [(Kind::Sent, vec![]), (Kind::Reply, reply), (Kind::Exit, end.encode(true))] {
                frame::write(&mut stream, kind, &body).await.unwrap();
            }
        }
    });
    // More than a socket holds: the write breaks in its middle.
    let mut kept = Some([frame::encode(Kind::Request, b"{}"), vec![0; 3 << 20]].concat());
    let (tell, _events) = mpsc::channel(16);
    let mut patience = Patience::new("box1", None);
    let end = attempt(&Found::At(path), &mut patience, "box1", &mut None, &mut kept, &mut Keys::none(), &tell).await;
    let end = end.map_err(|end| end.line).expect("it was sent, and is over");
    assert_eq!((end.ended.code, end.sent, kept.is_none()), (7, true, true), "{:?}", end.line);
    assert_eq!(ran.load(std::sync::atomic::Ordering::SeqCst), 1);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Output is evidence of execution even if the peer omitted its send marker.
#[tokio::test]
async fn output_before_the_reply_never_allows_replay() {
    let dir = std::env::temp_dir().join(format!("podssh-mux-output-{:016x}", rand::random::<u64>()));
    podssh_relay::cache::private_dir(&dir).unwrap();
    let path = dir.join("s");
    let listener = tokio::net::UnixListener::bind(&path).unwrap();
    let peer = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        Frames::default().next(&mut stream).await.unwrap().unwrap();
        frame::write(&mut stream, Kind::Stdout, b"done").await.unwrap();
    });
    let mut kept = Some(frame::encode(Kind::Request, b"{}"));
    let (tell, _events) = mpsc::channel(4);
    let at = Found::At(path.to_str().unwrap().into());
    let mut patience = Patience::new("box", Some(Duration::from_secs(2)));
    let result = attempt(&at, &mut patience, "box", &mut None, &mut kept, &mut Keys::none(), &tell).await;
    peer.await.unwrap();
    std::fs::remove_dir_all(dir).unwrap();
    let end = result.map_err(|retry| retry.line).expect("an uncertain result is final");
    assert!(end.sent && end.ended.lost);
    assert_eq!(end.ended.why.unwrap().kind, outcome::UNKNOWN);
}

#[tokio::test(start_paused = true)]
async fn an_expired_budget_sends_no_request() {
    let (socket, mut peer) = tokio::io::duplex(1024);
    let at = Found::At("mux".into());
    let (tell, _events) = mpsc::channel(4);
    let mut kept = Some(frame::encode(Kind::Request, b"{}"));
    let mut patience = Patience::for_exec("box", Some(Duration::from_secs(1)));
    tokio::time::advance(Duration::from_secs(1)).await;
    let result =
        exchange(Box::new(socket), &at, &mut patience, "box", &mut None, &mut kept, &mut Keys::none(), &tell).await;
    let end = result.map_err(|retry| retry.line).expect("final timeout");
    let received = Frames::default().next(&mut peer).await.unwrap();
    assert_eq!((received, end.sent, end.ended.code), (None, false, 75));
}

/// The request reached the mux. Its send marker could be in flight when
/// the deadline expires, so the caller cannot certify non-delivery.
#[tokio::test]
async fn silence_after_submission_is_unknown() {
    let dir = std::env::temp_dir().join(format!("podssh-mux-late-{:016x}", rand::random::<u64>()));
    podssh_relay::cache::private_dir(&dir).unwrap();
    let path = dir.join("s");
    let listener = tokio::net::UnixListener::bind(&path).unwrap();
    let peer = async {
        let (mut stream, _) = listener.accept().await.unwrap();
        assert!(Frames::default().next(&mut stream).await.unwrap().is_some());
        stream.read(&mut [0]).await.unwrap()
    };
    let at = Found::At(path.to_str().unwrap().into());
    let (tell, _events) = mpsc::channel(4);
    let mut kept = Some(frame::encode(Kind::Request, b"{}"));
    let mut patience = Patience::new("box", Some(Duration::ZERO));
    let mut input = None;
    let mut keys = Keys::none();
    let ask = attempt(&at, &mut patience, "box", &mut input, &mut kept, &mut keys, &tell);
    let (result, eof) = tokio::join!(ask, peer);
    std::fs::remove_dir_all(dir).unwrap();
    assert_eq!(eof, 0);
    let end = result.map_err(|retry| retry.line).expect("no replay after submission");
    assert!(end.sent);
    assert_eq!(end.ended.why.unwrap().kind, outcome::UNKNOWN);
}

/// What the engine does after the words of a row.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Then {
    /// It is killed, as is its end of the stream.
    Ends,
    /// The same in the middle of a word, as a pipe of Windows can end.
    Breaks,
    /// It stands still.
    Silent,
    /// It waits for the client's answer, then it is killed.
    HearsGoAndEnds,
    HearsGoAndStands,
    /// It hears it, and refuses all the same: the lock file came.
    HearsGoAndRefuses,
}

/// A client may say that nothing ran until it wrote its answer, whatever became
/// of the engine, and not a moment longer. An engine that never asked for one
/// is of an older podssh: its command may have gone with the request.
#[tokio::test(start_paused = true)]
async fn nothing_ran_until_the_answer_was_written() {
    use Kind::{Asks, Message, Sent};
    use Then::*;
    #[rustfmt::skip]
    let rows: [(&[Kind], Then, bool, i32, &str); 13] = [
        (&[Asks], Ends, false, 255, "not_running"),
        (&[Asks, Message], Ends, false, 255, "not_running"),
        (&[Asks], Breaks, false, 255, "not_running"),
        (&[Asks], Silent, false, 75, "no_answer"),
        (&[Asks, Message], Silent, false, 75, "no_answer"),
        (&[Asks, Sent], HearsGoAndEnds, true, 255, "connection_lost"),
        (&[Asks, Sent], HearsGoAndStands, true, 255, "no_answer"),
        (&[Asks, Sent], HearsGoAndRefuses, false, 77, "locked"),
        // Of an older podssh.
        (&[], Silent, true, 255, "no_answer"),
        (&[Message], Silent, true, 255, "no_answer"),
        (&[], Breaks, true, 255, "connection_lost"),
        (&[Sent], Ends, true, 255, "connection_lost"),
        (&[Sent], Silent, true, 255, "no_answer"),
    ];
    for (words, then, sent, code, why) in rows {
        let (near, mut far) = tokio::io::duplex(1 << 16);
        let engine = tokio::spawn(async move {
            let mut frames = Frames::default();
            assert_eq!(frames.next(&mut far).await.unwrap().unwrap().0, Kind::Request);
            for word in words {
                frame::write(&mut far, *word, b"").await.unwrap();
            }
            if matches!(then, HearsGoAndEnds | HearsGoAndStands | HearsGoAndRefuses) {
                assert_eq!(frames.next(&mut far).await.unwrap().unwrap().0, Kind::Go);
            }
            if then == HearsGoAndRefuses {
                let why = Why::new("locked", "locked", "refused");
                frame::write(&mut far, Kind::Reply, &frame::refused(77, &why)).await.unwrap();
            }
            if then == Breaks {
                far.write_all(&[Kind::Message as u8, 0]).await.unwrap();
            }
            if !matches!(then, Ends | Breaks | HearsGoAndEnds) {
                // No other word comes, and no answer to what was not asked.
                assert!(!matches!(frames.next(&mut far).await, Ok(Some(_))));
            }
        });
        let (tell, _events) = mpsc::channel(16);
        let mut kept = Some(frame::encode(Kind::Request, b"{}"));
        let mut patience = Patience::for_exec("box", Some(Duration::from_secs(5)));
        let at = Found::At("mux".into());
        let got =
            exchange(Box::new(near), &at, &mut patience, "box", &mut None, &mut kept, &mut Keys::none(), &tell).await;
        // Only what surely did not run is tried again.
        let again = got.is_err();
        let end = got.unwrap_or_else(|end| *end);
        let is = (end.sent, end.ended.code, end.ended.why.unwrap().code);
        assert_eq!(is, (sent, code, why.to_string()), "{words:?} {then:?}");
        assert_eq!(again, matches!(then, Ends | Breaks) && !sent, "{words:?} {then:?}");
        assert!(kept.is_some() || !again, "{words:?} {then:?}: nothing is left to send again");
        engine.await.unwrap();
    }
}

/// The limit is for the wait until a command is sent: one that runs has the time
/// that it takes, says nothing meanwhile, and nobody calls its mux silent.
#[tokio::test(start_paused = true)]
async fn a_command_that_runs_has_no_limit() {
    for (asks, within) in [(true, Some(1)), (true, Some(5)), (true, None), (false, Some(1))] {
        let (near, mut far) = tokio::io::duplex(1 << 16);
        let engine = async {
            let mut frames = Frames::default();
            frames.next(&mut far).await.unwrap().unwrap();
            if asks {
                frame::write(&mut far, Kind::Asks, b"").await.unwrap();
            }
            frame::write(&mut far, Kind::Sent, b"").await.unwrap();
            if asks {
                assert_eq!(frames.next(&mut far).await.unwrap().unwrap().0, Kind::Go);
            }
            // The server's yes comes late, and the command says nothing long.
            tokio::time::sleep(Duration::from_secs(4)).await;
            frame::write(&mut far, Kind::Reply, &frame::ok(serde_json::Map::new())).await.unwrap();
            tokio::time::sleep(Duration::from_secs(900)).await;
            let end = Ended { code: 7, signal: None, lost: false, why: None };
            frame::write(&mut far, Kind::Exit, &end.encode(true)).await.unwrap();
        };
        let (tell, mut events) = mpsc::channel(16);
        let mut kept = Some(frame::encode(Kind::Request, b"{}"));
        let mut patience = Patience::for_exec("box", within.map(Duration::from_secs));
        let (at, mut input) = (Found::At("mux".into()), None);
        let mut keys = Keys::none();
        let client = exchange(Box::new(near), &at, &mut patience, "box", &mut input, &mut kept, &mut keys, &tell);
        let (got, ()) = tokio::join!(client, engine);
        let end = got.map_err(|end| end.line).expect("it ran");
        assert_eq!((end.sent, end.ended.code, end.line), (true, 7, None), "{asks} {within:?}");
        drop(tell);
        while let Some(event) = events.recv().await {
            assert!(!matches!(event, Event::Said(_)), "{asks} {within:?}: a line for nothing");
        }
    }
}

/// An invitation to send is not submission while stdin fills the writer.
#[tokio::test(start_paused = true)]
async fn a_blocked_answer_keeps_the_send_deadline() {
    let (near, mut far) = tokio::io::duplex(16);
    let (feed, rx) = mpsc::channel(1);
    feed.send(vec![0; CHUNK]).await.unwrap();
    let mut input = Some(rx);
    let mut kept = Some(frame::encode(Kind::Request, b"{}"));
    let (tell, _events) = mpsc::channel(16);
    let mut patience = Patience::for_exec("mux", Some(Duration::from_secs(1)));
    let mut keys = Keys::none();
    let at = Found::At("mux".into());
    let engine = async {
        Frames::default().next(&mut far).await.unwrap().unwrap();
        far.read_exact(&mut [0]).await.unwrap();
        frame::write(&mut far, Kind::Asks, b"").await.unwrap();
        frame::write(&mut far, Kind::Sent, b"").await.unwrap();
    };
    let client = exchange(Box::new(near), &at, &mut patience, "mux", &mut input, &mut kept, &mut keys, &tell);
    let (end, ()) = tokio::join!(tokio::time::timeout(Duration::from_secs(2), client), engine);
    let end = end.expect("still waiting to write Go").unwrap_or_else(|retry| *retry);
    assert_eq!((end.sent, end.ended.code), (false, 75));
}

/// An engine of an older podssh has the whole wait for itself, and says at its
/// end that nothing was sent: the client is there to hear it.
#[tokio::test(start_paused = true)]
async fn an_older_engine_is_heard_out() {
    let (near, mut far) = tokio::io::duplex(1 << 16);
    let engine = async {
        Frames::default().next(&mut far).await.unwrap().unwrap();
        tokio::time::sleep(Duration::from_secs(5)).await;
        let why = Why::new("not sent", "sessions_full", "retry");
        frame::write(&mut far, Kind::Reply, &frame::refused(75, &why)).await.unwrap();
    };
    let (tell, _events) = mpsc::channel(16);
    let mut kept = Some(frame::encode(Kind::Request, b"{}"));
    let mut patience = Patience::for_exec("box", Some(Duration::from_secs(5)));
    let (at, mut input) = (Found::At("mux".into()), None);
    let mut keys = Keys::none();
    let client = exchange(Box::new(near), &at, &mut patience, "box", &mut input, &mut kept, &mut keys, &tell);
    let (got, ()) = tokio::join!(client, engine);
    let end = got.map_err(|end| end.line).expect("it said so");
    assert_eq!((end.sent, end.ended.code), (false, 75));
}

/// An engine that is killed before the answer leaves the next try what is left
/// of the wait.
#[tokio::test(start_paused = true)]
async fn the_next_try_has_the_rest_of_the_wait() {
    let mut patience = Patience::for_exec("box", Some(Duration::from_secs(5)));
    patience.unbounded();
    tokio::time::advance(Duration::from_secs(4)).await;
    patience.bounded_again();
    assert!(patience.lasts());
    tokio::time::advance(Duration::from_secs(1)).await;
    assert!(!patience.lasts());
}

/// The time is over at the very word that the command can go: the client keeps
/// its answer back, and may say that nothing ran.
#[tokio::test(start_paused = true)]
async fn an_answer_is_not_given_past_the_time() {
    let (near, mut far) = tokio::io::duplex(1 << 16);
    let engine = async {
        let mut frames = Frames::default();
        frames.next(&mut far).await.unwrap().unwrap();
        frame::write(&mut far, Kind::Asks, b"").await.unwrap();
        // The client finds both at once.
        frame::write(&mut far, Kind::Sent, b"").await.unwrap();
        tokio::time::advance(Duration::from_secs(5)).await;
        frames.next(&mut far).await.unwrap()
    };
    let (tell, _events) = mpsc::channel(16);
    let mut kept = Some(frame::encode(Kind::Request, b"{}"));
    let mut patience = Patience::for_exec("box", Some(Duration::from_secs(5)));
    let (at, mut input) = (Found::At("mux".into()), None);
    let mut keys = Keys::none();
    let client = exchange(Box::new(near), &at, &mut patience, "box", &mut input, &mut kept, &mut keys, &tell);
    let (got, heard) = tokio::join!(client, engine);
    let end = got.map_err(|end| end.line).expect("its time is over");
    assert_eq!((end.sent, end.ended.code, heard), (false, 75, None));
}

/// Much input waits for the answer: the engine finds that behind a bounded
/// piece of it, and the rest follows in its order.
#[tokio::test]
async fn the_answer_comes_soon_behind_the_input_and_loses_none_of_it() {
    let (near, mut far) = tokio::io::duplex(8 << 20);
    let engine = async {
        let mut frames = Frames::default();
        frames.next(&mut far).await.unwrap().unwrap();
        frame::write(&mut far, Kind::Asks, b"").await.unwrap();
        // It has all the time that it wants to send more than it should.
        tokio::time::sleep(Duration::from_millis(300)).await;
        frame::write(&mut far, Kind::Sent, b"").await.unwrap();
        let (mut before, mut all, mut gone) = (0, Vec::new(), false);
        loop {
            match frames.next(&mut far).await.unwrap().unwrap() {
                (Kind::Stdin, data) => all.extend(data),
                (Kind::Go, _) => (before, gone) = (all.len(), true),
                (Kind::StdinEof, _) => break,
                other => panic!("{other:?}"),
            }
        }
        assert!(gone);
        frame::write(&mut far, Kind::Reply, &frame::ok(serde_json::Map::new())).await.unwrap();
        let end = Ended { code: 3, signal: None, lost: false, why: None };
        frame::write(&mut far, Kind::Exit, &end.encode(true)).await.unwrap();
        (before, all)
    };
    let (give, pieces) = mpsc::channel(4);
    let data: Vec<u8> = (0..3_000_000u32).map(|n| (n % 251) as u8).collect();
    let want = data.clone();
    tokio::spawn(async move {
        for piece in data.chunks(CHUNK) {
            give.send(piece.to_vec()).await.unwrap();
        }
    });
    let (tell, _events) = mpsc::channel(16);
    let mut kept = Some(frame::encode(Kind::Request, b"{}"));
    let (at, mut input, mut patience) = (Found::At("mux".into()), Some(pieces), Patience::new("box", None));
    let mut keys = Keys::none();
    let client = exchange(Box::new(near), &at, &mut patience, "box", &mut input, &mut kept, &mut keys, &tell);
    let (got, (before, all)) = tokio::join!(client, engine);
    let end = got.map_err(|end| end.line).expect("it ran");
    assert_eq!((end.sent, end.ended.code, all == want), (true, 3, true));
    assert!((1..256 * 1024).contains(&before), "{before} bytes ahead of the answer");
}

/// A signal ends a session on a terminal also where the engine says in one
/// breath that it runs and that it has no pty, and where the host takes no more
/// input: the signals are caught then, and nothing else would end it.
#[tokio::test]
async fn a_signal_ends_a_session_whatever_the_engine_does() {
    let at = Found::At("mux".into());
    for round in 0..40 {
        let full = round % 2 == 1;
        let (socket, mut peer) = tokio::io::duplex(4096);
        let (tell, mut events) = mpsc::channel(16);
        let (typed, keys_in) = mpsc::channel(4);
        let mut input = Some(keys_in);
        let mut kept = Some(frame::encode(Kind::Request, b"{}"));
        let mut keys = Keys::none();
        keys.local = true;
        let mut patience = Patience::new("box1", None);
        let ask = exchange(Box::new(socket), &at, &mut patience, "box1", &mut input, &mut kept, &mut keys, &tell);
        let other = async {
            Frames::default().next(&mut peer).await.unwrap().unwrap();
            let reply = frame::encode(Kind::Reply, &frame::ok(serde_json::Map::new()));
            let words = [frame::encode(Kind::Sent, &[]), reply, frame::encode(Kind::NoPty, &[])];
            peer.write_all(&words.concat()).await.unwrap();
            while !matches!(events.recv().await.unwrap(), Event::NoPty) {}
            if full {
                typed.send(vec![b'x'; 64 * 1024]).await.unwrap();
                // Its first bytes are here, and the rest waits for ever.
                peer.read_exact(&mut [0; 64]).await.unwrap();
            }
            // SAFETY: the session caught it before it said that it runs.
            unsafe { libc::raise(libc::SIGTERM) };
            std::future::pending::<()>().await
        };
        let ended = tokio::time::timeout(Duration::from_secs(10), async {
            tokio::select! {
                end = ask => end,
                () = other => unreachable!(),
            }
        });
        let end = ended.await.unwrap_or_else(|_| panic!("round {round}: the signal is lost"));
        let end = end.map_err(|end| end.line).expect("it was sent");
        assert!(end.killed && end.sent, "round {round}: {:?}", end.line);
    }
}

#[tokio::test]
async fn cancellation_with_an_unanswered_request_is_unknown() {
    let (near, mut far) = tokio::io::duplex(1024);
    let at = Found::At(String::new());
    let mut patience = Patience::new("machine", None);
    let mut input = None;
    let mut kept = Some(frame::encode(Kind::Request, b"{}"));
    let (tell, _events) = mpsc::channel(1);
    let (progress, mut keys) = (std::cell::Cell::new(false), Keys::none());
    let client = exchange::tracked(
        Box::new(near),
        &at,
        &mut patience,
        "machine",
        &mut input,
        &mut kept,
        &mut keys,
        &tell,
        &progress,
    );
    let received = async {
        assert_eq!(Frames::default().next(&mut far).await.unwrap().unwrap().0, Kind::Request);
        assert!(progress.get());
    };
    tokio::select! { _ = received => {}, _ = client => panic!("no reply") }
}
