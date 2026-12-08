//! The documents of a name of one road (T-1145): where the role serves a
//! deployment's DERP or iroh relay too, the name that a client asked for
//! decides the subject of `/llms.txt` and `/llms-full.txt`, as a deployment
//! gives each relay a name of its own (a label `ts` for DERP, `iroh` for
//! iroh's relay). The other roads of the host follow, short. A name of no
//! such label gets the relay's document of before, whose headings
//! `podssh relay spec` checks. The deployment's own host of each road
//! (`--fallback ROAD=URL`) is the full guide and the fallback; the role names
//! no host that its owner did not give.

use std::fmt::Write as _;
use std::sync::OnceLock;

use crate::serve::{Config, Mint, CONTRACT};

/// The deployment's own host of each road, as `--fallback` names it.
pub struct Fallbacks {
    pub forward: OnceLock<String>,
    pub derp: OnceLock<String>,
    pub iroh: OnceLock<String>,
}

/// The fallbacks of this process's role.
pub static FALLBACKS: Fallbacks = Fallbacks { forward: OnceLock::new(), derp: OnceLock::new(), iroh: OnceLock::new() };

/// The port of the role's listener of plain HTTP (`--http-listen`), once bound.
pub static PORT_80: OnceLock<u16> = OnceLock::new();

/// The road whose document a name gets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Subject {
    Forward,
    Derp,
    Iroh,
}

/// The subject of `host`: DERP at a name with the label `ts` where DERP is
/// on, iroh's relay at one with the label `iroh` where it is on, else the
/// forward road.
pub fn subject(host: &str, derp: bool, iroh: bool) -> Subject {
    let labelled = |word: &str| name_of(host).split('.').any(|label| label.eq_ignore_ascii_case(word));
    match () {
        () if derp && labelled("ts") => Subject::Derp,
        () if iroh && labelled("iroh") => Subject::Iroh,
        () => Subject::Forward,
    }
}

/// The name of an authority, its port cut.
pub fn name_of(host: &str) -> &str {
    match host.rsplit_once(':') {
        Some((name, port)) if !name.contains(':') && port.parse::<u16>().is_ok() => name,
        _ => host,
    }
}

/// The document of `subject` at `host`: the index, or with `full` the
/// whole one, whose last part names the host's other roads.
pub fn document(cfg: &Config, host: &str, subject: Subject, full: bool) -> String {
    let mut out = String::with_capacity(4096);
    match subject {
        Subject::Derp => derp(&mut out, cfg, host),
        Subject::Iroh => iroh(&mut out, cfg, host),
        Subject::Forward => return out,
    }
    let others = if full { others_full } else { others_short };
    others(&mut out, host, subject);
    out
}

/// The fallback of a road, its trailing `/` cut.
fn fallback(of: &OnceLock<String>) -> Option<&str> {
    of.get().map(|url| url.trim_end_matches('/'))
}

fn row(out: &mut String, what: &str, at: &str) {
    let _ = writeln!(out, "| {what} | {at} |");
}

fn derp(out: &mut String, cfg: &Config, host: &str) {
    let name = name_of(host);
    let home = fallback(&FALLBACKS.derp);
    let _ = writeln!(out, "# {host} — Tailscale DERP relay\n");
    let _ = writeln!(
        out,
        "> A DERP relay for any tailnet: a `podssh relay serve` role ({}). Tailscale's clients reach it at\n\
         > `https://{host}/derp`.",
        cfg.version
    );
    if let Some(home) = home {
        let _ = writeln!(out, "> The deployment's guide, [{home}/llms.txt]({home}/llms.txt), is the full guide.");
    }
    out.push_str("\n## Addresses\n\n| What | Address |\n| --- | --- |\n");
    row(out, "DERP", &format!("https://{host}/derp (`Upgrade: DERP`, or a WebSocket of the subprotocol `derp`)"));
    row(out, "Probes", &format!("https://{host}/derp/probe, https://{host}/derp/latency-check"));
    if let Some(port) = PORT_80.get() {
        let shown = if *port == 80 { name.to_string() } else { format!("{name}:{port}") };
        row(out, "Captive-portal check (plain HTTP)", &format!("http://{shown}/generate_204"));
    }
    if let Some(port) = super::UDP_PORTS.stun.get() {
        row(out, "STUN (UDP)", &format!("{name}:{port}"));
    }
    row(out, "Liveness and roads", &format!("https://{host}/health"));
    out.push_str("\n## Admission\n\n");
    match home {
        Some(home) => {
            let _ = writeln!(
                out,
                "- Self-service, for each node's key: `curl -sS -X POST {home}/v1/admit --data \"$(tailscale status \
                 --json | jq -r .Self.PublicKey)\"`. This host reads the deployment's list each 60 s, so it takes a \
                 key within about 2 minutes; until then it closes the node's link with `1008 not authorized`.\n\
                 - `podssh ts` admits its own key before it dials.\n\n## DERP map\n\n\
                 - `{home}/derpmap.json`: this deployment's regions, this host among them.\n\n## Fallback\n\n\
                 - `{home}`: the deployment's own relay, over a WebSocket, where this host cannot be reached."
            );
        }
        None => {
            out.push_str("- This host admits the node keys that its owner lists; a key that it does not list is closed with `1008 not authorized`.\n");
        }
    }
}

fn iroh(out: &mut String, cfg: &Config, host: &str) {
    let name = name_of(host);
    let home = fallback(&FALLBACKS.iroh);
    let _ = writeln!(out, "# {host} — iroh relay\n");
    let _ = writeln!(
        out,
        "> A relay of iroh 1.6 (its relay protocol, v1 to v3): a `podssh relay serve` role ({}). Its relay URL is\n\
         > `https://{host}`.",
        cfg.version
    );
    if let Some(home) = home {
        let _ = writeln!(out, "> The deployment's guide, [{home}/llms.txt]({home}/llms.txt), is the full guide.");
    }
    out.push_str("\n## Addresses\n\n| What | Address |\n| --- | --- |\n");
    row(out, "Relay URL", &format!("https://{host} (iroh adds `/relay`)"));
    row(out, "Latency probe", &format!("https://{host}/ping"));
    row(out, "Captive-portal check", &format!("https://{host}/generate_204"));
    if let Some(port) = super::UDP_PORTS.qad.get() {
        row(out, "QUIC address discovery (UDP)", &format!("{name}:{port}"));
    }
    row(out, "Liveness and roads", &format!("https://{host}/health"));
    out.push_str("\n## Tokens\n\n");
    if cfg.tokens.owns(crate::serve::tokens::Scope::Iroh) {
        let _ = writeln!(
            out,
            "- An `iroh` token: `POST https://{host}/v1/mint` with `{{}}` answers `{{token, expires, scope}}`, the \
             scope `iroh` at this name."
        );
        if let Some(home) = home {
            let _ = writeln!(out, "- A token of `{home}/v1/mint` is taken here too, and one of this host there.");
        }
        out.push_str(
            "- Send it as `Authorization: Bearer TOKEN` (iroh 1.6: `RelayConfig::new(url, None).with_auth_token(token)`)\n  \
             or as `?token=TOKEN`; an upgrade with none is refused `401`.\n",
        );
    } else {
        let _ = match cfg.mint {
            Mint::Anyone => writeln!(out, "- None: this host admits each endpoint."),
            _ => writeln!(out, "- None: this host admits the endpoints that its owner lists, by their keys."),
        };
    }
    if let Some(home) = home {
        let _ = writeln!(
            out,
            "\n## Fallback\n\n- `{home}`: the deployment's own relay, where this host cannot be reached."
        );
    }
}

/// The host's other roads, a line each.
fn others_short(out: &mut String, host: &str, subject: Subject) {
    out.push_str("\n## Also on this host\n\n");
    let _ = writeln!(
        out,
        "- A WebSocket ⇄ TCP relay of contract {CONTRACT}: `wss://{host}/connect/<host>/<port>`, a `forward` token \
         from `POST https://{host}/v1/mint` in `X-Relay-Token` or `?token=`."
    );
    let meet = crate::serve::meet::doc(host);
    if subject != Subject::Iroh && meet["iroh"].is_string() {
        let _ = writeln!(out, "- An iroh relay at `https://{host}`.");
    }
    if subject != Subject::Derp && meet["derp"].is_string() {
        let _ = writeln!(out, "- DERP at `https://{host}/derp`.");
    }
    let _ = writeln!(out, "- [The whole document of this name](https://{host}/llms-full.txt)");
}

/// The host's other roads with their addresses: the relay's own table.
fn others_full(out: &mut String, host: &str, subject: Subject) {
    others_short(out, host, subject);
    if let Some(home) = fallback(&FALLBACKS.forward) {
        let _ = writeln!(out, "- The WebSocket ⇄ TCP relay's own guide: [{home}/llms.txt]({home}/llms.txt)");
    }
    out.push('\n');
    out.push_str("| What | Address |\n| --- | --- |\n");
    row(out, "Arbitrary target (WebSocket)", &format!("wss://{host}/connect/<host>/<port>"));
    row(out, "Reverse node", &format!("wss://{host}/v1/node/<name>"));
    row(out, "Reverse operator", &format!("wss://{host}/v1/connect/<name>"));
    row(out, "Agent-created pair", &format!("https://{host}/v1/pair (POST)"));
    row(out, "Token mint", &format!("https://{host}/v1/mint (POST)"));
    row(out, "Machine-readable pool + limits", &format!("https://{host}/relays.json"));
}
