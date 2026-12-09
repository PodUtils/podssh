//! One `SSH_AUTH_SOCK` for each kept login shell (T-1166), with russh's
//! client over pipes in memory: a client that asks agent forwarding and
//! opens a login shell on a pty gets a socket whose requests reach its
//! stand-in agent; after a detach, a new client that asks agent forwarding
//! is the one answered at the same path; with none attached, or one that
//! asked no forwarding, a request gets SSH_AGENT_FAILURE at once. The test
//! reads the shell's `SSH_AUTH_SOCK` and connects to it itself, as serve
//! and the test share a host; it needs no `ssh-add`.

#![cfg(unix)]

mod kept_harness;
mod share_harness;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use kept_harness::server;
use podssh_ssh::russh::client::{self, ChannelOpenHandle, Msg, Session};
use podssh_ssh::russh::keys::{PrivateKey, PrivateKeyWithHashAlg};
use podssh_ssh::russh::{self, Channel, ChannelMsg, ChannelWriteHalf};
use podssh_ssh::server as serve;
use share_harness::{have_pty, key, Seen, Server, LIMIT};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::UnixStream;

/// SSH_AGENTC_REQUEST_IDENTITIES, SSH_AGENT_FAILURE, SSH_AGENT_IDENTITIES_ANSWER.
const REQUEST_IDENTITIES: u8 = 11;
const FAILURE: u8 = 5;
const IDENTITIES_ANSWER: u8 = 12;

/// How long an answer of the socket may take: it is at once, never a hang.
const ANSWER: Duration = Duration::from_secs(5);

/// A client whose stand-in agent lists `tag` keys (none are sent: only the
/// count), so the answer tells which client's agent served the request.
struct Agented {
    tag: u32,
    served: Arc<AtomicU32>,
}

impl client::Handler for Agented {
    type Error = russh::Error;

    async fn check_server_key(&mut self, _key: &russh::keys::PublicKeyOrCertificate) -> Result<bool, Self::Error> {
        Ok(true)
    }

    async fn server_channel_open_agent_forward(
        &mut self,
        channel: Channel<Msg>,
        reply: ChannelOpenHandle,
        _session: &mut Session,
    ) -> Result<(), Self::Error> {
        reply.accept().await;
        let (tag, served) = (self.tag, self.served.clone());
        tokio::spawn(async move {
            let mut stream = channel.into_stream();
            loop {
                let mut head = [0u8; 4];
                if stream.read_exact(&mut head).await.is_err() {
                    return;
                }
                let mut body = vec![0u8; u32::from_be_bytes(head) as usize];
                if stream.read_exact(&mut body).await.is_err() {
                    return;
                }
                let mut out = Vec::new();
                if body.first() == Some(&REQUEST_IDENTITIES) {
                    served.fetch_add(1, Ordering::SeqCst);
                    out.push(IDENTITIES_ANSWER);
                    out.extend_from_slice(&tag.to_be_bytes());
                } else {
                    out.push(FAILURE);
                }
                let mut frame = (out.len() as u32).to_be_bytes().to_vec();
                frame.extend_from_slice(&out);
                if stream.write_all(&frame).await.is_err() || stream.flush().await.is_err() {
                    return;
                }
            }
        });
        Ok(())
    }
}

/// A login shell of one client, and what it saw.
struct Shell {
    write: ChannelWriteHalf<client::Msg>,
    seen: Arc<Mutex<Seen>>,
    served: Arc<AtomicU32>,
    _handle: client::Handle<Agented>,
}

impl Shell {
    async fn until(&self, name: &str, what: impl Fn(&Seen) -> bool) {
        let waited = tokio::time::timeout(LIMIT, async {
            while !what(&self.seen.lock().unwrap()) {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await;
        assert!(waited.is_ok(), "no {name} in time: {:?}", self.seen.lock().unwrap());
    }
}

/// A login shell on a pty for `login`, after `asks` as `env` requests, with
/// agent forwarding asked when `forward`; the client's agent lists `tag` keys.
async fn shell(server: &Server, login: &PrivateKey, forward: bool, tag: u32, asks: &[(&str, &str)]) -> Shell {
    let (near, far) = tokio::io::duplex(1 << 22);
    let (keys, control) = (server.keys.clone(), server.control.clone());
    tokio::spawn(serve::serve_under(far, key(), keys, server.settings.clone(), control));
    let served = Arc::new(AtomicU32::new(0));
    let agent = Agented { tag, served: served.clone() };
    let mut handle = client::connect_stream(Arc::new(client::Config::default()), near, agent).await.unwrap();
    let signed = PrivateKeyWithHashAlg::new(Arc::new(login.clone()), None);
    assert!(handle.authenticate_publickey("user", signed).await.unwrap().success(), "the key logs in");
    let (mut read, write) = handle.channel_open_session().await.unwrap().split();
    let seen = Arc::new(Mutex::new(Seen::default()));
    let into = seen.clone();
    tokio::spawn(async move {
        while let Some(message) = read.wait().await {
            let mut seen = into.lock().unwrap();
            match message {
                ChannelMsg::Data { data } => seen.out.extend_from_slice(&data),
                ChannelMsg::ExtendedData { data, .. } => seen.err.extend_from_slice(&data),
                ChannelMsg::Success => seen.replies.push(true),
                ChannelMsg::Failure => seen.replies.push(false),
                ChannelMsg::ExitStatus { exit_status } => seen.status = Some(exit_status),
                ChannelMsg::Close => {
                    seen.closed = true;
                    break;
                }
                _ => {}
            }
        }
    });
    let mut replies = 2 + asks.len();
    if forward {
        write.agent_forward(true).await.unwrap();
        replies += 1;
    }
    write.request_pty(true, "vt100", 80, 24, 0, 0, &[]).await.unwrap();
    for (name, value) in asks {
        write.set_env(true, *name, *value).await.unwrap();
    }
    write.request_shell(true).await.unwrap();
    let shell = Shell { write, seen, served, _handle: handle };
    shell.until("each reply", |seen| seen.replies.len() >= replies).await;
    assert!(shell.seen.lock().unwrap().replies.iter().all(|ok| *ok), "{:?}", shell.seen.lock().unwrap());
    shell
}

/// The shell's `SSH_AUTH_SOCK`: the typed line holds `${`, so only the
/// shell's answer starts with a slash.
async fn socket(shell: &Shell) -> PathBuf {
    shell.write.data(&b"echo SOCK_${SSH_AUTH_SOCK}_END\r"[..]).await.unwrap();
    let find = |seen: &Seen| {
        let text = seen.text();
        text.split("SOCK_")
            .skip(1)
            .find(|rest| rest.starts_with('/') && rest.contains("_END"))
            .and_then(|rest| rest.split("_END").next().map(str::to_string))
    };
    shell.until("the socket's path", |seen| find(seen).is_some()).await;
    let path = PathBuf::from(find(&shell.seen.lock().unwrap()).unwrap());
    assert!(path.as_os_str().len() < 100, "a short path: {path:?}");
    path
}

/// The kept shell's `~d`: its reply, then the channel's close.
async fn detach(shell: &Shell, name: &str) {
    let before = shell.seen.lock().unwrap().replies.len();
    shell.write.set_env(true, "detach@podssh", name).await.unwrap();
    shell.until("the detach's reply", |seen| seen.replies.len() > before).await;
    assert!(shell.seen.lock().unwrap().replies[before], "the far end keeps the shell");
    shell.until("the channel's close", |seen| seen.closed).await;
}

/// One request of the agent protocol on the socket: the type of the answer
/// and the rest of it. A hang is a failure of the test.
async fn request(path: &Path) -> (u8, Vec<u8>) {
    let asked = tokio::time::timeout(ANSWER, async {
        let mut stream = UnixStream::connect(path).await.expect("the socket takes a connection");
        stream.write_all(&[0, 0, 0, 1, REQUEST_IDENTITIES]).await.unwrap();
        let mut head = [0u8; 4];
        stream.read_exact(&mut head).await.expect("an answer's head");
        let mut body = vec![0u8; u32::from_be_bytes(head) as usize];
        stream.read_exact(&mut body).await.expect("an answer's body");
        body
    })
    .await;
    let body = asked.expect("the socket answered at once, no hang");
    (body[0], body[1..].to_vec())
}

fn count(rest: &[u8]) -> u32 {
    u32::from_be_bytes(rest.try_into().expect("a u32 count"))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_socket_of_a_kept_shell_is_answered_by_the_client_that_has_it() {
    if !have_pty() {
        return;
    }
    let owner = key();
    let server = server(Duration::from_secs(600), &[&owner]);
    let first = shell(&server, &owner, true, 1, &[]).await;
    let path = socket(&first).await;
    let (kind, rest) = request(&path).await;
    assert_eq!((kind, count(&rest)), (IDENTITIES_ANSWER, 1), "the first client's agent answers");
    detach(&first, "agent").await;

    // A new client with -A has the shell: the same path, its agent.
    let second = shell(&server, &owner, true, 2, &[("attach@podssh", "agent")]).await;
    assert_eq!(socket(&second).await, path, "the socket belongs to the shell, not to a connection");
    let (kind, rest) = request(&path).await;
    assert_eq!((kind, count(&rest)), (IDENTITIES_ANSWER, 2), "the new client's agent answers");
    assert_eq!((first.served.load(Ordering::SeqCst), second.served.load(Ordering::SeqCst)), (1, 1));
    second.write.data(&b"exit 0\r"[..]).await.unwrap();
    second.until("the shell's end", |seen| seen.closed).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_socket_with_no_agent_attached_fails_at_once() {
    if !have_pty() {
        return;
    }
    let owner = key();
    let server = server(Duration::from_secs(600), &[&owner]);
    let first = shell(&server, &owner, true, 1, &[]).await;
    let path = socket(&first).await;
    detach(&first, "agent").await;
    let (kind, _) = request(&path).await;
    assert_eq!(kind, FAILURE, "no client is attached");

    // A client that asked no forwarding has the shell: still no agent.
    let bare = shell(&server, &owner, false, 2, &[("attach@podssh", "agent")]).await;
    let (kind, _) = request(&path).await;
    assert_eq!(kind, FAILURE, "the attached client gave no agent");
    assert_eq!((first.served.load(Ordering::SeqCst), bare.served.load(Ordering::SeqCst)), (0, 0));
    detach(&bare, "agent").await;

    // And one with -A after it is the operator again.
    let third = shell(&server, &owner, true, 3, &[("attach@podssh", "agent")]).await;
    let (kind, rest) = request(&path).await;
    assert_eq!((kind, count(&rest)), (IDENTITIES_ANSWER, 3));
    third.write.data(&b"exit 0\r"[..]).await.unwrap();
    third.until("the shell's end", |seen| seen.closed).await;
}
