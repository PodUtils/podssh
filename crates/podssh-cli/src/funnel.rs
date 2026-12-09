//! `podssh funnel TARGET` (T-180): a local HTTP service at a public
//! `https://` name, as Tailscale's funnel publishes one, through a quick
//! tunnel that podssh makes itself (T-300), with no relay and no listener.
//! The name is a random `NAME.trycloudflare.com` with no account, or with
//! `--tunnel-token-file FILE` the names that the user's own account routes to
//! a named tunnel. Each visitor's request goes to TARGET as HTTP/1.1, and a
//! WebSocket passes through (`podssh_relay::quick::funnel`). TARGET is
//! `HOST:PORT` or `tcp:HOST:PORT`, `unix-connect:PATH` or `exec:CMD`, as
//! `podssh pipe` names them (T-174 to T-176), so that a node in a cage where
//! loopback is refused serves a socket or a program. The URL is public, so
//! there is no `--allow`; TLS ends at Cloudflare's edge, and the first lines
//! say so. stdout holds the URL alone, once the edge registered the tunnel.
//!
//! With `--opentunnel` (T-532) the funnel takes the OpenTunnel road instead,
//! whose TLS ends at this host ([`crate::funnel_opentunnel`]); and a funnel
//! with no token file that the quick tunnel cannot carry takes that road
//! unasked, by the operator's ruling Q76, unless `PODSSH_OPENTUNNEL=no`.

use std::io::Write;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};

use clap::ArgMatches;
use podssh_relay::quick::funnel::{Dial, Dialed, Funnel, Stream, TLS_LINE};
use podssh_relay::quick::keep::{self, Gone, Keep, Say};
use podssh_relay::quick::origin::{Origin, Visitors};
use podssh_relay::quick::register::Connector;
use podssh_relay::quick::{api, token};
use podssh_ws::ProxyChoice;
use tokio::io::{AsyncRead, AsyncWrite, DuplexStream, ReadBuf};
use tokio::sync::{oneshot, watch};

use crate::exitmap::{sysexits, Fault};
use crate::node_warp::WarpRoad;
use crate::pipe::address::{self, Address};
use crate::pipe::pump::End;
use crate::relay_settings::Refusal;

/// What `podssh funnel` was asked to do.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FunnelArgs {
    pub target: Option<String>,
    /// `--tunnel-token-file FILE`: a named tunnel of the user's account.
    pub tunnel_token_file: Option<String>,
    /// `--warp`: the edge inside WARP's tunnel first.
    pub warp: bool,
    /// `--opentunnel`: the OpenTunnel road, whose TLS ends here (T-532).
    pub opentunnel: bool,
    pub refused: Vec<(String, &'static str, &'static str)>,
}

impl FunnelArgs {
    /// The arguments of `funnel` in `matches`.
    pub fn from_matches(matches: &ArgMatches, refused: Vec<(String, &'static str, &'static str)>) -> FunnelArgs {
        FunnelArgs {
            target: matches.get_one::<String>("target").cloned(),
            tunnel_token_file: matches.get_one::<String>("tunnel-token-file").cloned(),
            warp: matches.get_flag("warp"),
            opentunnel: matches.get_flag("opentunnel"),
            refused,
        }
    }
}

/// The kinds of TARGET, as a refusal names them.
const KINDS: &str = "HOST:PORT, tcp:HOST:PORT, unix-connect:PATH or exec:CMD";

/// TARGET as `podssh pipe` reads an address, a bare `HOST:PORT` as TCP.
/// Each refusal is in funnel's words (T-1020): a kind of funnel's says its
/// own fault, a `HOST:PORT` says tcp:'s (a port that is not one) in the
/// words typed, and each other word names funnel's four kinds, never pipe's.
pub fn target_of(text: &str) -> Result<Address, Refusal> {
    let kinds = || Refusal::usage(format!("{text}: a funnel's TARGET is {KINDS}"));
    let named = ["tcp:", "unix-connect:", "exec:"].iter().any(|kind| text.starts_with(kind));
    let parsed = match address::parse(text) {
        Ok(target) => target,
        Err(refusal) if named => return Err(refusal),
        Err(_) if text.contains(':') => address::parse(&format!("tcp:{text}")).map_err(|refusal| Refusal {
            message: refusal.message.replacen(&format!("tcp:{text}"), text, 1),
            ..refusal
        })?,
        Err(_) => return Err(kinds()),
    };
    match parsed {
        target @ (Address::Tcp { .. } | Address::Unix(_) | Address::Exec(_)) => Ok(target),
        _ => Err(kinds()),
    }
}

/// Run the verb; returns the process exit code.
pub fn run(args: &FunnelArgs, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let Some(text) = args.target.as_deref() else {
        return Refusal::usage(format!("missing TARGET: the HTTP service, {KINDS}")).report("funnel", err);
    };
    // The command line first, then PODSSH_OFFLINE (T-1020): a usage fault
    // is 64 offline too.
    let target = match target_of(text).and_then(|t| check(args).map(|()| t)) {
        Ok(target) => target,
        Err(refusal) => return refusal.report("funnel", err),
    };
    if args.warp && !cfg!(feature = "warp") {
        let message = crate::ssh::cloud::warp::not_built("--warp");
        return Refusal { message, code: crate::exit_codes::EXIT_NOT_IMPLEMENTED }.report("funnel", err);
    }
    if let Some(refusal) = missing_socket(&target) {
        return refusal.report("funnel", err);
    }
    if let Err(refusal) = crate::pairs::online() {
        return refusal.report("funnel", err);
    }
    // The token is read before anything connects; it goes in no line.
    let named = match args.tunnel_token_file.as_deref().map(read_token).transpose() {
        Ok(named) => named,
        Err(refusal) => return refusal.report("funnel", err),
    };
    // PODSSH_OPENTUNNEL, read before anything connects: the road asked, or
    // the one that a funnel of the quick tunnel falls back on (Q76).
    let opentunnel = match (named.is_some(), crate::funnel_opentunnel::service()) {
        (true, _) => None,
        (false, Ok(service)) => service,
        (false, Err(refusal)) => return refusal.report("funnel", err),
    };
    if args.opentunnel && opentunnel.is_none() {
        let words = format!("--opentunnel: {}=no turns the OpenTunnel road off", podssh_relay::opentunnel::ENV);
        return Refusal::usage(words).report("funnel", err);
    }
    let road = Road { named, warp: args.warp, opentunnel, asked: args.opentunnel };
    let runtime = match tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build() {
        Ok(rt) => rt,
        Err(e) => {
            let _ = writeln!(err, "podssh funnel: could not start the async runtime: {}", podssh_ws::text::said(&e));
            return Fault::SessionFault.code();
        }
    };
    let code = runtime.block_on(Box::pin(serve(text.to_string(), target, road, out, err)));
    runtime.shutdown_background();
    code
}

/// The tunnel of a token file: a secret file (`crate::secret_file`,
/// T-1081), its own user's, closed to others and no link.
pub(crate) fn read_token(path: &str) -> Result<api::Tunnel, Refusal> {
    let text = crate::secret_file::read(std::path::Path::new(path))
        .map_err(|why| Refusal::config(format!("--tunnel-token-file: {why}")))?;
    let text = zeroize::Zeroizing::new(text);
    token::read(&text).map_err(|why| Refusal::config(format!("--tunnel-token-file {path}: {why}")))
}

/// The flags of the roads, checked before anything is read.
fn check(args: &FunnelArgs) -> Result<(), Refusal> {
    if args.opentunnel && args.tunnel_token_file.is_some() {
        return Err(Refusal::usage(
            "--opentunnel and --tunnel-token-file name two roads: a named tunnel of Cloudflare's, or OpenTunnel's",
        ));
    }
    if args.opentunnel && args.warp {
        return Err(Refusal::usage("--warp reaches Cloudflare's edge: --opentunnel does not take it"));
    }
    Ok(())
}

/// The road of a funnel: the quick tunnel's, or a named one; OpenTunnel's
/// when it is asked, or as the fallback of Q76.
struct Road {
    named: Option<api::Tunnel>,
    warp: bool,
    /// The OpenTunnel service, where the road is on and no token names a tunnel.
    opentunnel: Option<podssh_relay::opentunnel::Service>,
    asked: bool,
}

/// The funnel until it ends or a signal stops it: 130 or 143 then (T-1198).
async fn serve(shown: String, target: Address, road: Road, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let (stop, stopped) = watch::channel(false);
    let signals = crate::stop_signal::Signals::register();
    tokio::spawn(async move {
        match signals {
            Some(mut signals) => drop(signals.next().await),
            None => crate::node_upgrade::stop_signal().await,
        }
        let _ = stop.send(true);
    });
    crate::stop_signal::code_after(serve_road(shown, target, road, stopped, out, err).await)
}

async fn serve_road(
    shown: String,
    target: Address,
    road: Road,
    stopped: watch::Receiver<bool>,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    let dial = dial_of(target);
    let Road { named, warp, opentunnel, asked } = road;
    if let (true, Some(service)) = (asked, opentunnel.clone()) {
        return crate::funnel_opentunnel::serve(&shown, dial, service, None, stopped, out, err).await;
    }
    let refusal = match quick(&shown, dial.clone(), named, warp, stopped.clone(), out, err).await {
        Ok(code) => return code,
        Err(refusal) => refusal,
    };
    match opentunnel {
        // Q76: the quick tunnel could not carry it, so OpenTunnel's road.
        Some(service) => {
            let why = format!("the quick tunnel could not carry the funnel ({})", refusal.message);
            crate::funnel_opentunnel::serve(&shown, dial, service, Some(why), stopped, out, err).await
        }
        None => refusal.report("funnel", err),
    }
}

/// The funnel through a quick tunnel, or the named one of `named`: the exit
/// code once it stopped, or why the edge did not carry it.
async fn quick(
    shown: &str,
    dial: Dial,
    named: Option<api::Tunnel>,
    warp: bool,
    stopped: watch::Receiver<bool>,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<i32, Refusal> {
    let say: Say = Arc::new(|line: String| {
        if !crate::stop_signal::is_noise(&line) {
            podssh_ssh::err_line!("podssh funnel: {line}");
        }
    });
    let (proxy, trust) = (ProxyChoice::FromEnvironment, crate::pairs::trust(None));
    let tunnel = match named {
        Some(tunnel) => tunnel,
        None => match api::request(&trust, &proxy, &*say).await {
            Ok(tunnel) => tunnel,
            Err(api::Failed::ForNow(why)) => return Err(Refusal { message: why, code: sysexits::EX_TEMPFAIL }),
            Err(api::Failed::Refused(why)) => {
                return Err(Refusal { message: why, code: Fault::RelayUnreachable.code() })
            }
        },
    };
    // A quick tunnel's name is said only once the edge registered it (T-1178):
    // a name said before would not serve on a host that reaches no edge.
    let at = match tunnel.hostname.is_empty() {
        true => format!(" at the names that its account routes to the tunnel {}", token::shown_id(&tunnel.id)),
        false => "; its URL follows once Cloudflare's edge registered the tunnel".to_string(),
    };
    let _ = writeln!(err, "podssh funnel: serving {shown} until Ctrl-C{at}");
    let _ = writeln!(err, "podssh funnel: {TLS_LINE}");
    let origin: Arc<dyn Origin> = Arc::new(Funnel::new(dial, say.clone()));
    // Each path is TARGET's: no visitor's WebSocket comes to this closure.
    let visit = Visitors { visit: |_: DuplexStream| async {}, origin: Some(origin) };
    let hostname = tunnel.hostname.clone();
    let connector = Arc::new(Connector {
        account_tag: tunnel.account_tag.clone(),
        secret: tunnel.secret.clone(),
        tunnel_id: tunnel.id,
        client_id: rand::random::<[u8; 16]>(),
        version: format!("podssh {}", env!("CARGO_PKG_VERSION")),
        arch: crate::node_quick::arch(),
    });
    let roads = crate::node_quick::edge_roads(proxy, WarpRoad::new(warp), say.clone());
    // The URL goes out once the edge registered the tunnel, so that a
    // funnel that falls back on OpenTunnel (Q76) prints one URL, which serves.
    let (told, mut first) = oneshot::channel::<()>();
    let ready = Box::new(move || {
        crate::detach::ready("funnel");
        let _ = told.send(());
    });
    let connections = crate::node_quick::CONNECTIONS;
    let keep = Keep { connector, visit, roads, say: say.clone(), ready, connections };
    let keeping = keep::keep(keep, stopped);
    tokio::pin!(keeping);
    let mut printed = false;
    let kept = loop {
        tokio::select! {
            kept = &mut keeping => break kept,
            got = &mut first, if !printed => {
                printed = true;
                if got.is_ok() && !hostname.is_empty() {
                    let _ = writeln!(err, "podssh funnel: serving {shown} at https://{hostname}");
                    let _ = writeln!(out, "https://{hostname}");
                    let _ = out.flush();
                }
            }
        }
    };
    let message = match kept {
        Ok(()) => {
            say("stopped".into());
            return Ok(0);
        }
        Err(Gone::Refused(message)) => return Err(Refusal { message, code: Fault::Auth.code() }),
        Err(Gone::Unreached(why)) => format!(
            "{why}; a funnel needs port 7844 of Cloudflare's edge: UDP for QUIC, TCP directly or through a proxy \
             that allows it, or TCP inside WARP's tunnel"
        ),
    };
    Err(Refusal { message, code: Fault::RelayUnreachable.code() })
}

/// A socket path that is not there, refused at the start as `podssh pipe`
/// does (69), not at each visitor (502). Only a missing file: a socket
/// that nobody serves yet may come up while the funnel runs.
#[cfg(unix)]
fn missing_socket(target: &Address) -> Option<Refusal> {
    let Address::Unix(path) = target else { return None };
    if path.starts_with('@') {
        return None;
    }
    let e = std::fs::symlink_metadata(path).err().filter(|e| e.kind() == std::io::ErrorKind::NotFound)?;
    let message = format!("unix-connect:{path}: {}", podssh_ws::text::said(&e));
    Some(Refusal { message, code: crate::exitmap::sysexits::EX_UNAVAILABLE })
}

#[cfg(not(unix))]
fn missing_socket(_: &Address) -> Option<Refusal> {
    None
}

/// A new connection to `target` for each request.
fn dial_of(target: Address) -> Dial {
    Arc::new(move || {
        let target = target.clone();
        Box::pin(async move { open(&target).await }) as Dialed
    })
}

async fn open(target: &Address) -> Result<Box<dyn Stream>, String> {
    let end = match target {
        Address::Tcp { host, port } => crate::pipe::remote::tcp_dial(host, *port)
            .await
            .map_err(|e| crate::pipe::remote::tcp_failure(host, *port, e.as_ref()))?,
        Address::Unix(path) => crate::pipe::unix::connect(path)
            .await
            .map_err(|e| format!("unix-connect:{path}: {}", podssh_ws::text::said(&e)))?,
        Address::Exec(words) => {
            crate::pipe::local::exec(words, &crate::pipe::local::socketpair).map_err(|unopened| unopened.why)?
        }
        _ => return Err(format!("{target:?} is no funnel's TARGET")),
    };
    Ok(Box::new(Joined::of(end)))
}

/// An end of `podssh pipe` as one stream; a program's child is waited for
/// once the stream goes, so that none stays a zombie.
struct Joined {
    io: tokio::io::Join<crate::pipe::pump::Reader, crate::pipe::pump::Writer>,
    child: Option<tokio::process::Child>,
}

impl Joined {
    fn of(end: End) -> Joined {
        Joined { io: tokio::io::join(end.read, end.write), child: end.child }
    }
}

impl Drop for Joined {
    fn drop(&mut self) {
        if let Some(mut child) = self.child.take() {
            if let Ok(handle) = tokio::runtime::Handle::try_current() {
                handle.spawn(async move {
                    let _ = child.wait().await;
                });
            }
        }
    }
}

impl AsyncRead for Joined {
    fn poll_read(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.io).poll_read(cx, buf)
    }
}

impl AsyncWrite for Joined {
    fn poll_write(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &[u8]) -> Poll<std::io::Result<usize>> {
        Pin::new(&mut self.io).poll_write(cx, buf)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.io).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.io).poll_shutdown(cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_target_is_tcp_a_unix_socket_or_a_program() {
        assert_eq!(target_of("127.0.0.1:8080").unwrap(), Address::Tcp { host: "127.0.0.1".into(), port: 8080 });
        assert!(matches!(target_of("tcp:example.org:80").unwrap(), Address::Tcp { .. }));
        assert!(matches!(target_of("unix-connect:/run/app.sock").unwrap(), Address::Unix(_)));
        assert!(matches!(target_of("exec:python3 -m http.server").unwrap(), Address::Exec(_)));
        for refused in ["stdio", "node:lab", "tcp-listen:8080", "no-port-here"] {
            assert!(target_of(refused).is_err(), "{refused}");
        }
    }

    /// Each refusal of a TARGET is in funnel's words (T-1020): a bad port as
    /// tcp: says it, in the words typed, and no word of pipe's kinds.
    #[test]
    fn a_target_that_is_refused_says_why_in_funnel_s_words() {
        let rows = [
            ("127.0.0.1:99999", "127.0.0.1:99999: \"99999\" is not a port"),
            ("127.0.0.1:0", "127.0.0.1:0: \"0\" is not a port"),
            ("nothost", "nothost: a funnel's TARGET is HOST:PORT, tcp:HOST:PORT, unix-connect:PATH or exec:CMD"),
            ("stdio", "stdio: a funnel's TARGET is HOST:PORT, tcp:HOST:PORT, unix-connect:PATH or exec:CMD"),
            ("tcp:h.example:x", "tcp:h.example:x: \"x\" is not a port"),
        ];
        for (text, says) in rows {
            let refusal = target_of(text).unwrap_err();
            assert_eq!((refusal.code, refusal.message.as_str()), (64, says), "{text}");
            assert!(!refusal.message.contains("fd:N"), "pipe's kinds: {}", refusal.message);
        }
    }

    #[test]
    fn opentunnel_takes_no_token_file_and_no_warp() {
        let base = || FunnelArgs { target: Some("127.0.0.1:8080".into()), opentunnel: true, ..FunnelArgs::default() };
        assert!(check(&base()).is_ok());
        for (flag, args) in [
            ("--tunnel-token-file", FunnelArgs { tunnel_token_file: Some("token".into()), ..base() }),
            ("--warp", FunnelArgs { warp: true, ..base() }),
        ] {
            let refusal = check(&args).unwrap_err();
            assert_eq!(refusal.code, 64, "{flag}: {}", refusal.message);
            assert!(refusal.message.contains(flag), "{flag}: {}", refusal.message);
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_socket_that_is_not_there_is_refused_at_the_start_as_pipe_refuses_it() {
        let gone = Address::Unix("/nonexistent/podssh.sock".into());
        let refusal = missing_socket(&gone).expect("a refusal");
        assert_eq!(refusal.code, 69);
        assert!(refusal.message.starts_with("unix-connect:/nonexistent/podssh.sock: "), "{}", refusal.message);
        assert!(!refusal.message.contains("os error"), "{}", refusal.message);
        // A file is no refusal here, nor a name of the abstract namespace, nor a TCP target.
        assert!(missing_socket(&Address::Unix("/".into())).is_none());
        assert!(missing_socket(&Address::Unix("@podssh".into())).is_none());
        assert!(missing_socket(&Address::Tcp { host: "127.0.0.1".into(), port: 1 }).is_none());
    }
}
