//! A channel whose window opens as its reader takes the data
//! (`Channel::window_on_read`, podssh's patch of russh's client), against a
//! stock sshd: a reader of `yes` that stops holds its own channel alone, and
//! `true` runs beside it as fast as with no such reader; a copy to a reader
//! that keeps up is as fast as on a channel that is not marked, over a round
//! trip of 290 ms, so its window grows with the path as before.

#![cfg(unix)]

mod warm_kit;

use std::time::{Duration, Instant};

use podssh_ssh::io::beside::{self, beside, Backlog};
use podssh_ssh::pace::road::DIRECT_CAP;
use podssh_ssh::russh::ChannelMsg;
use podssh_ssh::Connection;
use warm_kit::{middle, Sshd};

async fn within<T>(secs: u64, what: &str, work: impl std::future::Future<Output = T>) -> T {
    match tokio::time::timeout(Duration::from_secs(secs), work).await {
        Ok(out) => out,
        Err(_) => panic!("{what} took more than {secs} s"),
    }
}

/// The middle time of 60 runs of `true` on `conn`, one after another.
async fn sixty(conn: &Connection) -> Duration {
    let mut times = Vec::new();
    for n in 0..60 {
        let began = Instant::now();
        let run = async {
            let mut channel = conn.channel_open_session().await.expect("a session");
            channel.exec(true, "true").await.expect("sent");
            let mut status = None;
            while let Some(message) = channel.wait().await {
                if let ChannelMsg::ExitStatus { exit_status } = message {
                    status = Some(exit_status);
                }
            }
            assert_eq!(status, Some(0));
        };
        within(10, &format!("run {n} of true"), run).await;
        times.push(began.elapsed());
    }
    middle(&mut times)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_reader_that_stops_holds_no_other_channel() {
    let Some(sshd) = Sshd::start("stopped", "") else { return };
    let conn = sshd.connect(None).await;
    let alone = sixty(&conn).await;

    let channel = conn.channel_open_session().await.expect("a session");
    let taken = channel.window_on_read();
    channel.exec(true, "yes").await.expect("sent");
    let (mut read, write) = channel.split();
    let mut aside = Backlog::with_most(DIRECT_CAP as usize);
    // It reads 4 MiB, so that the window is the path's, then stops, as a
    // pump does whose write waits.
    let mut got = 0;
    while got < 4 << 20 {
        if let Some(ChannelMsg::Data { data }) = beside::next(&mut read, &mut aside).await {
            taken.took(data.len());
            got += data.len();
        }
    }
    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    let reader = tokio::spawn(async move {
        let _ = beside(stopped, &mut read, &mut aside, &|| {}).await;
        // It goes on: what waited is there, in order, and more comes.
        let mut after = Vec::new();
        while after.len() < 40 << 20 {
            match beside::next(&mut read, &mut aside).await {
                Some(ChannelMsg::Data { data }) => {
                    taken.took(data.len());
                    after.extend_from_slice(&data);
                }
                Some(_) => {}
                None => break,
            }
        }
        after
    });
    tokio::time::sleep(Duration::from_millis(500)).await;
    let beside_it = sixty(&conn).await;
    eprintln!("true: {alone:?} alone, {beside_it:?} beside a reader that stopped");
    assert!(beside_it < alone * 2 + Duration::from_millis(5), "{alone:?} alone, {beside_it:?} beside it");
    stop.send(()).expect("the reader waits");
    let after = within(30, "the rest of yes", reader).await.expect("the reader ended");
    assert!(after.len() >= 40 << 20, "the window opened again: {} bytes", after.len());
    assert!(after.as_chunks::<2>().0.iter().all(|two| two[..] == after[..2]), "no byte lost or out of order");
    let _ = write.close().await;
}

/// The time of `bytes` from the far side, on a marked channel or not.
async fn copy(conn: &Connection, bytes: usize, marked: bool) -> Duration {
    let mut channel = conn.channel_open_session().await.expect("a session");
    let taken = marked.then(|| channel.window_on_read());
    let began = Instant::now();
    channel.exec(true, format!("head -c {bytes} /dev/zero")).await.expect("sent");
    let mut got = 0;
    while let Some(message) = channel.wait().await {
        if let ChannelMsg::Data { data } = message {
            got += data.len();
            if let Some(taken) = &taken {
                taken.took(data.len());
            }
        }
    }
    assert_eq!(got, bytes);
    began.elapsed()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_copy_over_a_long_path_is_as_fast_on_a_marked_channel() {
    let Some(sshd) = Sshd::start("copy", "") else { return };
    // One copy varies by a third from run to run, as the path's measures
    // meet its windows: the best of three each.
    let mut best = [Duration::MAX; 2];
    for marked in [false, true, false, true, false, true] {
        // A connection each: the path's measures start afresh.
        let conn = sshd.connect(Some(Duration::from_millis(145))).await;
        let took = within(120, "48 MB", copy(&conn, 48 << 20, marked)).await;
        let best = &mut best[usize::from(marked)];
        *best = took.min(*best);
    }
    eprintln!("48 MB at 290 ms: {:?} before, {:?} on a marked channel", best[0], best[1]);
    assert!(best[1] < best[0].mul_f64(1.25) + Duration::from_millis(300), "{best:?}");
}
