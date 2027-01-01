//! Listeners and connections on a machine whose sshd forbids forwards
//! (`DisableForwarding yes`, `AllowTcpForwarding no`): one small program in
//! one session carries them all ([`wire`]). It is podssh itself where the
//! machine has one ([`far`]), else python3 (`program.py`). It uses the
//! loopback of the machine only, and ends with its session.
//!
//! Those who use a connection know channels of SSH and nothing else. So the
//! streams of the helper become channels: an SSH connection inside this
//! process, from here to here, whose server side is the helper
//! ([`bridge`]). [`Helper::handle`] opens a stream there, and a listener's
//! connection comes to the same [`Listeners`] table as each other one.

mod bridge;
pub mod far;
mod wire;

use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use base64::Engine;
use futures_util::future::BoxFuture;
use russh::client::Msg;
use russh::{Channel, ChannelMsg};
use tokio::sync::{mpsc, oneshot, watch};

use self::wire::{kind, number, take, Frame, Mux, VERSION};
use super::listeners::{At, Far, Listeners, No};
use super::upstream::{Kind, Refused};

/// How long the program may take to start.
const START_LIMIT: Duration = Duration::from_secs(20);
const PROGRAM: &str = include_str!("program.py");
/// The most of the machine's own words that an error carries.
const WORDS: usize = 300;

/// What runs on the machine: one line, as not each login shell takes more.
fn command() -> String {
    let program = base64::engine::general_purpose::STANDARD.encode(PROGRAM);
    format!(
        "exec sh -c 'for p in podssh \"$HOME/.local/bin/podssh\"; do \
         if [ \"$(\"$p\" mux helper probe 2>/dev/null)\" = \"podssh-helper {VERSION}\" ]; then \
         exec \"$p\" mux helper; fi; done; \
         if command -v python3 >/dev/null 2>&1; then \
         exec python3 -IBc \"import base64,sys;exec(base64.b64decode(sys.argv[1]))\" {program}; fi; \
         echo no-helper'"
    )
}

/// The requests that wait for the helper's answer.
type Waits = Arc<Mutex<HashMap<u32, oneshot::Sender<Frame>>>>;

/// What the two sides of the helper's session share.
struct Shared {
    mux: Arc<Mux>,
    waits: Waits,
    next: AtomicU32,
}

impl Shared {
    fn waits(&self) -> MutexGuard<'_, HashMap<u32, oneshot::Sender<Frame>>> {
        self.waits.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn number(&self) -> u32 {
        self.next.fetch_add(2, Ordering::Relaxed)
    }

    /// Ask `kind` as `number`; the answer, or none once the helper is gone.
    async fn ask(&self, kind: u8, number: u32, data: &[u8]) -> Option<Frame> {
        let (give, take) = oneshot::channel();
        self.waits().insert(number, give);
        if !self.mux.say(kind, number, data).await {
            self.waits().remove(&number);
            return None;
        }
        take.await.ok()
    }
}

/// The helper of one connection, for as long as this lives.
pub struct Helper {
    shared: Arc<Shared>,
    inner: bridge::Inner,
    ended: watch::Receiver<bool>,
    /// The program's pid, start and boot, where the system tells.
    pub mark: String,
    /// `podssh` or `python3`.
    pub name: String,
}

impl Helper {
    /// Start the program on `channel`, a session with nothing asked on it.
    /// Its listeners give their connections to `listeners`.
    pub async fn start(channel: Channel<Msg>, listeners: Arc<Listeners>) -> Result<Helper, Refused> {
        match tokio::time::timeout(START_LIMIT, start(channel, listeners)).await {
            Ok(started) => started,
            Err(_) => Err(cannot(&format!("the helper did not start within {} s", START_LIMIT.as_secs()))),
        }
    }

    /// The connection that opens a stream on the machine's loopback.
    pub fn handle(&self) -> &russh::client::Handle<impl russh::client::Handler + use<>> {
        self.inner.handle()
    }

    /// Until the program has ended.
    pub async fn closed(&self) {
        let _ = self.ended.clone().wait_for(|ended| *ended).await;
    }

    pub fn is_closed(&self) -> bool {
        *self.ended.borrow()
    }
}

/// Why a machine that forbids forwards gets none through a helper either.
fn cannot(why: &str) -> Refused {
    let text = format!("the server forbids forwards, and no helper carries them: {why}");
    Refused::new("forward_refused", Kind::Refused, text)
}

async fn start(mut channel: Channel<Msg>, listeners: Arc<Listeners>) -> Result<Helper, Refused> {
    let gone = |_| cannot("the session ended");
    // The bytes that wait for this side are counted by the frames.
    channel.exec(false, command()).await.map_err(gone)?;
    let (mut buf, mut words) = (Vec::new(), String::new());
    let hello = loop {
        match take(&mut buf) {
            Ok(Some(frame)) if frame.kind == kind::HELLO => break frame,
            Ok(None) => {}
            _ => return Err(refusal(&buf, &words)),
        }
        match channel.wait().await {
            Some(ChannelMsg::Data { data }) => buf.extend_from_slice(&data),
            Some(ChannelMsg::ExtendedData { data, .. }) if words.len() < WORDS => {
                words.push_str(&String::from_utf8_lossy(&data));
            }
            None | Some(ChannelMsg::Close) => return Err(refusal(&buf, &words)),
            Some(_) => {}
        }
    };
    let hello = String::from_utf8_lossy(&hello.data).into_owned();
    let mut parts = hello.splitn(3, ' ');
    let (version, mark, name) = (parts.next(), parts.next(), parts.next());
    let (Some(VERSION), Some(mark), Some(name)) = (version, mark, name) else {
        return Err(cannot("it speaks another version"));
    };
    let (out, outs) = mpsc::channel(64);
    let shared = Arc::new(Shared { mux: Mux::new(out), waits: Waits::default(), next: AtomicU32::new(2) });
    let inner = bridge::Inner::start(shared.clone(), listeners)
        .await
        .map_err(|e| cannot(&format!("this side failed: {}", podssh_ws::text::said(&e))))?;
    let (tell, ended) = watch::channel(false);
    tokio::spawn(carry(channel, buf, outs, shared.clone(), inner.comes(), tell));
    Ok(Helper { shared, inner, ended, mark: mark.to_string(), name: podssh_ws::text::one_line(name) })
}

/// Why no helper said hello, from what came in its place.
fn refusal(said: &[u8], words: &str) -> Refused {
    let said = String::from_utf8_lossy(&said[..said.len().min(WORDS)]).into_owned();
    if said.contains("no-helper") {
        return cannot("the machine has neither podssh nor python3");
    }
    let said = podssh_ws::text::one_line(&format!("{said} {words}"));
    cannot(&match said.trim() {
        "" => "the session ended before it started".to_string(),
        said => format!("the machine said: {said}"),
    })
}

/// The session's side: frames out, frames in, until it ends.
async fn carry(
    channel: Channel<Msg>,
    mut buf: Vec<u8>,
    mut outs: mpsc::Receiver<Vec<u8>>,
    shared: Arc<Shared>,
    comes: bridge::Comes,
    ended: watch::Sender<bool>,
) {
    let (mut reader, writer) = channel.split();
    let write = async {
        while let Some(bytes) = outs.recv().await {
            if writer.data_bytes(bytes).await.is_err() {
                return;
            }
        }
    };
    let read = async {
        loop {
            match take(&mut buf) {
                Ok(Some(frame)) => {
                    if !heard(&shared, &comes, frame) {
                        return;
                    }
                    continue;
                }
                Ok(None) => {}
                Err(_) => return,
            }
            match reader.wait().await {
                Some(ChannelMsg::Data { data }) => buf.extend_from_slice(&data),
                None | Some(ChannelMsg::Close | ChannelMsg::Eof) => return,
                Some(_) => {}
            }
        }
    };
    tokio::select! {
        () = write => {}
        () = read => {}
    }
    shared.mux.end();
    shared.waits().clear();
    ended.send_replace(true);
    let _ = writer.close().await;
}

/// One frame of the helper. It never waits, so a slow stream holds no other.
fn heard(shared: &Arc<Shared>, comes: &bridge::Comes, frame: Frame) -> bool {
    match frame.kind {
        kind::LISTENS | kind::UNLISTENED | kind::CONNECTED | kind::NO => {
            let waits = shared.waits().remove(&frame.number);
            if let Some(waits) = waits {
                let _ = waits.send(frame);
            }
            true
        }
        kind::CAME => {
            let Some((listener, rest)) = number(&frame.data) else { return false };
            let Some((port, address)) = number(rest) else { return false };
            if shared.mux.is_full() {
                return shared.mux.turns_away(frame.number);
            }
            let Some(stream) = shared.mux.opened(frame.number) else { return false };
            let from = (podssh_ws::text::one_line(&String::from_utf8_lossy(address)), port);
            comes.came(listener, stream, from)
        }
        _ => shared.mux.arrives(frame),
    }
}

/// The helper's no, in the words of the contract.
fn no(at: &str, frame: &Frame) -> Refused {
    let said = String::from_utf8_lossy(frame.data.get(1..).unwrap_or_default()).into_owned();
    let text = format!("{at}: {}", podssh_ws::text::one_line(&said));
    match frame.data.first() {
        Some(b'u') => Refused::new("port_held", Kind::Retry, text),
        _ => Refused::new("forward_refused", Kind::Refused, text),
    }
}

impl Far for Helper {
    fn listen<'a>(&'a self, at: &'a At) -> BoxFuture<'a, Result<u32, No>> {
        Box::pin(async move { self.listen_guarded(at, &mut ()).await })
    }

    fn listen_guarded<'a>(
        &'a self,
        at: &'a At,
        place: &'a mut dyn super::upstream::Place,
    ) -> BoxFuture<'a, Result<u32, No>> {
        Box::pin(async move {
            let At::Port(_, port) = at else {
                return Err(No::Because(cannot("it listens on no socket path")));
            };
            let own = self.shared.number();
            // Its connections can come before this task reads the answer.
            let permit = self.shared.mux.out.reserve().await.map_err(|_| No::Lost)?;
            let (give, take) = oneshot::channel();
            let frame = wire::frame(kind::LISTEN, own, &port.to_be_bytes());
            super::upstream::hand_over(place, || {
                self.inner.listens(own, *port);
                self.shared.waits().insert(own, give);
                permit.send(frame);
            })
            .await
            .map_err(No::Because)?;
            let answer = take.await.ok();
            match answer {
                Some(frame) if frame.kind == kind::LISTENS => {
                    let given = number(&frame.data).map_or(*port, |(port, _)| port);
                    self.inner.listens(own, given);
                    Ok(given)
                }
                answer => {
                    self.inner.forget(own);
                    Err(answer.map_or(No::Lost, |frame| No::Because(no(&format!("the helper on {at}"), &frame))))
                }
            }
        })
    }

    fn cancel<'a>(&'a self, at: &'a At) -> BoxFuture<'a, Result<(), No>> {
        Box::pin(async move {
            let At::Port(_, port) = at else { return Err(No::Denied) };
            let own = self.inner.on(*port).ok_or(No::Denied)?;
            let answer = self.shared.ask(kind::UNLISTEN, own, &[]).await;
            self.inner.forget(own);
            answer.map(drop).ok_or(No::Lost)
        })
    }
}
