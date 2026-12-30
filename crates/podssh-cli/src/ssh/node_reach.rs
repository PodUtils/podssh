use super::*;

/// The stream to the node of the pair under `label`, for a copy (T-296) with
/// no road beside the pair's (`super::node_roads::reach_in`, T-551): a task
/// carries it over the operator's leg, in the resumable layer when the node
/// offers it, a new leg after each lost one, as `connect` carries a session,
/// and SSH runs on it as on the first hop of any road. When the carriage
/// fails, the task says why, and SSH sees its stream end. A refusal says too
/// whether the upgrade was refused on the way: the Piping Server road's cue.
pub(in crate::ssh) async fn reach(
    label: &str,
    pair_file: Option<&str>,
    trust: &Trust,
    ask: &crate::channel::Ask,
    wait: LoginWait,
    log: &Arc<Log>,
) -> Result<Reached, (NotReached, bool)> {
    let shown = format!("{SCHEME}{label}");
    let refused =
        |refusal: Refusal| NotReached { lines: vec![format!("{shown}: {}", refusal.message)], code: refusal.code };
    // The pair, then the channel of T-088, as `pipe node:` takes them: a
    // copy that cannot go makes no key of this client.
    let part = crate::pairs::operator_part(label, pair_file)
        .and_then(|part| {
            crate::pairs::online()?;
            Ok(part)
        })
        .map_err(|refusal| (refused(refusal), false))?;
    let say_line = |line: String| log.info(&format!("{shown}: {line}"));
    let channel = ask
        .operator(crate::channel::Expect::Pinned(label.to_string()), &say_line)
        .map_err(|why| (refused(Refusal::config(why)), false))?;
    log.verbose(&format!("connecting to {shown} through the relay {}", part.relay.host));
    let (ours, theirs) = tokio::io::duplex(PIPE);
    let (started, has_started) = oneshot::channel();
    let (ended, done) = oneshot::channel();
    let (task_label, task_shown, task_trust, task_log) = (label.to_string(), shown.clone(), trust.clone(), log.clone());
    let task = pod_core::abort::AbortOnDrop::new(tokio::spawn(async move {
        let proxy = ProxyChoice::FromEnvironment;
        let config = OperatorConfig {
            relay: &part.relay,
            name: &part.name,
            connect_token: part.connect_token(),
            trust: &task_trust,
            ctx: &podssh_relay::context::of(&proxy),
            timeout: podssh_relay::open::CONNECT_TIMEOUT,
            limits: podssh_relay::reverse::limits(),
            wire: Wire::Tls,
        };
        let began = tokio::time::Instant::now();
        wait.until(crate::relay_layer::pair_offer::read(&part.relay, &task_trust)).await;
        let (link, leg) = match crate::ssh::login_pair::start(&config, wait, &task_shown, &task_log).await {
            Ok(leg) => {
                // The road that reached the node, for `podssh status --net` (T-435).
                crate::net::reached::reached(&task_label, crate::ssh::road_link::Kind::Pair.name(), began.elapsed());
                let _ = started.send(Ok(()));
                leg
            }
            Err(e) => {
                // A refusal of the upgrade on the way is the cue of Q65.
                let cue = podssh_relay::piping::probe::upgrade_refused(&e);
                let refusal = crate::pairs::connect_refusal(&e, &task_label);
                crate::net::reached::missed(&task_label, &refusal.message);
                let _ = started.send(Err((refusal, cue)));
                return;
            }
        };
        let say = |line: Line| match line {
            Line::Always(text) => task_log.info(&format!("{task_shown}: {text}")),
            Line::Verbose(text) => task_log.verbose(&format!("{task_shown}: {text}")),
        };
        let pin_say = {
            let (log, shown) = (task_log.clone(), task_shown.clone());
            move |line: String| log.info(&format!("{shown}: {line}"))
        };
        let carried = carry_through(&config, link, leg, theirs, Some(part.expires_ms), &say, channel, pin_say).await;
        // A clean end says nothing: the copy closed its connection.
        if let Some((_, why)) = crate::operator::judged(&task_label, &carried) {
            task_log.error(&format!("{task_shown}: {why}"));
        }
        let _ = ended.send(());
    }));
    let started = has_started.await;
    drop(task.into_inner());
    match started {
        Ok(Ok(())) => Ok(Reached { layer: Some(done), ..Reached::plain(Box::new(ours)) }),
        Ok(Err((refusal, cue))) => Err((refused(refusal), cue)),
        Err(_) => Err((
            NotReached {
                lines: vec![format!("{shown}: the leg's task ended before it started")],
                code: sysexits::EX_SOFTWARE,
            },
            false,
        )),
    }
}
