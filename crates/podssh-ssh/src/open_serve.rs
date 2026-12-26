//! What the near end does with a request of `podssh open` (T-1169): the watch that reads the output
//! (`Watch`), and one request served beside the session. A `localhost` URL gets a forward of the
//! same port first, made as `~C -L` makes one, so that the opener shows the host's service on this
//! host; a file is fetched over SFTP on the session's own connection (no second connection) into a
//! private directory that the end of the session removes. The caller's [`Opener`] starts the
//! program that shows it; nothing the host sends is ever run.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use russh::client::Handle;

use crate::escape_command::Commands;
use crate::handler::Client;
use crate::log::Log;
use crate::open_fetch;
use crate::open_wire::{self, Ask, Scanner, Target};

/// The requests of one session that are served; later ones are said and ignored, so that output
/// that a hostile host controls cannot open windows without end.
pub const LIMIT: usize = 32;

/// What the opener is given.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Opened {
    /// An http or https URL.
    Url(String),
    /// A file of this host's own, in a private directory.
    Path(PathBuf),
}

/// The caller's program that shows a URL or a file, or says that there is none.
pub trait Opener: Send + Sync {
    fn open(&self, what: Opened);
}

/// The caller's [`Opener`], which a session's watch uses.
#[derive(Clone)]
pub struct OpenHandle(pub Arc<dyn Opener>);

impl std::fmt::Debug for OpenHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("OpenHandle")
    }
}

/// What the requests of a session share.
pub struct Shared {
    opener: Arc<dyn Opener>,
    commands: Option<Commands>,
    /// The ports that a forward serves already.
    ports: Mutex<HashSet<u16>>,
    /// The directories of fetched files.
    dirs: Mutex<Vec<PathBuf>>,
    count: AtomicUsize,
}

impl Drop for Shared {
    fn drop(&mut self) {
        for dir in self.dirs.get_mut().unwrap_or_else(|e| e.into_inner()).iter() {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}

/// The session's reading of its output for requests.
pub struct Watch {
    scanner: Scanner,
    asked: Vec<Ask>,
    shared: Arc<Shared>,
}

impl Watch {
    pub fn new(opener: &OpenHandle, commands: Option<Commands>) -> Self {
        let shared = Shared {
            opener: opener.0.clone(),
            commands,
            ports: Mutex::default(),
            dirs: Mutex::default(),
            count: AtomicUsize::new(0),
        };
        Watch { scanner: Scanner::default(), asked: Vec::new(), shared: Arc::new(shared) }
    }

    /// The output without the requests in it.
    pub fn output(&mut self, data: &[u8]) -> Vec<u8> {
        let (out, asks) = self.scanner.feed(data);
        self.asked.extend(asks);
        out
    }

    /// The requests that came since the last call, each with what it shares.
    pub fn take(&mut self) -> Vec<(Ask, Arc<Shared>)> {
        self.asked.drain(..).map(|ask| (ask, self.shared.clone())).collect()
    }
}

/// One request, until its forward ends (the session's end) or at once.
pub async fn serve(ask: Ask, how: Arc<Shared>, handle: &Handle<Client>, log: &Arc<Log>) {
    let n = how.count.fetch_add(1, Ordering::SeqCst);
    if n >= LIMIT {
        if n == LIMIT {
            log.info(&format!(
                "podssh open: more than {LIMIT} requests from the host in this session; the rest are ignored"
            ));
        }
        return;
    }
    match ask {
        Ask::Url(url) => url_request(&url, &how, handle, log).await,
        Ask::File(path) => match open_fetch::fetch(handle, &path, &how.dirs).await {
            Ok(file) => {
                log.info(&format!("podssh open: opening {} from the host", file.display()));
                how.opener.open(Opened::Path(file));
            }
            Err(why) => log.info(&format!("podssh open: {path}: {why}")),
        },
    }
}

async fn url_request(url: &str, how: &Shared, handle: &Handle<Client>, log: &Arc<Log>) {
    let port = match open_wire::target(url) {
        Err(why) => return log.info(&format!("podssh open: not opened: {why}")),
        Ok(Target::Plain) => {
            log.info(&format!("podssh open: opening {url}"));
            return how.opener.open(Opened::Url(url.to_string()));
        }
        Ok(Target::Local(port)) => port,
    };
    let Some(commands) = &how.commands else {
        return log.info("podssh open: not opened: this session adds no forward");
    };
    let new = how.ports.lock().unwrap_or_else(|e| e.into_inner()).insert(port);
    if !new {
        log.info(&format!("podssh open: opening {url}; port {port} is forwarded already"));
        return how.opener.open(Opened::Url(url.to_string()));
    }
    // The same port here: a port that something here holds is refused, as the page would be that
    // program's and not the host's. Held on one of the two loopback addresses is held: a browser
    // takes either for `localhost`.
    let made = match commands.0.held(port) {
        Some(why) => Err(why),
        None => commands.0.local(&format!("{port}:127.0.0.1:{port}"), false).await,
    };
    match made {
        Ok(forward) => {
            log.info(&format!("podssh open: forwarding port {port} to the host's 127.0.0.1:{port}, and opening {url}"));
            how.opener.open(Opened::Url(url.to_string()));
            crate::local::serve(handle, std::slice::from_ref(&forward), log).await;
        }
        Err(why) => {
            how.ports.lock().unwrap_or_else(|e| e.into_inner()).remove(&port);
            log.info(&format!("podssh open: not opened: port {port} cannot be forwarded here: {why}"));
        }
    }
}
