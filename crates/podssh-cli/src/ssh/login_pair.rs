//! The relay may upgrade a pair and then close it before ready. Wait for
//! that verdict before handing the pipe to the caller, including plain SSH.

use super::login_wait::{notice, offline_close, pair_offline, LoginWait};
use pod_core::abort::AbortOnDrop;
use podssh_relay::reverse::{operator, OperatorConfig, Outcome};
use podssh_ssh::Log;
use podssh_ws::ConnectError;
use std::cell::RefCell;
use tokio::io::DuplexStream;
use tokio::sync::oneshot;
use tokio::task::JoinHandle;

tokio::task_local! {
    static READY: RefCell<Option<oneshot::Sender<()>>>;
}

type Leg = (DuplexStream, JoinHandle<Outcome>);

enum Miss {
    Open(ConnectError),
    Closed(DuplexStream, Outcome),
}

async fn attempt(config: &OperatorConfig<'_>) -> Result<Leg, Miss> {
    let (pipe, io) = tokio::io::duplex(super::node::PIPE);
    let (send, ready) = oneshot::channel();
    let (relay, name, trust, ctx) =
        (config.relay.clone(), config.name.to_owned(), config.trust.clone(), config.ctx.clone());
    let token = zeroize::Zeroizing::new(config.connect_token.to_owned());
    let (wire, timeout, mut limits) = (config.wire, config.timeout, config.limits);
    limits.on_ready = Some(|| {
        READY.with(|slot| {
            if let Some(send) = slot.take() {
                let _ = send.send(());
            }
        })
    });
    let (failed, failure) = oneshot::channel();
    let task = AbortOnDrop::new(tokio::spawn(READY.scope(RefCell::new(Some(send)), async move {
        let config = OperatorConfig {
            relay: &relay,
            name: &name,
            trust: &trust,
            ctx: &ctx,
            connect_token: &token,
            wire,
            timeout,
            limits,
        };
        match operator::run(&config, io).await {
            Ok(end) => end,
            Err(e) => {
                let _ = failed.send(e);
                Outcome::NeverReady { code: None, reason: "the leg did not open".into() }
            }
        }
    })));
    if ready.await.is_ok() {
        return Ok((pipe, task.into_inner()));
    }
    if let Ok(e) = failure.await {
        return Err(Miss::Open(e));
    }
    let end = task.into_inner().await.map_err(|_| Miss::Open(ConnectError::Ended("the leg's task ended".into())))?;
    Err(Miss::Closed(pipe, end))
}

pub(super) async fn start(
    config: &OperatorConfig<'_>,
    wait: LoginWait,
    shown: &str,
    log: &Log,
) -> Result<Leg, ConnectError> {
    if !wait.enabled() {
        let (pipe, io) = tokio::io::duplex(super::node::PIPE);
        return operator::start(config, io).await.map(|leg| (pipe, leg));
    }
    let leg = wait
        .dial(
            |_| attempt(config),
            |miss| match miss {
                Miss::Open(e) => pair_offline(e),
                Miss::Closed(_, end) => offline_close(end),
            },
            |after| Miss::Open(ConnectError::Timeout { step: "the node's road", after }),
            |left| notice(log, shown, left),
        )
        .await;
    match leg {
        Ok(leg) => Ok(leg),
        Err(Miss::Open(e)) => Err(e),
        // Preserve the original layer's diagnostic and exit mapping.
        Err(Miss::Closed(pipe, end)) => Ok((pipe, tokio::spawn(async move { end }))),
    }
}
