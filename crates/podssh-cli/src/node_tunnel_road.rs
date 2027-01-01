//! A tunnel of Cloudflare's beside the other roads of `podssh serve NAME`
//! (T-1075): a quick tunnel that podssh makes itself, or the named tunnel of
//! `--tunnel-token-file`, kept by its own loop of reconnection to the edge
//! (`quick::keep`, as `node_quick` keeps it), whose visitors open sessions
//! under the keeper that the pair's road and the DERP road share
//! (`node_derp_roads`), so that a session made on one road resumes on
//! another. Its end is its own: the other roads go on. Its health goes to
//! `podssh status` as the road `tunnel` (`node_health`). A reload whose
//! token names another tunnel registers that one in its place (T-1076).

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use podssh_relay::quick::keep::{self, Gone, Keep, Say};
use podssh_relay::quick::register::Connector;
use podssh_relay::quick::{api, token};
use podssh_relay::reverse::framing::SessionId;
use podssh_relay::reverse::Handler;
use podssh_relay::session::pipe::Pipe;
use podssh_ws::{ProxyChoice, Trust};
use tokio::io::DuplexStream;
use tokio::sync::watch;

use crate::exitmap::{sysexits, Fault};
use crate::node_health::start::{Pause, Start};
use crate::node_health::TUNNEL;
use crate::node_quick::kept_tunnel;
use crate::node_warp::WarpRoad;
use crate::serve_cycle_runs::FALLBACK;

/// The tunnel once the API has answered, and how it reaches the edge.
pub(crate) struct Beside {
    pub tunnel: api::Tunnel,
    /// The edge inside WARP's tunnel first (`--warp`).
    pub warp: bool,
    /// The binary before this one served it (T-679).
    pub from_before: bool,
    /// What the tunnel's first registration does: a quick tunnel's name is
    /// said, on stdout and in the node's record, only once the edge took it
    /// (T-1178), as a name said before would not serve on a host that
    /// reaches no edge.
    pub first: First,
}

/// The work of the first registration, done once across cycles.
pub(crate) type First = Arc<std::sync::Mutex<Option<Box<dyn FnOnce() + Send>>>>;

impl Beside {
    /// The name that is the node's answer on stdout: a quick tunnel's; a
    /// named tunnel's names are its account's, which the user knows.
    pub(crate) fn url(&self) -> Option<String> {
        (!self.tunnel.hostname.is_empty()).then(|| format!("https://{}", self.tunnel.hostname))
    }
}

/// A quick tunnel with no name yet, or a named tunnel's id when its token
/// names no host.
fn shown_of(hostname: &str, id: &str) -> String {
    match hostname.is_empty() {
        true => format!("a named tunnel of Cloudflare's, at the names that its account routes to the tunnel {id}"),
        false => "a quick tunnel of Cloudflare's, whose URL follows once the edge registered it".to_string(),
    }
}

/// The name of a quick tunnel is not known until the API answers.
pub(crate) fn description() -> String {
    match kept_tunnel::of_the_run().or_else(crate::node_serve::named) {
        Some(tunnel) => shown_of(&tunnel.hostname, &token::shown_id(&tunnel.id)),
        None => shown_of("pending", ""),
    }
}

/// The tunnel's road from its request to the node's stop (T-1377): neither
/// the API nor the edge holds up another road, and a tunnel whose edge was unreachable
/// is tried again. A final edge refusal ends this road.
pub(crate) async fn run(
    warp: bool,
    trust: Trust,
    handler: Arc<dyn Handler<Stream = Pipe>>,
    say: Say,
    mut stopped: watch::Receiver<bool>,
    start: Start,
    tell: crate::node_record::Tell,
) {
    let mut pause = Pause::default();
    // Visitors can outlive a tunnel, so the next one must not reuse their ids.
    let ids = Arc::new(AtomicU64::new(1));
    let quiet: Say = Arc::new(|_| {});
    // The API's waits are said at the first request alone.
    let mut asking = say.clone();
    // The name on stdout, once for each tunnel, however often it registers.
    let named = Arc::new(std::sync::Mutex::new(String::new()));
    loop {
        let taken = tokio::select! {
            taken = take(&trust, warp, &asking) => taken,
            _ = stopped.wait_for(|stop| *stop) => return,
        };
        asking = quiet.clone();
        let mut minimum = Duration::ZERO;
        match taken {
            Err(failed) => minimum = api_wait(&start, failed),
            Ok(tunnel) => {
                if let Some(url) = tunnel.url() {
                    let (tell, host, say) = (tell.clone(), tunnel.tunnel.hostname.clone(), say.clone());
                    let named = named.clone();
                    let done: Box<dyn FnOnce() + Send> = Box::new(move || {
                        let mut named = named.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                        if std::mem::replace(&mut *named, host.clone()) == host {
                            return;
                        }
                        tell.quick(&host);
                        say(format!("the tunnel's road: Cloudflare's edge registered it; it serves at {url}"));
                        podssh_ssh::out_line!("{url}");
                    });
                    *tunnel.first.lock().unwrap_or_else(|e| e.into_inner()) = Some(done);
                }
                let since = Instant::now();
                let run = serve(tunnel, handler.clone(), say.clone(), stopped.clone(), &start, ids.clone());
                tokio::pin!(run);
                let ended = tokio::select! {
                    result = &mut run => result,
                    () = tokio::time::sleep(keep::FIRST_BOUND) => {
                        start.tunnel_limit();
                        run.await
                    }
                };
                let Some(why) = ended else { return };
                if since.elapsed() >= FALLBACK {
                    pause = Pause::default();
                }
                start.failed(TUNNEL, Fault::RelayUnreachable.code(), &why);
            }
        }
        // A reload finds the road between two rounds too (T-1076).
        let mut cycle = kept_tunnel::of_the_run()
            .map_or_else(crate::serve_cycle::never, |tunnel| crate::serve_cycle::tunnel_road(&tunnel));
        tokio::select! {
            () = start.wait(&mut pause, minimum) => {}
            () = crate::serve_cycle::cycled(&mut cycle) => {
                if let Some(next) = crate::serve_cycle::next_tunnel() {
                    kept_tunnel::keep(&next);
                }
                pause = Pause::default();
            }
            _ = stopped.wait_for(|stop| *stop) => return,
        }
    }
}

/// Pass the server's own delay from the API loop to the next road round.
fn api_wait(start: &Start, failed: api::Failed) -> Duration {
    let (code, why, wait) = match failed {
        api::Failed::ForNow(why, wait) => (sysexits::EX_TEMPFAIL, why, wait.max(Duration::from_secs(60))),
        api::Failed::Refused(why) => (Fault::RelayUnreachable.code(), why, Duration::ZERO),
    };
    start.failed(TUNNEL, code, &why);
    wait
}

/// The tunnel of this start: the one that the binary before this one served
/// (T-679), the named one of serve's token, or a new quick tunnel from the
/// API. The caller cancels a pending request on Ctrl-C or an upgrade
/// (T-401); a refusal for now past the API's budget is 75, a refusal 69.
pub(crate) async fn take(trust: &Trust, warp: bool, say: &Say) -> Result<Beside, api::Failed> {
    let handed = kept_tunnel::of_the_run();
    let from_before = handed.is_some();
    let tunnel = match handed.or_else(crate::node_serve::named) {
        Some(tunnel) => tunnel,
        None => {
            let proxy = ProxyChoice::FromEnvironment;
            api::request_with_floor(trust, &proxy, &**say, Duration::from_secs(60)).await?
        }
    };
    // For the binary after an upgrade, which registers it again (T-679).
    kept_tunnel::keep(&tunnel);
    Ok(Beside { tunnel, warp, from_before, first: First::default() })
}

/// Keep the tunnel's connections until `stopped`, each visitor a session of
/// `handler`. A reload whose token names another tunnel (T-1076,
/// `serve_cycle`) ends this tunnel's connections and registers the new one:
/// the visitors' sessions are the keeper's, and resume. An end that neither
/// asked for is said, and told to `podssh status`; the other roads go on.
pub(crate) async fn serve(
    beside: Beside,
    handler: Arc<dyn Handler<Stream = Pipe>>,
    say: Say,
    stopped: watch::Receiver<bool>,
    start: &Start,
    ids: Arc<AtomicU64>,
) -> Option<String> {
    let Beside { mut tunnel, warp, mut from_before, first } = beside;
    // A later reload says that the road ended, and cycles nothing on it.
    let _ends = crate::serve_cycle::Ends::tunnel();
    // The tunnel before the last cycle, and when the cycle came.
    let mut before: Option<(api::Tunnel, Instant)> = None;
    let kept = loop {
        // This road's own stop: the node's stop, or a reload's cycle.
        let mut cycle = crate::serve_cycle::tunnel_road(&tunnel);
        let (own, until) = watch::channel(false);
        let cycled = Arc::new(AtomicBool::new(false));
        let watcher = {
            let (mut stopped, cycled) = (stopped.clone(), cycled.clone());
            tokio::spawn(async move {
                tokio::select! {
                    _ = stopped.wait_for(|stop| *stop) => {}
                    () = crate::serve_cycle::cycled(&mut cycle) => cycled.store(true, Ordering::SeqCst),
                }
                let _ = own.send(true);
            })
        };
        let kept =
            keep_one(&tunnel, warp, handler.clone(), ids.clone(), (say.clone(), first.clone(), start.clone()), until)
                .await;
        watcher.abort();
        match (kept, cycled.load(Ordering::SeqCst)) {
            (Ok(()), true) => {
                if let Some(next) = crate::serve_cycle::next_tunnel() {
                    // For the binary after an upgrade, as at the start (T-679).
                    kept_tunnel::keep(&next);
                    let old = std::mem::replace(&mut tunnel, next);
                    (before, from_before) = (Some((old, Instant::now())), false);
                }
            }
            // The edge refused the token's new tunnel at once: the tunnel
            // before serves again, once, with one line.
            (Err(Gone::Refused(line)), false) if before.as_ref().is_some_and(|(_, at)| at.elapsed() < FALLBACK) => {
                let Some((old, _)) = before.take() else { continue };
                say(format!(
                    "the tunnel's road: the edge refused the new tunnel ({line}); the tunnel before serves again"
                ));
                kept_tunnel::keep(&old);
                tunnel = old;
            }
            (kept, _) => break kept,
        }
    };
    retry_edge(kept, from_before, start)
}

/// Retry a transport loss. A permanent registration error releases this
/// road, allowing the normal last-runner exit to finish the process.
fn retry_edge(kept: Result<(), Gone>, from_before: bool, start: &Start) -> Option<String> {
    match kept {
        Ok(()) => None,
        Err(Gone::Refused(line)) => {
            if from_before {
                kept_tunnel::forget();
            }
            start.tunnel_ended(&line);
            None
        }
        Err(Gone::Unreached(why)) => Some(format!(
            "{why}; a tunnel of Cloudflare's needs port 7844 of Cloudflare's edge: UDP for QUIC, TCP directly or \
             through a proxy that allows it, or TCP inside WARP's tunnel"
        )),
    }
}

/// The connections of one tunnel, kept until `until`.
async fn keep_one(
    tunnel: &api::Tunnel,
    warp: bool,
    handler: Arc<dyn Handler<Stream = Pipe>>,
    ids: Arc<AtomicU64>,
    (say, first, start): (Say, First, Start),
    until: watch::Receiver<bool>,
) -> Result<(), Gone> {
    let visit = move |stream: DuplexStream| {
        // Each visitor's id in the form of a relay's session id: 32 hex digits.
        let id = SessionId::parse(format!("{:032x}", ids.fetch_add(1, Ordering::Relaxed)).as_bytes());
        let handler = handler.clone();
        async move {
            let Ok(id) = id else { return };
            let Ok(mut session) = handler.open(id).await else { return };
            let mut stream = stream;
            let _ = tokio::io::copy_bidirectional(&mut stream, &mut session).await;
        }
    };
    // The tunnel's credentials, and this run's id, version and system, as
    // each connection registers them.
    let connector = Arc::new(Connector {
        account_tag: tunnel.account_tag.clone(),
        secret: tunnel.secret.clone(),
        tunnel_id: tunnel.id,
        client_id: rand::random::<[u8; 16]>(),
        version: format!("podssh {}", env!("CARGO_PKG_VERSION")),
        arch: crate::node_quick::arch(),
    });
    let roads = crate::node_quick::edge_roads(ProxyChoice::FromEnvironment, WarpRoad::new(warp), say.clone());
    // The first road online readies a detached node (T-380), this one too.
    // Its name before the ready, so that a detached node's ready follows it.
    let ready = Box::new(move || {
        let done = first.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).take();
        if let Some(done) = done {
            done();
        }
        crate::detach::ready("node")
    });
    let told = crate::node_health::tunnel_say(say, Some(start));
    let keep = Keep { connector, visit, roads, say: told, ready, connections: crate::node_quick::CONNECTIONS };
    let kept = keep::keep(keep, until).await;
    crate::ssh::cloud::warp::end().await;
    kept
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(start_paused = true)]
    async fn a_tunnel_beside_a_live_road_waits_the_full_retry_after() {
        let start = Start::new(Arc::new(|_| {}), &[(TUNNEL, true), (crate::node_health::PAIR, true)]);
        start.change(crate::node_health::PAIR, true, "online");
        let wait = Duration::from_secs(3600);
        let began = tokio::time::Instant::now();
        Pause::default().wait_at_least(api_wait(&start, api::Failed::ForNow("busy".into(), wait))).await;
        assert_eq!(began.elapsed(), wait);
    }

    #[test]
    fn a_registered_tunnel_retries_only_a_transport_loss() {
        let start = Start::new(Arc::new(|_| {}), &[(TUNNEL, true)]);
        start.change(TUNNEL, true, "registered");
        assert!(retry_edge(Err(Gone::Unreached("disconnected".into())), false, &start).is_some());
        assert!(retry_edge(Err(Gone::Refused("name gone".into())), false, &start).is_none());
    }

    /// A quick tunnel is not named before its registration; a named tunnel,
    /// whose token names no host, by its id.
    #[test]
    fn a_quick_tunnel_is_named_only_once_registered_and_a_named_one_by_its_id() {
        let quick = shown_of("three-words-here.trycloudflare.com", "ignored");
        // Its name is said only once the edge registered it (T-1178).
        assert!(!quick.contains("trycloudflare.com"), "{quick}");
        let named = shown_of("", "1234abcd");
        assert!(named.starts_with("a named tunnel of Cloudflare's"), "{named}");
        assert!(named.ends_with("the tunnel 1234abcd"), "{named}");
    }
}
