//! The start of the layer on the first leg of a session to a node, and what
//! goes with its opening: the first message of the channel, else the first
//! bytes of the application. A round trip less before the far end answers them.

use podssh_relay::session::client::{self, Client, ClientError, Rewound};
use podssh_relay::session::early;
use podssh_relay::session::{Ask, OsEntropy, Settings};
use tokio::io::{AsyncRead, DuplexStream};

/// Where the layer's client starts: on a leg whose far end has not spoken
/// yet, or already started on it, by a caller that read the far end's
/// greeting first (`podssh ssh --upgrade`, T-167).
pub enum Begin {
    Link(DuplexStream),
    Started(Box<client::Client<client::Rewound<DuplexStream>>>),
}

impl From<DuplexStream> for Begin {
    fn from(link: DuplexStream) -> Begin {
        Begin::Link(link)
    }
}

/// What goes with the opening of the layer on the first leg.
pub(crate) enum Early {
    /// The first message of the channel, or nothing.
    Channel(Vec<u8>),
    /// What the application gave before the node greeted: of SSH the line, the
    /// offer and the guessed key. An application has one start here, and a
    /// start that fails ends its session, so no byte of it goes twice.
    Held,
}

/// The client of `link`, started; what goes with the opening comes from
/// `goes_early` or `app`.
pub(super) async fn begin<A: AsyncRead + Unpin>(
    link: Begin,
    goes_early: Early,
    app: &mut early::Early<A>,
    settings: Settings,
) -> Result<Client<Rewound<DuplexStream>>, ClientError> {
    let link = match link {
        Begin::Started(client) => return Ok(*client),
        Begin::Link(link) => Rewound::new(Vec::new(), link),
    };
    match goes_early {
        Early::Channel(first) => client::start_early(link, settings, &mut OsEntropy, &first).await,
        Early::Held if crate::moved::holds() => client::start(link, Ask::New, settings, &mut OsEntropy).await,
        Early::Held => {
            let greeted = app.beside(client::greeted(link)).await?;
            let first = app.first(&settings).to_vec();
            let client = greeted.start_early(Ask::New, settings, &mut OsEntropy, &first).await?;
            app.went(first.len());
            Ok(client)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use podssh_relay::session::{far, keep::Keeper, Role};
    use tokio::io::{duplex, AsyncReadExt, AsyncWriteExt};

    /// What goes with the opening is at the target before the session runs
    /// here, so it waited for no answer; and the session goes on after it.
    #[tokio::test(start_paused = true)]
    async fn the_first_bytes_go_with_the_opening_and_go_once() {
        for of_the_app in [true, false] {
            let settings = Settings::default();
            let (link, node) = duplex(64 * 1024);
            let (target, mut peer) = duplex(64 * 1024);
            tokio::spawn(async move {
                let keeper = Keeper::new(settings.resume_deadline);
                let accepted = far::accept(node, Role::NODE, settings, &keeper.sessions, &mut OsEntropy).await.unwrap();
                keeper.run_new(accepted, target).await
            });
            let (app, mut near) = duplex(64 * 1024);
            let mut app = early::Early::new(app);
            let goes_early = if of_the_app {
                near.write_all(b"first").await.unwrap();
                Early::Held
            } else {
                Early::Channel(b"first".to_vec())
            };
            let client = begin(Begin::Link(link), goes_early, &mut app, settings).await.unwrap();
            let mut got = [0; 5];
            let read = tokio::time::timeout(std::time::Duration::from_secs(1), peer.read_exact(&mut got));
            read.await.expect("before the session runs").unwrap();
            assert_eq!(&got, b"first");
            tokio::spawn(crate::layered::roads::run(client, app, |_| std::future::pending(), |_| {}));
            near.write_all(b" then").await.unwrap();
            peer.read_exact(&mut got).await.unwrap();
            assert_eq!(&got, b" then", "the first bytes again, or none after them");
        }
    }
}
