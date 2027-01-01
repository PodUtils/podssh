//! In solo mode the guard owns both names. Do not run its normal child
//! reaper here: the engine waits for its own dial programs.
use super::*;

pub(super) async fn serve_or_supervise(
    guard: Guard,
    door: Door,
    address: &std::path::Path,
    ended: mpsc::Receiver<Unit>,
) -> Done<i32> {
    if guard.registry.processes != super::super::registry::Processes::Solo {
        return Ok(guard.serve(door, address, ended).await);
    }
    let engine = super::super::host::run(guard.home.clone(), None, false);
    tokio::select! {
        code = engine => Ok(code),
        () = control(&guard,door) => Err(Fail::internal("the solo control stream ended")),
    }
}

async fn control(guard: &Guard, mut door: Door) {
    let (asks, mut asked) = mpsc::channel::<Asked>(8);
    loop {
        tokio::select! {
            got = door.accept() => {
                let Ok(stream) = got else {return};
                tokio::spawn(client(Talk::new(stream),asks.clone()));
            }
            Some((request,reply)) = asked.recv() => {
                let answer = match request["op"].as_str() {
                    Some("status") => json!({"ok":true,"pid":std::process::id(),"version":super::super::version(),
                        "since":guard.since,"identity":guard.identity}),
                    // The caller sends these to the engine too, where the
                    // normal drain and stop protocol still applies.
                    Some("reload" | "stop") => json!({"ok":true}),
                    _ => wire::no("unknown_op","solo mode needs stop --all then start --all"),
                };
                let _ = reply.send(answer);
            }
        }
    }
}
