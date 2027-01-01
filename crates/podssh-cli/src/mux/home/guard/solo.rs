//! In solo mode the guard owns both names. Do not run its normal child
//! reaper here: the engine waits for its own dial programs.
use super::*;
use crate::mux::home::lifetime;

pub(super) async fn serve_or_supervise(
    mut guard: Guard,
    door: Door,
    address: &std::path::Path,
    ended: mpsc::Receiver<Unit>,
) -> Done<i32> {
    if guard.registry.processes != super::super::registry::Processes::Solo {
        return Ok(guard.serve(door, address, ended).await);
    }
    // Check for the engine's exit between requests. An idle engine can
    // finish before its reply arrives. That must not cancel the stop mark.
    let home = guard.home.clone();
    let mut engine = tokio::spawn(async move { super::super::host::run(home, None, false).await });
    let mut door = door;
    let failed = |_| Fail::internal("the solo engine ended without a result");
    let (asks, mut asked) = mpsc::channel::<Asked>(8);
    let mut life = Life::new();
    loop {
        tokio::select! {
            code = &mut engine => return code.map_err(failed),
            got = door.accept() => {
                let Ok(stream) = got else { return Err(Fail::internal("the solo control stream ended")) };
                tokio::spawn(client(Talk::new(stream), asks.clone()));
            }
            () = tokio::time::sleep_until(life.next), if Life::has_end(&guard.registry) => {
                if let Some((why, turn)) = life.ends(&guard.home, &guard.registry, || guard.running()).await {
                    place::remove(&guard.home.record(Who::Guard));
                    guard.log.say(&format!("the home ends: {why}"));
                    if let Err(e) = lifetime::mark(&guard.home) {
                        guard.log.say(&format!("no mark says that it ended: {}", place::said(&e)));
                    }
                    drop(door);
                    guard.lock = None;
                    drop(turn);
                    return engine.await.map_err(failed);
                }
            }
            Some((request, reply)) = asked.recv() => {
                let answer = match request["op"].as_str() {
                    Some("status") => guard.answer("status", &request),
                    // The caller sends these to the engine too, where the
                    // normal drain and stop protocol still applies.
                    Some("reload") => {
                        if request["used"] != false {
                            life.used();
                        }
                        match Registry::load(&guard.home) {
                            Ok(registry) => guard.registry = registry,
                            Err(fail) => guard.log.say(&fail.text),
                        }
                        json!({"ok": true, "lifetime": true})
                    }
                    Some("stop") => json!({"ok": true}),
                    _ => wire::no("unknown_op", "solo mode needs stop --all then start --all"),
                };
                let _ = reply.send(answer);
            }
        }
    }
}
