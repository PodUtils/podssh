//! The certificate of `podssh relay serve` (T-447): from `--cert` and
//! `--key`, or from ACME (`--acme NAME`); read again on SIGHUP, and, for
//! files, when either changed, which a host with no SIGHUP (Windows) needs.
//! The handshakes after a read take the new pair; a pair that does not load
//! is said, and the one of before stays; a connection that is open keeps its
//! own.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime};

use podssh_relay::serve::http2::H2;
use podssh_ws::tls_server::{Served, ACME_TLS_1, HTTP1};

use crate::acme::{self, certs::Leaf, Acme};
use crate::relay_settings::Refusal;

/// How often the files of `--cert` and `--key` are looked at.
pub const WATCH: Duration = Duration::from_secs(60);

/// Where the certificate comes from, as the flags say.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    Files {
        cert: String,
        key: String,
    },
    /// Each `--acme` name, one certificate for each (T-1133).
    Acme {
        names: Vec<String>,
        directory: Option<String>,
        ca_file: Option<String>,
    },
}

impl Source {
    /// The source of the flags, or the usage error that says which to give.
    pub fn of(s: &super::ServeArgs, ca_file: Option<&str>) -> Result<Source, Refusal> {
        if s.acme_directory.is_some() && s.acme.is_empty() {
            return Err(Refusal::usage("--acme-directory goes with --acme NAME"));
        }
        let mut names: Vec<String> = Vec::new();
        for name in &s.acme {
            let name = acme_name(name)?;
            if !names.contains(&name) {
                names.push(name);
            }
        }
        match (s.cert.as_deref(), s.key.as_deref(), names.first()) {
            (None, None, Some(_)) => {
                Ok(Source::Acme { names, directory: s.acme_directory.clone(), ca_file: ca_file.map(str::to_string) })
            }
            (_, _, Some(_)) => Err(Refusal::usage(
                "--acme takes its certificate from the CA, and --cert and --key name files: give one or the other",
            )),
            // --ca-file is the trust of a list of keys at a URL too (T-646),
            // and of DERP's list of node keys (T-1133).
            (Some(cert), Some(key), None)
                if ca_file.is_none() || super::keys_url::named(s.mint.as_deref()) || s.derp_keys_url.is_some() =>
            {
                Ok(Source::Files { cert: cert.to_string(), key: key.to_string() })
            }
            (Some(_), Some(_), None) => Err(Refusal::usage(
                "--ca-file goes with serve only beside --acme, as the trust of the ACME directory, or beside --mint \
                 keys:https://... or --derp-keys-url, as the trust of the list",
            )),
            _ => Err(Refusal::usage(
                "serve needs --cert FILE and --key FILE: a certificate chain and its P-256 key, in PEM; or --acme \
                 NAME, a certificate for NAME from an ACME CA",
            )),
        }
    }
}

/// The mode of `path` where others than its owner may read or write it.
#[cfg(unix)]
fn open_to_others(path: &str) -> Option<u32> {
    use std::os::unix::fs::PermissionsExt;
    let mode = std::fs::metadata(path).ok()?.permissions().mode() & 0o7777;
    (mode & 0o077 != 0).then_some(mode)
}

/// Windows keeps no such mode bits; its ACL is the user's own.
#[cfg(not(unix))]
fn open_to_others(_path: &str) -> Option<u32> {
    None
}

/// NAME of `--acme`: a DNS name of two labels at least, lower-cased, with no
/// wildcard and no address, as TLS-ALPN-01 validates it on port 443.
pub fn acme_name(text: &str) -> Result<String, Refusal> {
    let name = text.trim_end_matches('.').to_ascii_lowercase();
    let label = |l: &str| {
        (1..=63).contains(&l.len())
            && l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            && !l.starts_with('-')
            && !l.ends_with('-')
    };
    let labels: Vec<&str> = name.split('.').collect();
    let numeric = labels.last().is_some_and(|l| l.bytes().all(|b| b.is_ascii_digit()));
    if name.len() > 253 || labels.len() < 2 || !labels.iter().all(|l| label(l)) || numeric {
        return Err(Refusal::usage(format!(
            "--acme {text:?}: a DNS name of this host, as relay.example.org, with no wildcard and no address; the CA \
             reaches it on port 443"
        )));
    }
    Ok(name)
}

/// The most bytes of `--cert` or `--key`: a chain of a few certificates
/// and its key, in PEM, fit many times over.
const PEM_MOST: u64 = 1 << 20;

/// The files read again, and what they held when they were read last.
#[derive(Debug)]
struct Files {
    cert: PathBuf,
    key: PathBuf,
    seen: Mutex<Option<Stamp>>,
}

/// The modification time and the length of each file.
type Stamp = [(Option<SystemTime>, u64); 2];

impl Files {
    fn stamp(&self) -> Stamp {
        let of = |p: &PathBuf| std::fs::metadata(p).map(|m| (m.modified().ok(), m.len())).unwrap_or((None, 0));
        [of(&self.cert), of(&self.key)]
    }

    fn shown(&self) -> String {
        if self.cert == self.key {
            self.cert.display().to_string()
        } else {
            format!("{} and {}", self.cert.display(), self.key.display())
        }
    }

    /// Read the pair, and keep what the files held, also when it failed,
    /// so that the watch says a failure once.
    fn load(&self) -> Result<(Arc<rustls::sign::CertifiedKey>, Leaf), String> {
        *self.seen.lock().unwrap_or_else(PoisonError::into_inner) = Some(self.stamp());
        // Each line names which file it is about (T-1014): ACME keeps both in one.
        let (cert_is, key_is) = match self.cert == self.key {
            true => ("the certificate and its key", "the certificate and its key"),
            false => ("the certificate", "the key"),
        };
        // A FIFO or a device is refused at once, and no file is read past a
        // chain's bound (T-1235).
        let read = |what: &str, p: &PathBuf| {
            crate::secret_file::read_public(p, PEM_MOST).map_err(|e| {
                format!("{what} {}: {}{}", p.display(), crate::secret_file::public_said(p, &e), after_drop(&e))
            })
        };
        let (cert, key) = (read(cert_is, &self.cert)?, read(key_is, &self.key)?);
        acme::certs::load(&cert, &key).map_err(|e| format!("{}: {}", self.shown(), podssh_ws::text::said(&e)))
    }

    fn changed(&self) -> bool {
        *self.seen.lock().unwrap_or_else(PoisonError::into_inner) != Some(self.stamp())
    }
}

/// Why a file read at the start is refused now: the role gave up the
/// capabilities of its start after the bind (T-629), and a root with no
/// `CAP_DAC_OVERRIDE` reads a file of another owner only as its mode says.
fn after_drop(e: &std::io::Error) -> &'static str {
    if e.kind() == std::io::ErrorKind::PermissionDenied && crate::harden::dropped() {
        AFTER_DROP
    } else {
        ""
    }
}

const AFTER_DROP: &str =
    " (the role gave up its capabilities after the bind: the file's owner and mode must let this user read it)";

/// The certificate of the role, and how it is kept.
pub struct Certs {
    /// The pair of the files, or of the first `--acme` name.
    pub served: Arc<Served>,
    files: Files,
    acme: Option<Acme>,
    /// The certificate of each further `--acme` name (T-1133).
    others: Vec<Other>,
    /// What the first line of the role says of its certificate.
    pub shown: String,
}

/// The certificate of one further `--acme` name, kept as the first's.
struct Other {
    served: Arc<Served>,
    files: Files,
    acme: Acme,
}

/// One name's certificate from ACME: its pair served, its file, its client
/// and its words, `with ...` or `asking ...`.
fn ordered(name: &str, directory: Option<&str>, ca_file: Option<&str>) -> Result<Other, Refusal> {
    let trust = crate::pairs::trust(ca_file);
    let ca = acme::new(name, directory, trust)?;
    let path = ca.store.pem_path();
    let files = Files { cert: path.clone(), key: path.clone(), seen: Mutex::new(None) };
    Ok(Other { served: Served::new(None), files, acme: ca })
}

impl Other {
    /// The pair kept for the name, served at once; the words of the start.
    fn held(&self) -> String {
        let (host, name) = (self.acme.host(), self.acme.names.to_string());
        let shown = match self.acme.held(acme::order::now_secs()) {
            Ok(Some((pair, leaf))) => {
                self.served.set(pair);
                format!("with the certificate from ACME at {host} {}", acme::about(&leaf))
            }
            Ok(None) => format!("asking ACME at {host} for {name}"),
            Err(why) => format!("asking ACME at {host} for {name} ({why})"),
        };
        format!("{shown}, kept in {}", self.files.cert.display())
    }

    fn leaf(&self) -> Option<Leaf> {
        let pair = self.served.current()?;
        acme::certs::leaf(pair.cert.first()?.as_ref()).ok()
    }
}

impl Certs {
    /// The certificate of `source`, read now: a pair of files that does not
    /// load stops the start (78); ACME's that is not kept yet is ordered
    /// once the role listens.
    pub fn open(source: Source) -> Result<Certs, Refusal> {
        match source {
            Source::Files { cert, key } => {
                let files = Files { cert: cert.into(), key: key.clone().into(), seen: Mutex::new(None) };
                let (pair, leaf) = files.load().map_err(Refusal::config)?;
                let mut shown = format!("with the certificate of {} {}", files.shown(), acme::about(&leaf));
                // The help asks a key that only its owner reads (T-827): said, as the role starts.
                if let Some(mode) = open_to_others(&key) {
                    shown.push_str(&format!(
                        "; warning: others may read the key {key} (mode {mode:04o}): chmod 600 {key}"
                    ));
                }
                Ok(Certs { served: Served::new(Some(pair)), files, acme: None, others: Vec::new(), shown })
            }
            Source::Acme { names, directory, ca_file } => {
                let mut each = Vec::new();
                for name in &names {
                    each.push(ordered(name, directory.as_deref(), ca_file.as_deref())?);
                }
                let shown: Vec<String> = each.iter().map(Other::held).collect();
                let mut each = each.into_iter();
                let first = each.next().ok_or_else(|| Refusal::usage("--acme names no name"))?;
                let others: Vec<Other> = each.collect();
                let shown = shown.join("; and ");
                Ok(Certs { served: first.served, files: first.files, acme: Some(first.acme), others, shown })
            }
        }
    }

    /// The protocols that the listener offers: `h2` first with `http2`
    /// (T-321), and TLS-ALPN-01's too with ACME.
    pub fn alpn(&self, http2: bool) -> &'static [&'static [u8]] {
        match (http2, self.acme.is_some()) {
            (true, true) => &[H2, HTTP1, ACME_TLS_1],
            (true, false) => &[H2, HTTP1],
            (false, true) => &[HTTP1, ACME_TLS_1],
            (false, false) => &[HTTP1],
        }
    }

    /// What picks the pair of each handshake: the one [`Served`], or each
    /// name's with several `--acme` names (T-1133).
    pub fn resolver(&self) -> Arc<dyn rustls::server::ResolvesServerCert> {
        let first = self.acme.as_ref().map(|ca| (ca.names.to_string(), self.served.clone()));
        let named = first.into_iter().chain(self.others.iter().map(|o| (o.acme.names.to_string(), o.served.clone())));
        match (self.others.is_empty(), podssh_ws::tls_server::ByName::new(named.collect())) {
            (false, Some(by_name)) => by_name,
            _ => self.served.clone(),
        }
    }

    /// The DNS names of each certificate served now: the role's names.
    pub fn names(&self) -> Vec<String> {
        let mut names: Vec<String> = self.leaf().map(|leaf| leaf.names).unwrap_or_default();
        for other in &self.others {
            names.extend(other.leaf().map(|leaf| leaf.names).unwrap_or_default());
        }
        names.dedup();
        names
    }

    /// The leaf served now: of the files, or of ACME's last renewal.
    fn leaf(&self) -> Option<Leaf> {
        let pair = self.served.current()?;
        acme::certs::leaf(pair.cert.first()?.as_ref()).ok()
    }

    /// What the leaf served now says: its names and its life, when one is
    /// served (T-764, T-768).
    pub fn facts(&self) -> Option<Leaf> {
        self.leaf()
    }

    /// The DER of the leaf served now: a cover requires it to be held, and
    /// no delegated credential key is derived from it (T-765).
    pub fn leaf_der(&self) -> Option<Vec<u8>> {
        let pair = self.served.current()?;
        pair.cert.first().map(|cert| cert.as_ref().to_vec())
    }

    /// Read the files again, for `why`: the line that says what is served,
    /// and the words of each further name's after it.
    pub fn reload(&self, why: &str) -> String {
        let mut line = self.reload_first(why);
        for other in &self.others {
            let words = match other.files.load() {
                Ok((pair, leaf)) => {
                    other.served.set(pair);
                    format!("the certificate {}", acme::about(&leaf))
                }
                Err(e) => format!("{} for {}", podssh_ws::text::said(&e), other.acme.names),
            };
            line.push_str(&format!("; and {words}"));
        }
        line
    }

    fn reload_first(&self, why: &str) -> String {
        match self.files.load() {
            Ok((pair, leaf)) => {
                self.served.set(pair);
                let line = format!("{why}: read {} again: the certificate {}", self.files.shown(), acme::about(&leaf));
                format!("{line}, for the next handshakes")
            }
            Err(e) => {
                let before = match self.leaf() {
                    Some(leaf) => format!("the certificate {} stays", acme::about(&leaf)),
                    None => "no certificate is served yet".to_string(),
                };
                format!("{why}: {}; {before}", podssh_ws::text::said(&e))
            }
        }
    }

    /// The files read again when either changed since its last read; none
    /// with ACME, which writes its own.
    pub fn reload_if_changed(&self) -> Option<String> {
        (self.acme.is_none() && self.files.changed()).then(|| self.reload("a file changed"))
    }

    /// The work that keeps the certificate while the role runs: ACME's
    /// renewals of each name, or nothing for files. Ends only with the
    /// reason to stop: a name whose first order failed.
    pub fn keeper(&self, say: acme::Say) -> impl std::future::Future<Output = String> + Send + 'static + use<> {
        let mut kept = Vec::new();
        if let Some(ca) = self.acme.clone() {
            kept.push((ca, self.served.clone(), self.leaf()));
        }
        kept.extend(self.others.iter().map(|o| (o.acme.clone(), o.served.clone(), o.leaf())));
        async move {
            let mut each = tokio::task::JoinSet::new();
            for (ca, served, held) in kept {
                each.spawn(acme::keep(ca, served, held, say.clone()));
            }
            match each.join_next().await {
                Some(Ok(why)) => why,
                Some(Err(e)) => format!("the certificate's keeper stopped: {}", podssh_ws::text::said(&e)),
                None => std::future::pending().await,
            }
        }
    }
}

/// SIGHUP, which the role takes to read its certificate again. Windows has
/// none: the role looks at the files each minute instead ([`WATCH`]).
#[cfg(unix)]
pub struct Hangups(Option<tokio::signal::unix::Signal>);

#[cfg(unix)]
impl Hangups {
    /// Taken from now on: SIGHUP no longer ends the role. Made in the runtime.
    pub fn take() -> Hangups {
        Hangups(tokio::signal::unix::signal(tokio::signal::unix::SignalKind::hangup()).ok())
    }

    pub async fn next(&mut self) {
        let ended = match self.0.as_mut() {
            Some(signal) => signal.recv().await.is_none(),
            None => return std::future::pending().await,
        };
        if ended {
            self.0 = None;
        }
    }
}

#[cfg(not(unix))]
pub struct Hangups;

#[cfg(not(unix))]
impl Hangups {
    pub fn take() -> Hangups {
        Hangups
    }

    pub async fn next(&mut self) {
        std::future::pending().await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A key that others may read is named with its mode (T-827).
    #[cfg(unix)]
    #[test]
    fn a_key_that_others_may_read_is_named() {
        use std::os::unix::fs::PermissionsExt;
        let dir =
            std::env::temp_dir().join(format!("podssh-key-mode-{}-{:08x}", std::process::id(), rand::random::<u32>()));
        std::fs::create_dir_all(&dir).unwrap();
        let key = dir.join("k.pem");
        std::fs::write(&key, b"not a key").unwrap();
        std::fs::set_permissions(&key, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert_eq!(open_to_others(key.to_str().unwrap()), Some(0o644));
        std::fs::set_permissions(&key, std::fs::Permissions::from_mode(0o600)).unwrap();
        assert_eq!(open_to_others(key.to_str().unwrap()), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_name_for_acme_is_a_dns_name_of_two_labels_with_no_wildcard_or_address() {
        assert_eq!(acme_name("Relay.Example.ORG.").unwrap(), "relay.example.org");
        assert_eq!(acme_name("a-1.b2.example").unwrap(), "a-1.b2.example");
        for wrong in ["localhost", "*.example.org", "192.0.2.1", "-a.example.org", "a..example.org", "a_b.example"] {
            let refusal = acme_name(wrong).unwrap_err();
            assert_eq!(refusal.code, crate::exit_codes::EXIT_USAGE, "{wrong}");
            assert!(refusal.message.contains("port 443"), "{wrong}: {}", refusal.message);
        }
        assert!(acme_name(&format!("{}.example.org", "a".repeat(64))).is_err());
    }

    #[test]
    fn the_flags_name_files_or_acme_and_never_both() {
        let args = |cert: bool, acme: bool, directory: bool| super::super::ServeArgs {
            cert: cert.then(|| "c.pem".into()),
            key: cert.then(|| "k.pem".into()),
            acme: if acme { vec!["relay.example.org".into()] } else { Vec::new() },
            acme_directory: directory.then(|| "https://ca.test/dir".into()),
            ..Default::default()
        };
        let files = Source::of(&args(true, false, false), None).unwrap();
        assert_eq!(files, Source::Files { cert: "c.pem".into(), key: "k.pem".into() });
        let acme = Source::of(&args(false, true, true), Some("ca.pem")).unwrap();
        let want = Source::Acme {
            names: vec!["relay.example.org".into()],
            directory: Some("https://ca.test/dir".into()),
            ca_file: Some("ca.pem".into()),
        };
        assert_eq!(acme, want);
        let said = |a, c| Source::of(&a, c).unwrap_err().message;
        assert!(said(args(true, true, false), None).contains("one or the other"));
        assert!(said(args(true, false, true), None).contains("--acme-directory goes with --acme"));
        assert!(said(args(true, false, false), Some("ca.pem")).contains("trust of the ACME directory"));
        assert!(said(args(false, false, false), None).contains("needs --cert FILE and --key FILE"));
        // The trust of a list of keys at a URL, beside files (T-646).
        let mint = Some("keys:https://keys.test/owners".to_string());
        let listed = super::super::ServeArgs { mint, ..args(true, false, false) };
        assert!(Source::of(&listed, Some("ca.pem")).is_ok(), "--ca-file beside a list at a URL");
    }
}
