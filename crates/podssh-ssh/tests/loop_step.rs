//! The step that the SSH session's loop awaits in (T-780, podssh's patch of
//! russh, `russh::client::Step`). A server of this process floods a channel
//! that the client does not read. With data alone the loop goes on, as what
//! waits unread is bounded by the window; with a request behind each message
//! of data, which no window bounds, it waits on the channel's full queue and
//! reads nothing of its stream, and its step must say so. Once the client
//! reads the channel, the loop goes back to its select.

use std::sync::Arc;
use std::time::Duration;

use podssh_ssh::run::connect_hops;
use podssh_ssh::{Agent, Hop, Log, LogLevel, Options, StrictHostKeyChecking};
use russh::keys::{Algorithm, PrivateKey};
use russh::server::{self, Auth, Msg as ServerMsg, Session as ServerSession};
use russh::{Channel, ChannelId, ChannelMsg};

/// The flood: more chunks than a channel's queue and its window hold.
const CHUNK: usize = 16 << 10;
const CHUNKS: usize = 2000;

/// Answers the exec `data` with data alone, any other with requests too.
#[derive(Default)]
struct Flood {
    channels: std::collections::HashMap<ChannelId, Channel<ServerMsg>>,
}

impl server::Handler for Flood {
    type Error = russh::Error;

    async fn auth_none(&mut self, _user: &str) -> Result<Auth, Self::Error> {
        Ok(Auth::Accept)
    }

    async fn channel_open_session(
        &mut self,
        channel: Channel<ServerMsg>,
        reply: server::ChannelOpenHandle,
        _session: &mut ServerSession,
    ) -> Result<(), Self::Error> {
        self.channels.insert(channel.id(), channel);
        reply.accept().await;
        Ok(())
    }

    async fn exec_request(
        &mut self,
        channel: ChannelId,
        command: &[u8],
        session: &mut ServerSession,
    ) -> Result<(), Self::Error> {
        session.channel_success(channel)?;
        let Some(mut to) = self.channels.remove(&channel) else { return Ok(()) };
        if command == b"data" {
            // The channel waits for its own window: data past it, given to the
            // session's handle, would hold this server's other channels.
            tokio::spawn(async move {
                let chunk = vec![b'x'; CHUNK];
                for _ in 0..CHUNKS {
                    if to.data(&chunk[..]).await.is_err() {
                        return;
                    }
                }
                while to.wait().await.is_some() {}
            });
            return Ok(());
        }
        let handle = session.handle();
        // Small beside the requests, so that the queue fills before the window.
        let chunk = 1 << 10;
        tokio::spawn(async move {
            // With the exec's answer, two messages stand before the pairs of
            // data and a request: the message that finds the queue of 100 full
            // is then one of data.
            if handle.exit_status_request(channel, 0).await.is_err() {
                return;
            }
            for _ in 0..CHUNKS {
                if handle.data(channel, vec![b'x'; chunk]).await.is_err() {
                    return;
                }
                if handle.exit_status_request(channel, 0).await.is_err() {
                    return;
                }
            }
        });
        Ok(())
    }
}

fn options() -> Options {
    let hop = Hop { user: Some("podtest".into()), host: "flood.test".into(), port: 22, tls: false };
    let mut opts = Options::new(hop, "podtest".to_string());
    opts.connect_timeout = Duration::from_secs(10);
    opts.agent = Agent::Off;
    opts.batch_mode = true;
    opts.identities_only = true;
    opts.strict_host_key_checking = StrictHostKeyChecking::No;
    opts.log_level = LogLevel::Quiet;
    // Each server here has a key of its own, under one name.
    opts.user_known_hosts = Vec::new();
    opts
}

/// The step after `within`, polled each 50 ms until `done` says it is the one.
async fn step_until(
    step: &russh::client::Step,
    within: Duration,
    done: impl Fn(Option<&'static str>) -> bool,
) -> Option<&'static str> {
    let deadline = tokio::time::Instant::now() + within;
    loop {
        let now = step.now().map(|s| s.what);
        if done(now) || tokio::time::Instant::now() >= deadline {
            return now;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// podssh's client, logged in to a server that floods.
async fn logged_in() -> Vec<podssh_ssh::Connection> {
    let (client_end, server_end) = tokio::io::duplex(1 << 16);
    let mut config = server::Config::default();
    config.keys.push(PrivateKey::random(&mut rand::rng(), Algorithm::Ed25519).expect("a host key"));
    let config = Arc::new(config);
    tokio::spawn(async move {
        if let Ok(session) = server::run_stream(config, server_end, Flood::default()).await {
            let _ = session.await;
        }
    });
    let log = Arc::new(Log::new(LogLevel::Quiet));
    tokio::time::timeout(Duration::from_secs(30), connect_hops(client_end, &options(), &log))
        .await
        .expect("logged in within 30 s")
        .expect("logged in to the stand-in")
}

/// Data that nobody reads fills its own window, and no more: the loop reads
/// on, and another channel of the connection opens and runs.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn data_that_nobody_reads_does_not_hold_the_loop() {
    let handles = logged_in().await;
    let handle = handles.last().expect("the destination");
    let unread = handle.channel_open_session().await.expect("a session channel");
    unread.exec(true, "data").await.expect("the exec sent");
    let beside = async {
        let mut channel = handle.channel_open_session().await.expect("a second channel");
        channel.exec(true, "data").await.expect("the exec sent");
        let mut read = 0usize;
        while read < CHUNKS * CHUNK {
            match channel.wait().await {
                Some(ChannelMsg::Data { data }) => read += data.len(),
                Some(_) => {}
                None => panic!("the channel ended after {read} bytes"),
            }
        }
    };
    tokio::time::timeout(Duration::from_secs(60), beside).await.expect("the whole flood beside an unread channel");
    podssh_ssh::run::disconnect_all(&handles).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_channel_that_nobody_reads_holds_the_loop_in_its_queue() {
    let handles = logged_in().await;
    let handle = handles.last().expect("the destination");
    let step = handle.step();
    // The server's messages behind the login may still be read.
    let idle = step_until(&step, Duration::from_secs(20), |now| now.is_none()).await;
    assert_eq!(idle, None, "a loop in its select is in no step");
    let mut channel = handle.channel_open_session().await.expect("a session channel");
    channel.exec(true, "flood").await.expect("the exec sent");

    // Nobody reads the channel: the loop waits on its full queue.
    let queue = "the queue of a channel, with its CHANNEL_DATA";
    let held = step_until(&step, Duration::from_secs(20), |now| now == Some(queue)).await;
    assert_eq!(held, Some(queue), "the loop is held in the channel's queue");
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(step.now().map(|s| s.what), Some(queue), "and stays there while nobody reads");
    assert_eq!(step.now().and_then(|s| s.channel), Some(channel.id()), "the step names the channel that nobody reads");

    // The channel read: the loop leaves the queue.
    let mut read = 0usize;
    let left = tokio::time::timeout(Duration::from_secs(20), async {
        while read < 64 * CHUNK {
            match channel.wait().await {
                Some(ChannelMsg::Data { data }) => read += data.len(),
                Some(_) => {}
                None => break,
            }
        }
    })
    .await;
    assert!(left.is_ok(), "the channel gave {read} bytes within 20 s");
    assert!(read >= 64 * CHUNK, "the channel gave {read} bytes");
    podssh_ssh::run::disconnect_all(&handles).await;
}
