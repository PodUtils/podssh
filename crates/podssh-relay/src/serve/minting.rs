//! `POST /v1/mint` (T-169): a token of the scope of the name asked for
//! (T-1133), or of one session (T-326), for the client that the role mints
//! for. Apart from `mod.rs` so that each file stays within 500 lines.

use std::net::IpAddr;

use podssh_ws::http::request;
use tokio::io::{AsyncRead, AsyncWrite};

use super::{answer, body, cleartext, docs, proven, said, tokens, Config, Mint, MINT_BODY};

/// `POST /v1/mint`: `{token, expires, scope}`; with `?once=1`, a token of
/// one session, `"once": true` (T-326). Its line names the client at `from`.
pub(crate) async fn mint<S>(
    stream: &mut S,
    head: &request::Request,
    pending: Vec<u8>,
    cfg: &Config,
    sni: Option<&str>,
    from: Option<IpAddr>,
) where
    S: AsyncRead + AsyncWrite + Unpin,
{
    // The body first: a byte left unread would make the end of the
    // connection a reset, which can lose the answer.
    let sent = match body(stream, head, pending, MINT_BODY, "/v1/mint").await {
        Ok(sent) => sent,
        Err(refusal) => return answer(stream, refusal).await,
    };
    if matches!(cfg.mint, Mint::Nobody) {
        let why = "/v1/mint: this relay mints no token; its owner gives them";
        return answer(stream, request::refusal(503, why, &[])).await;
    }
    // The key that proved itself counts each session of the token (T-636).
    let maker = match proven(cfg, head, sni, "/v1/mint", &sent) {
        Ok(maker) => maker.map(|key| key.fingerprint()),
        Err(refusal) => return answer(stream, refusal).await,
    };
    // A token of one session, which an upgrade spends: the one that the
    // cleartext road asks for, and the only one minted in cleartext.
    if cleartext::once_asked(&head.target) {
        cfg.event_of(&said::Of::client(from), "mint once");
        let body = match cfg.tokens.mint_once(tokens::now_ms()) {
            Ok((token, expires)) => {
                // Its nonce is drawn: no other key holds it.
                if let Some(key) = &maker {
                    cfg.usage.minted(&token, key, expires);
                }
                serde_json::json!({ "token": token, "expires": expires, "scope": "forward", "once": true })
            }
            Err(why) => return answer(stream, request::refusal(503, &format!("/v1/mint: {why}"), &[])).await,
        };
        return answer(stream, docs::json(&body)).await;
    }
    // A name of the iroh relay mints its scope, where the owner keys it (T-1133).
    let asked = head.header("host").or(sni);
    if tokens::Scope::of_host(asked, cfg.tokens.owns(tokens::Scope::Iroh)) == tokens::Scope::Iroh {
        cfg.event_of(&said::Of::client(from), "mint iroh");
        let (token, expires) = cfg.tokens.mint_scope(tokens::Scope::Iroh, tokens::now_ms(), tokens::LIFETIME_MS);
        let body = serde_json::json!({ "token": token, "expires": expires, "scope": "iroh" });
        return answer(stream, docs::json(&body)).await;
    }
    cfg.event_of(&said::Of::client(from), "mint");
    let Some((token, expires)) = forward_token(cfg, maker.as_deref()) else {
        let why = "/v1/mint: mints of one millisecond made one token for several keys; ask again";
        return answer(stream, request::refusal(503, why, &[("Retry-After", "1")])).await;
    };
    let body = serde_json::json!({ "token": token, "expires": expires, "scope": "forward" });
    answer(stream, docs::json(&body)).await;
}

/// A token of the contract's form, and its end, kept for `maker`'s count
/// when a key proved itself (T-636). Two mints in one millisecond make one
/// token, which counts for one key alone, so another key's is made a
/// millisecond shorter, 64 times at most.
fn forward_token(cfg: &Config, maker: Option<&str>) -> Option<(String, u64)> {
    let now = tokens::now_ms();
    for shorter in 0..64 {
        let (token, expires) = cfg.tokens.mint(now, tokens::LIFETIME_MS - shorter);
        let kept = match maker {
            None => true,
            Some(key) => cfg.usage.minted(&token, key, expires),
        };
        if kept {
            return Some((token, expires));
        }
    }
    None
}
