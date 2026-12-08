//! Whom `podssh relay serve` mints for (`--mint`, T-448, T-455, T-646), in
//! the words of its first line; the node behind a quick tunnel reads the
//! same words (T-428). Apart from `relay_serve.rs` so that each file stays
//! within 500 lines.

use std::sync::Arc;

use podssh_relay::identity::PublicKey;
use podssh_relay::serve::keys::List;
use podssh_relay::serve::Mint;

use super::keys_url;
use crate::relay_settings::Refusal;

/// The words of `--mint`, as a refusal names them.
const MINT_WORDS: &str = "anyone, nobody, keys:FILE, net or net,keys:FILE, where FILE may be an https:// URL";

/// Who `--mint WORD` mints for: anyone, nobody, the keys of a list (T-448),
/// the members of the net that this host holds (T-455), or both of those
/// (`net,keys:FILE`: FILE is the rest of the word, commas and all), a list
/// of an `https://` URL fetched as `lists` says (T-646); the node behind a
/// quick tunnel reads the same words (T-428), and names its key `me`, which
/// the net's `relay:NODE` names.
pub(crate) fn mint_of(word: &str, me: Option<PublicKey>, lists: &keys_url::Lists) -> Result<Mint, Refusal> {
    let list = |text: &str| {
        let rest = text.strip_prefix("keys:").filter(|rest| !rest.is_empty())?;
        Some(keys_url::list_of(rest, lists))
    };
    let net = |list: Option<List>| Mint::Net(Arc::new(crate::net::mint::Members::new(me)), list);
    match word {
        "anyone" => Ok(Mint::Anyone),
        "nobody" | "none" => Ok(Mint::Nobody),
        "net" => Ok(net(None)),
        word => match (word.strip_prefix("net,").map(list), list(word)) {
            (Some(Some(listed)), _) => Ok(net(Some(listed?))),
            (None, Some(listed)) => Ok(Mint::Keys(listed?)),
            _ => Err(Refusal::usage(format!("--mint {word:?}: {MINT_WORDS}"))),
        },
    }
}

/// Whom `mint` mints for, in the words of the first line. The list and the
/// net's document are read again for each request; here, so that a list
/// that cannot be read, or a net that this host does not hold or that
/// ended, stops the start (78), and whom they hold is said. A list of a URL
/// is read by its first fetch (`keys_url::first`), whose words follow.
pub(crate) fn minting_for(mint: &Mint) -> Result<String, Refusal> {
    Ok(match mint {
        Mint::Anyone => "anyone".to_string(),
        Mint::Nobody => "no one".to_string(),
        Mint::Keys(list) => list_shown(list)?,
        Mint::Net(net, list) => {
            let members = net.shown().map_err(|why| Refusal::config(format!("--mint net: {why}")))?;
            match list {
                Some(list) => format!("{members}; and {}", list_shown(list)?),
                None => members,
            }
        }
    })
}

/// The keys of `list`, in the words of the first line: a file's, read now;
/// a URL's by its host, whose copy has not come.
fn list_shown(list: &List) -> Result<String, Refusal> {
    let List::File(file) = list else { return Ok(format!("the keys of the list at {}", list.shown())) };
    let list = podssh_relay::identity::allow::read(file).map_err(Refusal::config)?;
    let bad = match list.bad_lines() {
        [] => String::new(),
        lines => format!("; {}, and let nobody in", podssh_relay::identity::allow::bad_lines_said(lines)),
    };
    let keys = match list.len() {
        1 => "the one key".to_string(),
        n => format!("the {n} keys"),
    };
    Ok(format!("{keys} of {}{bad}", file.display()))
}
