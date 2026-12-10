//! A login with no key by the caller's end-to-end channel (T-1228), with
//! russh's client over pipes in memory: where the channel grants it, `none`
//! logs in, said with whom and by what, and a command runs; where it does
//! not, `none` is refused and a key that no line lists is refused with the
//! channel's words, while a listed key still logs in; a connection with no
//! channel refuses `none` as before; and with no key at all, only a
//! connection with a channel is served. A refusal by the net with no key is
//! said at the node, and the client is told what its caller allows, as the
//! banner of the login, no more (T-1279).

#![cfg(unix)]

use std::ffi::OsString;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use podssh_ssh::keygen::{self, KeyKind};
use podssh_ssh::russh::keys::{PrivateKey, PrivateKeyWithHashAlg};
use podssh_ssh::russh::{self, client, ChannelMsg};
use podssh_ssh::server::{self, Authorized, ByChannel, Control, Granted, Keys, Refusal, Say, Settings};

/// A bound on each wait.
const LIMIT: Duration = Duration::from_secs(30);

fn key() -> PrivateKey {
    keygen::generate(KeyKind::Ed25519, "test").unwrap()
}

/// The server's settings, its lines kept in `said`.
fn settings(said: &Arc<Mutex<Vec<String>>>) -> Arc<Settings> {
    let path = std::env::var_os("PATH").unwrap_or_else(|| "/usr/bin:/bin".into());
    let base: Vec<(OsString, OsString)> = vec![("PATH".into(), path)];
    let kept = said.clone();
    let say = Say(Arc::new(move |line: &str| kept.lock().unwrap().push(line.to_string())));
    Arc::new(Settings { base_env: Some(base), say: Some(say), ..Settings::default() })
}

/// The banners that the server sent.
#[derive(Clone, Default)]
struct Client(Arc<Mutex<Vec<String>>>);

impl client::Handler for Client {
    type Error = russh::Error;

    async fn auth_banner(&mut self, banner: &str, _session: &mut client::Session) -> Result<(), Self::Error> {
        self.0.lock().unwrap().push(banner.to_string());
        Ok(())
    }

    async fn check_server_key(&mut self, _key: &russh::keys::PublicKeyOrCertificate) -> Result<bool, Self::Error> {
        Ok(true)
    }
}

/// A channel that grants, or says why not.
fn channel(grants: bool) -> ByChannel {
    Arc::new(move || {
        if grants {
            let (key, who) = ("SHA256:member".to_string(), "the member laptop of the net home".to_string());
            Ok(Granted { key, who, by: "rule 1 of the net home's policy (serial 2): ... (deploys)".into() })
        } else {
            Err(Some(Refusal {
                why: "no rule ssh of the net home's policy (serial 2) lets laptop log in to lab".into(),
                told: Some("the net home has no rule ssh that lets laptop log in to lab with no key".into()),
            }))
        }
    })
}

type Served = (client::Handle<Client>, tokio::task::JoinHandle<Result<(), String>>);

/// One connection: the client's handle and the server's task.
async fn connect(keys: Keys, channel: Option<ByChannel>, said: &Arc<Mutex<Vec<String>>>) -> Served {
    connect_seen(keys, channel, said, Client::default()).await
}

/// The same, for a client that keeps the banners it is sent.
async fn connect_seen(keys: Keys, channel: Option<ByChannel>, said: &Arc<Mutex<Vec<String>>>, seen: Client) -> Served {
    let (near, far) = tokio::io::duplex(1 << 22);
    let control = Control::new();
    let served = match channel {
        Some(channel) => tokio::spawn(server::serve_by_channel(far, key(), keys, settings(said), control, channel)),
        None => tokio::spawn(server::serve_under(far, key(), keys, settings(said), control)),
    };
    let handle = client::connect_stream(Arc::new(client::Config::default()), near, seen).await.unwrap();
    (handle, served)
}

/// The output of `command` on a new channel of `handle`.
async fn output(handle: &client::Handle<Client>, command: &str) -> String {
    let mut channel = handle.channel_open_session().await.unwrap();
    channel.exec(true, command).await.unwrap();
    let mut out = Vec::new();
    let read = async {
        while let Some(message) = channel.wait().await {
            match message {
                ChannelMsg::Data { data } => out.extend_from_slice(&data),
                ChannelMsg::Eof | ChannelMsg::Close => break,
                _ => {}
            }
        }
    };
    tokio::time::timeout(LIMIT, read).await.expect("the command ends in time");
    String::from_utf8_lossy(&out).into_owned()
}

fn keys_of(login: &PrivateKey) -> Keys {
    let mut authorized = Authorized::new();
    authorized.add(login.public_key().key_data().clone());
    Keys::new(authorized)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_channel_that_grants_logs_in_with_no_key_and_one_that_does_not_is_said_at_the_key() {
    let listed = key();
    // Granted: `none` logs in, the line names the member and the rule.
    let said = Arc::new(Mutex::new(Vec::new()));
    let (mut handle, _served) = connect(keys_of(&listed), Some(channel(true)), &said).await;
    assert!(handle.authenticate_none("anyone").await.unwrap().success(), "granted by the channel");
    assert_eq!(output(&handle, "echo in").await, "in\n");
    let lines = said.lock().unwrap().join("\n");
    assert!(lines.contains("key SHA256:member: logged in with no key, as the member laptop"), "{lines}");
    assert!(lines.contains("(deploys)"), "the rule's note: {lines}");

    // Not granted: `none` is refused in silence, and a key that no line
    // lists is refused with the channel's words.
    let said = Arc::new(Mutex::new(Vec::new()));
    let (mut handle, _served) = connect(keys_of(&listed), Some(channel(false)), &said).await;
    assert!(!handle.authenticate_none("anyone").await.unwrap().success(), "a channel that does not grant");
    // The node says the refusal with the whole reason, once (T-1279).
    let lines = said.lock().unwrap().clone();
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(
        lines[0].starts_with("login with no key refused by the net: no rule ssh of the net home's policy (serial 2)")
    );
    let stranger = PrivateKeyWithHashAlg::new(Arc::new(key()), None);
    assert!(!handle.authenticate_publickey("anyone", stranger).await.unwrap().success());
    let lines = said.lock().unwrap().join("\n");
    assert!(lines.contains("not an authorized key; or by the net: no rule ssh"), "{lines}");
    // The listed key still logs in, as with no channel.
    let signed = PrivateKeyWithHashAlg::new(Arc::new(listed.clone()), None);
    assert!(handle.authenticate_publickey("anyone", signed).await.unwrap().success());

    // No channel: `none` is refused, as before T-1228.
    let said = Arc::new(Mutex::new(Vec::new()));
    let (mut handle, _served) = connect(keys_of(&listed), None, &said).await;
    assert!(!handle.authenticate_none("anyone").await.unwrap().success(), "no channel, no login with no key");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn with_no_key_only_a_connection_with_a_channel_is_served() {
    let said = Arc::new(Mutex::new(Vec::new()));
    let (mut handle, _served) = connect(Keys::new(Authorized::new()), Some(channel(true)), &said).await;
    assert!(handle.authenticate_none("anyone").await.unwrap().success(), "the channel is the way in");
    let (near, far) = tokio::io::duplex(1 << 16);
    let ended = server::serve_under(far, key(), Keys::new(Authorized::new()), settings(&said), Control::new()).await;
    assert_eq!(ended.unwrap_err(), "no authorized key: nobody could log in");
    drop(near);
}

/// What the client is told of a refusal by the net is the caller's `told`
/// and nothing of the node's reason; a grant or no `told` sends no banner,
/// and the node says the refusal at the first `none`.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_member_that_the_net_refuses_is_told_only_what_the_caller_allows() {
    let said = Arc::new(Mutex::new(Vec::new()));
    let seen = Client::default();
    let (mut handle, _served) = connect_seen(keys_of(&key()), Some(channel(false)), &said, seen.clone()).await;
    assert!(!handle.authenticate_none("anyone").await.unwrap().success());
    let banners = seen.0.lock().unwrap().join("");
    assert_eq!(banners, "the net home has no rule ssh that lets laptop log in to lab with no key\n");
    for node_only in ["serial", "policy"] {
        assert!(!banners.contains(node_only), "the node's reason leaked: {banners}");
    }
    assert!(said.lock().unwrap().iter().any(|l| l.contains("serial 2")), "the node has the whole reason");

    // Nothing told, nothing sent; the node still logs the whole reason.
    let silent: ByChannel = Arc::new(|| Err(Some(Refusal { why: "the net's document ended".into(), told: None })));
    let said = Arc::new(Mutex::new(Vec::new()));
    let seen = Client::default();
    let (mut handle, _served) = connect_seen(keys_of(&key()), Some(silent), &said, seen.clone()).await;
    assert!(!handle.authenticate_none("anyone").await.unwrap().success());
    assert!(seen.0.lock().unwrap().is_empty(), "no banner");
    assert_eq!(said.lock().unwrap().len(), 1);

    // A grant sends no banner, and a peer that is no member (Err(None)) none.
    let said = Arc::new(Mutex::new(Vec::new()));
    let seen = Client::default();
    let (mut handle, _served) = connect_seen(keys_of(&key()), Some(channel(true)), &said, seen.clone()).await;
    assert!(handle.authenticate_none("anyone").await.unwrap().success());
    assert!(seen.0.lock().unwrap().is_empty(), "a grant is no refusal");
    let nobody: ByChannel = Arc::new(|| Err(None));
    let said = Arc::new(Mutex::new(Vec::new()));
    let seen = Client::default();
    let (mut handle, _served) = connect_seen(keys_of(&key()), Some(nobody), &said, seen.clone()).await;
    assert!(!handle.authenticate_none("anyone").await.unwrap().success());
    assert!(seen.0.lock().unwrap().is_empty() && said.lock().unwrap().is_empty(), "a stranger hears nothing");
}
