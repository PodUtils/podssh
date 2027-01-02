//! The eye of a process of the machines on its guard.

use super::*;

/// Hold a stream to the guard, and start a guard where it ended.
pub(super) async fn keep_guard(host: Arc<Host>) {
    let (home, log) = (&host.home, &host.log);
    // A guard that this process started is its child, which it must reap.
    let mut children: Vec<crate::mux::home::spawn::Kid> = Vec::new();
    loop {
        if let Ok(mut talk) = Talk::connect(&home.address(Who::Guard)).await {
            if talk.send(Kind::Request, &wire::request("watch", Value::Null)).await.is_ok() {
                let _ = talk.next(Kind::Reply).await;
            }
        }
        // Where each machine has a process of its own, they do not all look
        // at the same moment.
        let spread = if host.only.is_some() { rand::random_range(0..3000) } else { 0 };
        tokio::time::sleep(GUARD_CHANGES + Duration::from_millis(spread)).await;
        children.retain_mut(|child| matches!(child.try_wait(), Ok(None)));
        if home.held(Who::Guard) {
            continue;
        }
        if home.stopped().exists() {
            // Nobody wants a guard; this process is about to be stopped too.
            tokio::time::sleep(LOOK).await;
            continue;
        }
        let own = home.clone();
        match tokio::task::spawn_blocking(move || crate::mux::home::spawn::guard_once(&own)).await {
            Ok(Ok(Some(child))) => {
                log.say("no guard ran; this process started one");
                children.push(child);
            }
            Ok(Err(e)) => log.say(&format!("no guard runs, and none could be started: {}", place::said(&e))),
            _ => {}
        }
    }
}
