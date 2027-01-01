//! An operator's channel around the application of a session (T-088): what
//! the layer carries, and the session that runs beside it.

use podssh_relay::e2e::{self, ends};
use podssh_relay::identity::PublicKey;

use super::{check, yes, Bytes, Operator, Session};

/// The stream that the layer, or the relay's leg, carries for `app`: with a
/// channel, the channel's end, and its session to run beside; with none,
/// `app` itself.
pub fn around<A: Bytes + 'static>(
    app: A,
    channel: Option<Operator>,
    say: impl Fn(String) + Send + 'static,
) -> (Box<dyn Bytes>, Option<Session>) {
    let Ends { stream, session, .. } = made(app, channel, say, false);
    (stream, session)
}

/// The lines of the channel that `-v` shows while the session runs: the
/// node answered the net's offer with no document (T-643), and each write of
/// the channel that waited 20 s, to the application or to the layer (T-780).
/// It ends when the session ends.
pub type Told = tokio::sync::mpsc::UnboundedReceiver<String>;

/// The two ends of a channel around an application.
pub struct Ends {
    /// What the layer carries.
    pub stream: Box<dyn Bytes>,
    /// The channel's first message, which goes with the opening of the layer
    /// and does not come out of `stream`; nothing with no channel.
    pub first: Vec<u8>,
    /// The channel's session, to run beside the layer.
    pub session: Option<Session>,
    /// The handshake's lines, for the caller to say at its verbose level.
    pub told: Told,
}

/// [`around`] for a caller that starts the layer after this and gives
/// [`Ends::first`] to its start: a round trip less.
pub fn early<A: Bytes + 'static>(app: A, channel: Option<Operator>, say: impl Fn(String) + Send + 'static) -> Ends {
    made(app, channel, say, true)
}

/// [`around`], with the handshake's lines.
pub fn late<A: Bytes + 'static>(app: A, channel: Option<Operator>, say: impl Fn(String) + Send + 'static) -> Ends {
    made(app, channel, say, false)
}

/// The channel around `app`. Without `early` its first message comes out of
/// the stream, for a layer that started before.
fn made<A: Bytes + 'static>(
    app: A,
    channel: Option<Operator>,
    say: impl Fn(String) + Send + 'static,
    early: bool,
) -> Ends {
    let (tell, told) = tokio::sync::mpsc::unbounded_channel();
    let Some(Operator { identity, expect, route, yes }) = channel else {
        return Ends { stream: Box::new(app), first: Vec::new(), session: None, told };
    };
    // The net's documents for this channel (T-429): a client takes in silence.
    crate::net::admit::install(false);
    // A grant of --grant (T-226), or a bearer of --bearer minted for this
    // channel's binding (T-834), for this run's first channel alone.
    let say = crate::bearer::shared(say);
    let grant = crate::grants::take(&identity.public(), &*say);
    let proof = crate::bearer::proof(grant, identity.public(), say.clone());
    // The node's key, checked, opens the session for the bound of
    // --ConnectTimeout (T-589).
    crate::connect_bound::channel_follows();
    let checked = check(expect, move |line: String| say(line));
    let checked = move |key: &PublicKey| {
        let verdict = checked(key);
        if verdict.is_ok() {
            crate::connect_bound::opened();
            crate::e2e_peer::saw(key);
        }
        verdict
    };
    let tell = move |event: podssh_relay::e2e::Event| {
        let _ = tell.send(event.text);
    };
    let app = yes::Touched { app, yes: yes.clone() };
    let operator = ends::Operator { route, docs: e2e::net::installed(), ..ends::Operator::new(identity) };
    // A first message that cannot be made fails again in the session, which
    // says why.
    let begun = early.then(|| operator.clone().begin().ok()).flatten();
    let first = begun.as_ref().map(|begun| begun.first().to_vec()).unwrap_or_default();
    let (cipher, session): (_, Session) = match begun {
        Some(begun) => {
            let (cipher, session) = begun.bound(app, checked, proof, tell);
            (cipher, Box::pin(session))
        }
        None => {
            let (cipher, session) = operator.bound(app, checked, proof, tell);
            (cipher, Box::pin(session))
        }
    };
    // Its end, for the line of `podssh verify-access` (T-1077).
    let session = async move { crate::e2e_peer::ended(session.await) };
    Ends { stream: Box::new(yes::Hearing::new(cipher, yes)), first, session: Some(Box::pin(session)), told }
}
