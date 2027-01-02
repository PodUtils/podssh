//! The role's own `/llms-full.txt` (T-1125): the document of this
//! deployment, made from the role's own facts at each request, in place of
//! the default relay's pinned copy, which named another host, its pool and a
//! platform that the role is not. It keeps the contract's headings and the
//! lines that `podssh relay spec` checks (`crates/podssh-probe/facts`), each
//! number from the role's own constant, so that the check reads a role as it
//! reads the default relay; each other line says what this role serves.
//! Its `/llms.txt` is the short index of the same facts (T-1133): what this
//! host serves, at the name asked for, and where the whole document is.

use std::fmt::Write as _;

use podssh_ws::http::request::Request;

use super::reverse::outbox::BOUND;
use super::reverse::pairs::LIFETIME_MS;
use super::reverse::OPEN_WAIT;
use super::{Config, Mint, CONTRACT};
use crate::reverse::framing::{
    CLOSE_REASON_MAX_BYTES, CLOSE_REASON_MAX_CHARS, CONTROL_FRAME_MAX, NODE_FRAME_MAX_WIRE, NODE_PAYLOAD_MAX,
    OPERATOR_PAYLOAD_MAX, SESSION_ID_LEN,
};

// The documents of a name of DERP or of iroh's relay (T-1145).
#[path = "spec_doc_roads.rs"]
pub mod roads;

/// The road whose own document `host` gets, where it is DERP's or iroh's.
fn road_of(host: &str) -> Option<roads::Subject> {
    let meet = super::meet::doc(host);
    match roads::subject(host, meet["derp"].is_string(), meet["iroh"].is_string()) {
        roads::Subject::Forward => None,
        subject => Some(subject),
    }
}

/// The host of a request that names none, or one that is no authority.
const NO_HOST: &str = "relay.invalid";

/// The document for a request of `head`: its addresses at the authority
/// that the request named, as `/relays.json` names it.
pub fn document(cfg: &Config, head: &Request) -> String {
    let host = authority(head);
    if let Some(subject) = road_of(&host) {
        return roads::document(cfg, &host, subject, true);
    }
    let mut out = String::with_capacity(12 * 1024);
    head_part(&mut out, cfg, &host);
    addresses(&mut out, cfg, &host);
    forward(&mut out, cfg, &host);
    tokens(&mut out, cfg, &host);
    reverse(&mut out, &host);
    close_codes(&mut out);
    protocol(&mut out, cfg);
    limits(&mut out, cfg);
    out
}

/// The request's `Host`, where it is an authority: a name, an address or
/// `[v6]`, with a port or none. Any other text is the client's own and goes
/// into no document.
fn authority(head: &Request) -> String {
    let given = head.header("host").map(str::trim).unwrap_or_default();
    let fits = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b':' | b'[' | b']');
    match !given.is_empty() && given.len() <= 261 && given.bytes().all(fits) {
        true => given.to_ascii_lowercase(),
        false => NO_HOST.to_string(),
    }
}

/// `KiB` for a count of bytes that is a whole number of them.
fn kib(bytes: usize) -> usize {
    bytes / 1024
}

fn head_part(out: &mut String, cfg: &Config, host: &str) {
    let _ = writeln!(out, "# {host} — WebSocket ⇄ TCP relay\n");
    out.push_str("A WebSocket ⇄ TCP relay: binary WebSocket frames carry the raw TCP stream in both directions.\n\n");
    let _ = writeln!(
        out,
        "This deployment: **podssh**, a `podssh relay serve` role ({}), serving the contract of version {CONTRACT}.",
        cfg.version
    );
    out.push_str(
        "Outbound TCP leaves from this host, through the proxy that its environment names for a target where one\n\
         is set. This document is made by the role from its own settings.\n\n",
    );
}

fn addresses(out: &mut String, cfg: &Config, host: &str) {
    out.push_str("## Exact addresses\n\n| What | Address |\n| --- | --- |\n");
    let row = |out: &mut String, what: &str, at: String| {
        let _ = writeln!(out, "| {what} | {at} |");
    };
    row(out, "Full raw Markdown for agents (this document)", format!("https://{host}/llms-full.txt"));
    row(out, "Machine-readable pool + limits", format!("https://{host}/relays.json"));
    row(out, "Diagnostics", format!("https://{host}/trace"));
    row(out, "Liveness", format!("https://{host}/health"));
    row(out, "Token mint", format!("https://{host}/v1/mint (POST)"));
    row(
        out,
        "Arbitrary target (WebSocket)",
        format!("wss://{host}/connect/<host>/<port> — e.g. wss://{host}/connect/example.org/22"),
    );
    row(out, "Reverse node", format!("wss://{host}/v1/node/<name>"));
    row(out, "Reverse operator", format!("wss://{host}/v1/connect/<name>"));
    row(out, "Agent-created pair", format!("https://{host}/v1/pair (POST)"));
    if cfg.resumes.offer()["layer"].as_bool() == Some(true) {
        row(out, "Forward road in podssh's resumable layer", format!("wss://{host}/v1/layer/<host>/<port>"));
    }
    // The meeting points as `/relays.json` names them, each when it is on.
    let meet = super::meet::doc(host);
    if meet["iroh"].is_string() {
        row(out, "iroh's relay protocol", format!("https://{host}/"));
    }
    if meet["derp"].is_string() {
        row(out, "DERP", format!("https://{host}/derp"));
    }
    for (what, at) in udp_roads(host) {
        row(out, what, at);
    }
    out.push('\n');
}

/// The roads of UDP that are on (T-1133): STUN, and iroh's QUIC address
/// discovery, each at its socket's port.
fn udp_roads(host: &str) -> Vec<(&'static str, String)> {
    let name = match host.rsplit_once(':') {
        Some((name, port)) if !name.contains(':') && port.parse::<u16>().is_ok() => name,
        _ => host,
    };
    let mut roads = Vec::new();
    if let Some(port) = UDP_PORTS.stun.get() {
        roads.push(("STUN (UDP)", format!("{name}:{port}")));
    }
    if let Some(port) = UDP_PORTS.qad.get() {
        roads.push(("iroh's QUIC address discovery (UDP)", format!("{name}:{port}")));
    }
    roads
}

/// The ports of the roads of UDP, each set once its socket is bound.
pub struct UdpPorts {
    pub stun: std::sync::OnceLock<u16>,
    pub qad: std::sync::OnceLock<u16>,
}

/// The ports of this process's role.
pub static UDP_PORTS: UdpPorts = UdpPorts { stun: std::sync::OnceLock::new(), qad: std::sync::OnceLock::new() };

/// `/llms.txt` for a request of `head`: the short index of this host, made
/// from the role's own facts at each request (T-1133).
pub fn index(cfg: &Config, head: &Request) -> String {
    use super::tokens::Scope;
    let host = authority(head);
    if let Some(subject) = road_of(&host) {
        return roads::document(cfg, &host, subject, false);
    }
    let mut out = String::with_capacity(2048);
    let _ = writeln!(out, "# {host}\n");
    let _ = writeln!(
        out,
        "> A `podssh relay serve` role ({}): a WebSocket to TCP relay of contract {CONTRACT}, with each road\n\
         > below that its owner turned on. Each line is made from the role's own settings.\n",
        cfg.version
    );
    out.push_str("## Documents\n\n");
    let _ = writeln!(out, "- [The whole document](https://{host}/llms-full.txt): roads, tokens, close codes, limits");
    let _ = writeln!(out, "- [Pool and limits](https://{host}/relays.json)");
    let _ = writeln!(out, "- [Liveness and roads](https://{host}/health)\n");
    out.push_str("## Roads\n\n");
    let _ = writeln!(out, "- Forward: `wss://{host}/connect/<host>/<port>`, with a token in `X-Relay-Token`");
    let _ = writeln!(out, "- Reverse: `wss://{host}/v1/node/<name>` and `wss://{host}/v1/connect/<name>`");
    let meet = super::meet::doc(&host);
    if meet["iroh"].is_string() {
        let token = match cfg.tokens.owns(Scope::Iroh) {
            true => ", with an `iroh` token as `Authorization: Bearer TOKEN` or `?token=TOKEN`",
            false => "",
        };
        let _ = writeln!(out, "- iroh relay: `https://{host}/` (iroh adds `/relay`){token}");
    }
    if meet["derp"].is_string() {
        let _ =
            writeln!(out, "- DERP: `https://{host}/derp` (`Upgrade: DERP`, or a WebSocket of the subprotocol `derp`)");
    }
    for (what, at) in udp_roads(&host) {
        let _ = writeln!(out, "- {what}: `{at}`");
    }
    out.push_str("\n## Tokens\n\n");
    let scope = Scope::of_host(Some(&host), cfg.tokens.owns(Scope::Iroh));
    let _ = match cfg.mint {
        Mint::Nobody => writeln!(out, "- This host mints no token: its owner gives them."),
        _ => writeln!(
            out,
            "- `POST https://{host}/v1/mint` with `{{}}` answers `{{token, expires, scope}}`; at this name, the scope \
             is `{}`.",
            scope.word()
        ),
    };
    out
}

fn forward(out: &mut String, cfg: &Config, host: &str) {
    out.push_str("## Forward transport (generic TCP)\n\n");
    let _ = writeln!(
        out,
        "Open a WebSocket to `wss://{host}/connect/<host>/<port>` with the forward token in\n\
         `X-Relay-Token`. Binary frames are copied to the target TCP socket in order; target bytes\n\
         return as binary frames. A target may speak any TCP protocol."
    );
    let targets = cfg.policy.note();
    let targets = targets.strip_prefix("podssh relay serve: ").unwrap_or(&targets);
    let _ = writeln!(out, "This role dials {targets}.\n");
}

fn tokens(out: &mut String, cfg: &Config, host: &str) {
    out.push_str("## Getting a token\n\n");
    let mint = format!("`curl -sS -X POST \"https://{host}/v1/mint\" -H \"content-type: application/json\" -d '{{}}'`");
    let how = match &cfg.mint {
        Mint::Anyone => format!(
            "- Anyone mints: `POST /v1/mint` with an empty body (`\"{{}}\"` accepted) returns\n  \
             `{{token, expires, scope}}` (`expires` is ms since epoch): {mint}."
        ),
        Mint::Nobody => "- This role mints for no one: `POST /v1/mint` answers 503. Ask whoever gave you this\n  \
                         relay address for a token."
            .to_string(),
        Mint::Keys(_) => "- The keys of the owner's list mint: `POST /v1/mint` answers 401 with a challenge,\n  \
                          which the key signs; a key that is not listed gets 403 with its fingerprint."
            .to_string(),
        Mint::Net(_, list) => format!(
            "- The members of the owner's net mint{}: `POST /v1/mint` answers 401 with a challenge,\n  \
             which the member's key signs; another key gets 403.",
            if list.is_some() { ", and the keys of the owner's list" } else { "" }
        ),
    };
    out.push_str(&how);
    out.push_str(
        "\n- The token is checked at each WebSocket upgrade, not per frame. Send it in `X-Relay-Token`.\n\
         - A `403` that names the target (`not in the ALLOW list`) is this role's policy: a new\n  \
         token will not change it.\n\
         - A pair at `POST /v1/pair` is minted for whom this role mints, by the same rule.\n\n",
    );
}

fn reverse(out: &mut String, host: &str) {
    out.push_str("## Reverse transport (outbound-only nodes)\n\n");
    let _ = writeln!(
        out,
        "`/v1/node/<name>` takes a node's persistent outbound WebSocket, `/v1/connect/<name>` an\n\
         operator's raw-byte session, `GET /v1/status/<name>` gives presence, and `POST /v1/stop/<name>`\n\
         stops a pair and its sessions. `POST https://{host}/v1/pair` returns\n\
         `{{name, node_token, connect_token, stop_token, expires}}` (`expires` ms since epoch, within {} h).\n\
         Beside the contract, with the stop token: `POST /v1/renew/<name>`, `/v1/rotate/<name>`,\n\
         `/v1/halt/<name>` and `/v1/resume/<name>`. Send a token as `X-Relay-Token` or `?token=`.",
        LIFETIME_MS / 3_600_000
    );
    let _ = writeln!(
        out,
        "The node receives JSON control messages `hello`, `open {{id}}` and `close {{id}}`, and replies\n\
         `ready {{id}}` or `reject {{id,reason}}`. Each node binary frame starts with the {SESSION_ID_LEN} ASCII hex\n\
         characters of the session id, followed by up to {} KiB of bytes. The operator leg carries no\n\
         framing: it receives text control frames and sends binary data frames only. A second node\n\
         socket of one name is refused HTTP 409 before accept.\n",
        kib(NODE_PAYLOAD_MAX)
    );
}

fn close_codes(out: &mut String) {
    let _ = writeln!(out, "## Reverse close codes (version {CONTRACT})\n");
    out.push_str("| Code | Reason | Observed by | Meaning and action |\n| --- | --- | --- | --- |\n");
    let open = OPEN_WAIT.as_secs();
    // One row of the table to a line.
    #[rustfmt::skip]
    let rows: [(&str, &str, &str, String); 22] = [
        ("1001", "operator stopped reverse relay", "either", "`POST /v1/stop/<name>` ran. Do not retry it.".into()),
        ("1001", "pair expired", "either", format!("The pair's {} h ended. Make a new pair.", LIFETIME_MS / 3_600_000)),
        ("1003", "unknown session id", "node", "Node frame named a stale or invented id.".into()),
        ("1003", "invalid control json", "node", "Node control was not JSON.".into()),
        ("1003", "invalid session id", "node", format!("Control `id` is not {SESSION_ID_LEN} lowercase hex.")),
        ("1003", "unknown control type", "node", "Control `type` is not `ready`, `reject` or `close`.".into()),
        ("1003", "bad multiplex id", "node", "The binary prefix is not hex. Fix the id prefix.".into()),
        ("1003", "data before ready", "node", "Node data for a session that it never readied.".into()),
        ("1003", "invalid token frame", "node", "A node's frame of leg tokens was not this role's form.".into()),
        ("1003", "invalid spares frame", "node", "A node's frame of readied sessions was not this role's form.".into()),
        ("1003", "binary frames required", "operator", "Operator sent a text frame. The leg is binary-only.".into()),
        ("1008", "wait for ready", "operator", "Operator data before the node readied the session.".into()),
        ("1009", "control frame byte cap", "node", format!("Node control exceeded {} KiB.", kib(CONTROL_FRAME_MAX))),
        (
            "1009",
            "bad multiplex frame",
            "node",
            format!(
                "Node binary frame under {SESSION_ID_LEN} bytes or over {NODE_FRAME_MAX_WIRE} \
                 ({SESSION_ID_LEN}-byte id plus {NODE_PAYLOAD_MAX} payload). Always prefix the full id."
            ),
        ),
        ("1009", "session byte cap", "operator", "One session exceeded `max_reverse_session_bytes`, and this relay has none.".into()),
        ("1009", "frame byte cap", "operator", format!("One frame exceeded {OPERATOR_PAYLOAD_MAX} payload bytes.")),
        ("1011", "relay backpressure", "either", format!("Over {} MiB queued for a slow receiver.", BOUND >> 20)),
        ("1011", "node offline", "operator", "Operator data with no node connected. Retry later.".into()),
        ("1011", "node disconnected", "operator", "The node socket ended. Reconnect the session.".into()),
        ("1011", "socket error", "either", "Transport-level socket error. Reconnect.".into()),
        ("1012", "relay restarting", "either", "A planned stop of this role. Connect again once it is back.".into()),
        (
            "1013",
            "node open timeout",
            "operator",
            format!("No `ready` within {open} s of `open`. The node must answer promptly or the session is reaped."),
        ),
    ];
    for (code, reason, side, meaning) in rows {
        let _ = writeln!(out, "| {code} | {reason} | {side} | {meaning} |");
    }
    let _ = writeln!(
        out,
        "| 1000 or 1011 | node-supplied | operator | A node `close` relays as `1000`, a `reject` as `1011`, each \
         with the node's reason cut to {CLOSE_REASON_MAX_CHARS} chars and {CLOSE_REASON_MAX_BYTES} UTF-8 bytes; the \
         `reject` text frame keeps the whole reason. |\n"
    );
}

fn protocol(out: &mut String, cfg: &Config) {
    let l = &cfg.limits;
    out.push_str("## Request knobs (connect)\n\n| Knob | Meaning |\n| --- | --- |\n");
    out.push_str("| `?family=4` / `?family=6` | dial only that address family of the target |\n");
    out.push_str("| `?dial=lazy` | dial on the first client byte instead of before the upgrade |\n");
    out.push_str("| `?precheck=<ms>` | wait up to ms for the target's first bytes before the upgrade |\n\n");
    out.push_str("## Protocol (for other clients)\n\n");
    let _ = writeln!(
        out,
        "1. `GET <address>` with `Upgrade: websocket`; no subprotocol.\n\
         2. After `101`, **binary** frames carry raw TCP bytes verbatim in both directions.\n\
         3. The TCP connection is dialed before the upgrade by default (timeout {} ms), so a\n   \
         dead target comes back as a plain HTTP `502`; `?dial=lazy` dials on the first client byte instead.\n\
         4. A zero-length keepalive frame every {} s (clients ignore empty payloads).\n\
         5. Failures after `101` close the WebSocket with a reason.\n",
        l.connect.as_millis(),
        l.keepalive.as_secs()
    );
}

fn limits(out: &mut String, cfg: &Config) {
    let l = &cfg.limits;
    out.push_str("## Limits and policy\n\n");
    let _ = writeln!(
        out,
        "- TCP; no UDP on the forward road.\n\
         - Idle sessions end after {} ms of payload inactivity; a session ends after {} min or {} MiB.\n\
         - The current limits are in `/relays.json`, and `/health` names who mints.\n\
         - This role's owner sets its policy and its limits with the flags of `podssh relay serve`.\n\n\
         ## Scope\n\n\
         The forward path reaches the targets that this role's policy allows. The reverse path pairs an\n\
         authenticated outbound-only node with an authenticated operator; the node chooses what local\n\
         service to expose.",
        l.idle.as_millis(),
        l.session.as_secs() / 60,
        l.bytes >> 20
    );
}

#[cfg(test)]
#[path = "spec_doc_tests.rs"]
mod tests;
