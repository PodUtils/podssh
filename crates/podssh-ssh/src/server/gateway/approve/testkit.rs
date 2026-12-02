//! A stand-in approval service for the unit tests of `approve/` (T-1087):
//! each call takes the next scripted answer, and each call is kept.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use super::{Approval, Calling, Net, Service, HOLD, HOLD_PTY, TAILNET};
use crate::keygen::{generate, KeyKind};

/// One call as the service saw it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Call {
    pub method: &'static str,
    pub path: String,
    pub body: Option<String>,
}

/// The answers to give, in order; `Err` is a call that fails.
#[derive(Default)]
pub struct Script {
    answers: Mutex<VecDeque<Result<(u16, String), String>>>,
    pub calls: Mutex<Vec<Call>>,
}

impl Script {
    pub fn new(answers: Vec<Result<(u16, &str), &str>>) -> Arc<Script> {
        let answers = answers.into_iter().map(|a| a.map(|(s, b)| (s, b.to_string())).map_err(str::to_string));
        Arc::new(Script { answers: Mutex::new(answers.collect()), calls: Mutex::default() })
    }

    pub fn calls(&self) -> Vec<Call> {
        self.calls.lock().unwrap().clone()
    }
}

impl Service for Script {
    fn call<'a>(
        &'a self,
        method: &'static str,
        path: &'a str,
        body: Option<&'a [u8]>,
        _limit: Duration,
    ) -> Calling<'a> {
        let body = body.map(|b| String::from_utf8_lossy(b).into_owned());
        self.calls.lock().unwrap().push(Call { method, path: path.to_string(), body });
        let next = self.answers.lock().unwrap().pop_front();
        Box::pin(async move {
            match next {
                Some(Ok((status, body))) => Ok((status, body.into_bytes())),
                Some(Err(why)) => Err(why),
                None => Err("the script has no more answers".to_string()),
            }
        })
    }

    fn shown(&self) -> String {
        "script".to_string()
    }
}

/// An approval with `service`, a fresh Ed25519 CA, and the tailnet alone.
pub fn approval(service: Arc<dyn Service>) -> Approval {
    Approval {
        service,
        ca: Arc::new(generate(KeyKind::Ed25519, "").expect("a CA")),
        ca_path: PathBuf::from("/etc/podssh-gw/ca"),
        via_key: None,
        hold: HOLD,
        hold_pty: HOLD_PTY,
        nets: vec![Net::parse(TAILNET).unwrap()],
        label: "eph-ssh".to_string(),
        nonces: Default::default(),
    }
}

/// A host key line, `ssh-ed25519 AAAA...` with no comment.
pub fn host_key() -> String {
    let key = generate(KeyKind::Ed25519, "").expect("a key");
    let mut public = key.public_key().clone();
    public.set_comment("");
    public.to_openssh().unwrap()
}
