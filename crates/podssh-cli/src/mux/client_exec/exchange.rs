//! One request of `exec` and its frames, and what this client may say of a
//! command whose end it did not hear.
//!
//! **Certainty.** An engine that says [`Kind::Asks`] sends the command only
//! after this client's [`Kind::Go`]. Until that is written nothing ran,
//! whatever became of the time, the stream or the engine; from its first byte
//! on nobody knows before the reply. An older engine sends the command by
//! itself: there a request that is under way may have run, but for a socket of
//! Unix, which gives each byte of a process that died, [`Kind::Sent`] too.

use std::cell::{Cell, RefCell};

use tokio::io::AsyncWriteExt;
use tokio::sync::{mpsc, Notify};

use super::super::client::{no_protocol, reach, said_no, Failed, Found, Patience, Stream};
use super::super::frame::{self, Ended, Frames, Kind, Why};
use super::super::outcome;
use super::{End, Event};
use podssh_ssh::EXIT_FAILURE;

/// How much input goes ahead of the command. The engine finds the answer
/// behind it, and a second try sends it again.
const AHEAD: usize = 128 * 1024;

/// What is known of the command.
#[derive(Default)]
struct Known {
    /// The request is under way.
    submitted: Cell<bool>,
    /// The engine waits for the answer.
    asks: Cell<bool>,
    /// The answer is under way.
    answered: Cell<bool>,
}

impl Known {
    /// Whether no byte of the command can have gone out.
    fn nothing_went(&self) -> bool {
        !self.submitted.get() || self.asks.get() && !self.answered.get()
    }
}

/// One try of [`super::carry`]: an error is an end of the stream before the
/// command was sent. `kept` holds what went so far, and nothing once a second
/// try could run the command twice.
pub(super) async fn attempt(
    at: &Found,
    patience: &mut Patience,
    host: &str,
    input: &mut Option<mpsc::Receiver<Vec<u8>>>,
    kept: &mut Option<Vec<u8>>,
    tell: &mpsc::Sender<Event>,
) -> Result<End, Box<End>> {
    let mut say = |line: String| drop(tell.try_send(Event::Said(line)));
    let stream = match reach(at, host, patience, &mut say).await {
        Ok(stream) => stream,
        Err(failed) => return Ok(End::failed(failed, false)),
    };
    exchange(stream, at, patience, host, input, kept, tell).await
}

pub(super) async fn exchange(
    stream: Stream,
    at: &Found,
    patience: &mut Patience,
    host: &str,
    input: &mut Option<mpsc::Receiver<Vec<u8>>>,
    kept: &mut Option<Vec<u8>>,
    tell: &mpsc::Sender<Event>,
) -> Result<End, Box<End>> {
    tracked(stream, at, patience, host, input, kept, tell, &Cell::new(false)).await
}

#[allow(clippy::too_many_arguments)]
pub(super) async fn tracked(
    stream: Stream,
    at: &Found,
    patience: &mut Patience,
    host: &str,
    input: &mut Option<mpsc::Receiver<Vec<u8>>>,
    kept: &mut Option<Vec<u8>>,
    tell: &mpsc::Sender<Event>,
    submitted: &Cell<bool>,
) -> Result<End, Box<End>> {
    let (mut rd, mut wr) = tokio::io::split(stream);
    let first = kept.clone().unwrap_or_default();
    let kept = RefCell::new(kept);
    // A command can end before its input is written, and the stream with it:
    // what the engine said before decides whether it ran, never a write.
    let unwritten = RefCell::new(None);
    let known = Known::default();
    let goes = Notify::new();
    let up = async {
        known.submitted.set(true);
        submitted.set(true);
        let mut ahead = first.len();
        if let Err(e) = wr.write_all(&first).await {
            *unwritten.borrow_mut() = Some(e);
            return std::future::pending::<()>().await;
        }
        let mut gone = false;
        loop {
            let more = async {
                match input.as_mut() {
                    Some(pieces) => pieces.recv().await,
                    None => std::future::pending().await,
                }
            };
            let frame = tokio::select! {
                biased;
                () = goes.notified(), if !gone => {
                    gone = true;
                    **kept.borrow_mut() = None;
                    if !known.asks.get() {
                        continue;
                    }
                    // Before the write: what of it arrived nobody can say.
                    known.answered.set(true);
                    submitted.set(true);
                    frame::encode(Kind::Go, &[])
                }
                data = more, if gone || ahead < AHEAD => {
                    let frame = match &data {
                        Some(data) => frame::encode(Kind::Stdin, data),
                        None => frame::encode(Kind::StdinEof, &[]),
                    };
                    if data.is_none() {
                        *input = None;
                    }
                    // Kept before it goes: a write that fails loses nothing.
                    if let Some(all) = kept.borrow_mut().as_mut() {
                        all.extend(&frame);
                        ahead += frame.len();
                    }
                    frame
                }
            };
            if wr.write_all(&frame).await.is_err() {
                return std::future::pending::<()>().await;
            }
        }
    };
    tokio::pin!(up);
    let mut frames = Frames::default();
    let (mut sent, mut replied) = (false, false);
    loop {
        // Until the reply, which follows the request at once, the engine says
        // every few seconds why it waits. What it said comes before the end
        // of the patience: a program that stood still finds both at once.
        // Reaching the mux can use the whole budget. A ready writer must
        // submit neither the request nor the answer after that.
        let got = if (replied || known.nothing_went()) && patience.bounded() && !patience.lasts() {
            Err(())
        } else {
            tokio::select! {
                biased;
                got = frames.next(&mut rd) => Ok(got),
                () = &mut up => continue,
                () = tokio::time::sleep_until(patience.next()), if !replied || patience.bounded() => Err(()),
            }
        };
        patience.heard_if(matches!(got, Ok(Ok(Some(_)))));
        let event = match got {
            Err(()) => match patience.due() {
                Ok(Some(line)) => Event::Said(line),
                Ok(None) => continue,
                Err(failed) if !known.nothing_went() => {
                    let line = format!("{}; the command may have run", failed.line);
                    let why = Why::new(line.clone(), "no_answer", outcome::UNKNOWN);
                    return Ok(End::failed(Failed { code: EXIT_FAILURE, line, why }, true));
                }
                Err(failed) => return Ok(End::failed(failed, false)),
            },
            Ok(Ok(Some((Kind::Stdout, data)))) if replied => Event::Stdout(data),
            Ok(Ok(Some((Kind::Stderr, data)))) if replied => Event::Stderr(data),
            Ok(Ok(Some((Kind::Message, data)))) => {
                Event::Said(podssh_ws::text::one_line(&String::from_utf8_lossy(&data)))
            }
            Ok(Ok(Some((Kind::Asks, _)))) if !sent && !replied => {
                known.asks.set(true);
                submitted.set(false);
                continue;
            }
            Ok(Ok(Some((Kind::Sent, _)))) if !replied => {
                // Of an older engine the command goes out with this word.
                if !std::mem::replace(&mut sent, true) {
                    goes.notify_one();
                }
                continue;
            }
            Ok(Ok(Some((Kind::Reply, body)))) if !replied => match frame::parse_reply(&body) {
                Ok(_) => {
                    if !std::mem::replace(&mut sent, true) {
                        known.asks.set(false);
                        goes.notify_one();
                    }
                    replied = true;
                    **kept.borrow_mut() = None;
                    continue;
                }
                // Only an explicit refusal establishes that nothing went.
                Err((code, why))
                    if serde_json::from_slice::<serde_json::Value>(&body).is_ok_and(|reply| reply["ok"] == false) =>
                {
                    return Ok(End::failed(said_no(&body, host, code, &why), false));
                }
                Err(_) => return Ok(uncertain(host, at)),
            },
            Ok(Ok(Some((Kind::Exit, data)))) if replied => match Ended::parse(&data) {
                Some(ended) => {
                    let said = ended.why.as_ref().filter(|why| why.code != frame::NO_STATUS);
                    let line = said.map(|why| why.text.clone());
                    // A server that refused the command ran nothing.
                    let sent = ended.why.as_ref().is_none_or(|why| why.code != "command_refused");
                    return Ok(End { ended, line, sent });
                }
                None => return Ok(uncertain(host, at)),
            },
            // The stream ended, however it did, and nothing had gone; of an
            // older engine only a clean end before its word can say that.
            Ok(Ok(None)) if known.nothing_went() || !replied && !sent && cfg!(unix) => {
                return Err(nothing_ran(&unwritten, host, at));
            }
            Ok(Err(e)) if known.nothing_went() && e.kind() != std::io::ErrorKind::InvalidData => {
                return Err(nothing_ran(&unwritten, host, at));
            }
            Ok(_) => {
                let line = format!("the mux of {host} ended before the command's status");
                let why = Why::new(line.clone(), "connection_lost", outcome::UNKNOWN);
                let mut end = End::failed(Failed { code: EXIT_FAILURE, line, why }, true);
                end.ended.lost = true;
                return Ok(end);
            }
        };
        // stdin goes on while the reader of stdout takes its time.
        let telling = tell.send(event);
        tokio::pin!(telling);
        tokio::select! {
            () = &mut up => {}
            result = &mut telling => if result.is_err() { return Ok(uncertain(host, at)); }
        }
    }
}

/// The end of a stream before the command could go.
fn nothing_ran(unwritten: &RefCell<Option<std::io::Error>>, host: &str, at: &Found) -> Box<End> {
    let failed = match unwritten.borrow_mut().take() {
        Some(e) => Failed::none(host, &format!("{at}: {}", podssh_ws::text::said(&e))),
        None => Failed::ended(host),
    };
    Box::new(End::failed(failed, false))
}

/// A malformed answer proves neither refusal nor completion. In particular
/// it must not take the retry path for a stream closed before Sent.
fn uncertain(host: &str, at: &Found) -> End {
    let line = no_protocol(host, at);
    let why = Why::new(line.clone(), "connection_lost", outcome::UNKNOWN);
    End::failed(Failed { code: EXIT_FAILURE, line, why }, true)
}
