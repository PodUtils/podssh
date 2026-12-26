//! The warm connection of a test: russh's client, logged in to the kit's
//! sshd, as an upstream of the endpoint.

#![allow(dead_code)]

use std::sync::Arc;
use std::time::Duration;

use podssh_ssh::russh::keys::{PrivateKey, PrivateKeyWithHashAlg, PublicKeyOrCertificate};
use podssh_ssh::russh::{self, client, Channel};
use podssh_ssh::warm::over::{Over, Ports};

use super::warm_kit::{Link, Sshd};

impl Sshd {
    /// russh's client logged in to this server, as an upstream with `places`
    /// sessions at once.
    pub async fn over(&self, places: usize, delay: Option<Duration>) -> Warm {
        let tcp = tokio::net::TcpStream::connect(("127.0.0.1", self.port)).await.expect("sshd is there");
        tcp.set_nodelay(true).expect("no delay");
        let ports = Arc::new(Ports::default());
        let (config, far) = (Arc::new(client::Config::default()), Far { ports: ports.clone() });
        let mut handle = match delay {
            None => client::connect_stream(config, tcp, far).await,
            Some(delay) => client::connect_stream(config, Link { delay, rate: None }.carry(tcp), far).await,
        }
        .expect("a connection");
        let text = std::fs::read_to_string(self.dir.0.join("id")).expect("the key");
        let login = PrivateKeyWithHashAlg::new(Arc::new(PrivateKey::from_openssh(text).expect("a key")), None);
        assert!(handle.authenticate_publickey(self.user.as_str(), login).await.expect("an answer").success());
        let handle = Arc::new(handle);
        let over = Arc::new(Over::new(handle.clone(), ports.clone(), places, "box1"));
        Warm { handle, ports, over }
    }
}

/// A warm connection of a test.
pub struct Warm {
    pub handle: Arc<client::Handle<Far>>,
    pub ports: Arc<Ports>,
    pub over: Arc<Over<Far>>,
}

/// Its handler: any host key, and each channel of `-R` to its listener.
pub struct Far {
    ports: Arc<Ports>,
}

impl client::Handler for Far {
    type Error = russh::Error;

    async fn check_server_key(&mut self, _key: &PublicKeyOrCertificate) -> Result<bool, Self::Error> {
        Ok(true)
    }

    async fn server_channel_open_forwarded_tcpip(
        &mut self,
        channel: Channel<client::Msg>,
        address: &str,
        port: u32,
        from: &str,
        from_port: u32,
        reply: client::ChannelOpenHandle,
        _session: &mut client::Session,
    ) -> Result<(), Self::Error> {
        self.ports.arrived(channel, (address, port), (from, from_port), reply).await;
        Ok(())
    }

    async fn server_channel_open_forwarded_streamlocal(
        &mut self,
        channel: Channel<client::Msg>,
        path: &str,
        reply: client::ChannelOpenHandle,
        _session: &mut client::Session,
    ) -> Result<(), Self::Error> {
        self.ports.arrived_path(channel, path, reply).await;
        Ok(())
    }
}
