//! A node whose net comes from a URL (`--net-url`) and whose copy of the
//! document is gone or damaged: the owner's document comes back by a fetch,
//! the last one that the node saw or a later one. Unix, as the server's
//! certificates are files that `SSL_CERT_FILE` names.
#![cfg(unix)]

mod net_doc_kit;

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use net_doc_kit::{ca_and_leaf, Server, NAME};
use podssh_relay::identity::Identity;

const WAIT: Duration = Duration::from_secs(30);

/// A home with the owner's key, the node's key and the document's server;
/// gone at the end of the test.
struct Host {
    home: PathBuf,
    server: Server,
    _rt: tokio::runtime::Runtime,
}

impl Drop for Host {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.home);
    }
}

impl Host {
    fn new(tag: &str) -> Host {
        let name = format!("podssh-net-back-{tag}-{}-{:08x}", std::process::id(), rand::random::<u32>());
        let home = std::env::temp_dir().join(name);
        podssh_relay::cache::private_dir(&home).unwrap();
        podssh_relay::cache::private_dir(&home.join("cache")).unwrap();
        let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
        let (ca, cert, key) = ca_and_leaf();
        std::fs::write(home.join("ca.pem"), ca).unwrap();
        let host = Host { server: Server::start(&rt, &cert, &key), home, _rt: rt };
        let seed = "31".repeat(32);
        assert!(podssh_relay::cache::create_private(&host.at("m31.key"), format!("{seed}\n").as_bytes()).unwrap());
        host.run(&["keygen", "-q", "-t", "ed25519", "-N", "", "-f", &host.at("owner").display().to_string()], "no");
        host
    }

    fn at(&self, name: &str) -> PathBuf {
        self.home.join(name)
    }

    fn podssh(&self) -> Command {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_podssh"));
        for name in ["HTTPS_PROXY", "https_proxy", "ALL_PROXY", "all_proxy", "PODSSH_RELAY", "PODSSH_NET"] {
            cmd.env_remove(name);
        }
        cmd.env("HOME", &self.home).env("PODSSH_CACHE_DIR", self.at("cache")).env("PODSSH_SSH_CONFIG", "none");
        cmd.env("PODSSH_SETTINGS", "none").env("SSL_CERT_FILE", self.at("ca.pem"));
        cmd.env("PODSSH_RELAY_ADDR", format!("{NAME}=127.0.0.1")).stdin(Stdio::null());
        cmd
    }

    fn run(&self, args: &[&str], net: &str) {
        let out = self.podssh().args(args).env("PODSSH_NET", net).output().unwrap();
        assert!(out.status.success(), "{args:?}: {}", String::from_utf8_lossy(&out.stderr));
    }

    /// The owner's net in the file `name`, of `serial` 1, or 2 with the node,
    /// then one member more for each serial: 3 has `m32`.
    fn document(&self, name: &str, serial: u8) -> Vec<u8> {
        let (file, owner) = (self.at(name).display().to_string(), self.at("owner").display().to_string());
        self.run(&["net", "init", "fleet", "--owner-key", &owner], &file);
        for seed in (2..=serial).map(|serial| 0x2f + serial) {
            let (name, key) = (format!("m{seed:02x}"), Identity::from_seed(&[seed; 32]).public().hex());
            self.run(&["net", "add", &name, &key, "--owner-key", &owner], &file);
        }
        std::fs::read(file).unwrap()
    }

    /// The client with the key `key` and the net in the file `mine`, to a new
    /// process of the node with `flags`: its code and the lines of both.
    fn client(&self, key: &str, mine: &str, flags: &str) -> (Option<i32>, String) {
        let port = {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let port = listener.local_addr().unwrap().port();
            std::thread::spawn(move || {
                for stream in listener.incoming().flatten() {
                    let _ = std::io::Write::write_all(&mut &stream, b"reached\n");
                }
            });
            port
        };
        let (bin, url) = (env!("CARGO_BIN_EXE_podssh"), format!("https://{NAME}:{}/doc", self.server.port));
        let carrier = format!(
            "exec:env -u PODSSH_NET '{bin}' node --carrier stdio lab 127.0.0.1:{port} --key '{}' --net-url {url} \
             --net-owner '{}' {flags}",
            self.at("m31.key").display(),
            std::fs::read_to_string(self.at("owner.pub")).unwrap().trim()
        );
        let mut cmd = self.podssh();
        cmd.args(["operator", "--carrier", &carrier, "lab", "--client-key"]).arg(self.at(key));
        let out = cmd.env("PODSSH_NET", mine).output().unwrap();
        assert_eq!(out.stdout.is_empty(), !out.status.success());
        (out.status.code(), String::from_utf8_lossy(&out.stderr).into_owned())
    }

    /// The node on a carrier whose stream is at its end, with `vars`, until
    /// its lines hold `until`: its code, none when it ran on, and its lines.
    fn node(&self, vars: &[(&str, &str)], until: &str) -> (Option<i32>, String) {
        let public = std::fs::read_to_string(self.at("owner.pub")).unwrap();
        let url = format!("https://{NAME}:{}/doc", self.server.port);
        let log = self.at(&format!("node-{:08x}.log", rand::random::<u32>()));
        let read = |log: &Path| std::fs::read_to_string(log).unwrap();
        let mut child = self
            .podssh()
            .args(["node", "lab", "127.0.0.1:9", "--carrier", "stdio", "--net-url", &url, "--net-owner", &public])
            .arg("--key")
            .arg(self.at("m31.key"))
            .envs(vars.iter().copied())
            .stdout(Stdio::null())
            .stderr(std::fs::File::create(&log).unwrap())
            .spawn()
            .unwrap();
        let end = Instant::now() + WAIT;
        loop {
            if let Some(status) = child.try_wait().unwrap() {
                return (status.code(), read(&log));
            }
            if read(&log).contains(until) || Instant::now() >= end {
                let _ = child.kill();
                let _ = child.wait();
                return (None, read(&log));
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

/// The copy is damaged, or it went, and the record of the fetches too: the
/// node's own file beside its key still has the serial. The last
/// document takes the place.
#[test]
fn a_fetch_brings_the_last_document() {
    let host = Host::new("last");
    let (old, last) = (host.document("old.doc", 1), host.document("last.doc", 2));
    host.server.answer(200, &last);
    let (_, said) = host.node(&[], "serial 2");
    assert!(said.contains("serial 2, the first held here"), "{said}");
    // The fetch that took the document keeps the file, before any door.
    assert!(host.at("m31.key.net").exists(), "{said}");
    let held = host.at("cache").join("net.doc");
    for damaged in [true, false] {
        std::fs::remove_file(host.at("cache").join("net-url.json")).unwrap();
        match damaged {
            true => std::fs::write(&held, "half of a docu").unwrap(),
            false => std::fs::remove_file(&held).unwrap(),
        }
        host.server.answer(200, &old);
        // No exit of its own: TARGET, which is not there, ends this run later.
        let (_, said) = host.node(&[], "door shut");
        assert!(said.contains("the node goes on with its net's door shut"), "{said}");
        assert!(said.contains("its serial 1 is older than 2") && said.contains("m31.key.net"), "{said}");
        host.server.answer(200, &last);
        let (_, said) = host.node(&[], "serial 2");
        assert!(said.contains("serial 2, where no whole one was held (the last one seen here: 2)"), "{said}");
    }
}

/// The document is missing and the server does not give it yet: the node is online, its
/// net's door shut but for a key of `--allow`, until a member brings the last
/// document, or the server gives a later one.
#[test]
fn a_node_whose_document_comes_late_is_online_for_its_allow_keys() {
    let host = Host::new("late");
    let docs = [2, 3, 4].map(|serial| host.document(&format!("{serial}.doc"), serial));
    for seed in ["32", "3f"] {
        let text = format!("{}\n", seed.repeat(32));
        assert!(podssh_relay::cache::create_private(&host.at(&format!("m{seed}.key")), text.as_bytes()).unwrap());
    }
    std::fs::write(host.at("allow"), Identity::from_seed(&[0x3f; 32]).public().hex() + "\n").unwrap();
    host.server.answer(200, &docs[1]);
    host.node(&[], "serial 3");
    let (held, allow) = (host.at("cache").join("net.doc"), format!("--allow '{}'", host.at("allow").display()));
    let last = host.at("3.doc").display().to_string();
    for by_member in [true, false] {
        std::fs::remove_file(&held).unwrap();
        host.server.answer(200, &docs[0]);
        let (code, said) = host.client("m3f.key", "no", "");
        assert!(code == Some(77) && said.contains("m31.key.net"), "{code:?}: {said}");
        let (code, said) = host.client("m3f.key", "no", &allow);
        assert!(code == Some(0) && said.contains("its serial 2 is older than 3"), "a key of --allow: {code:?}: {said}");
        let (code, said) = match by_member {
            true => host.client("m32.key", &last, ""),
            false => {
                host.server.answer(200, &docs[2]);
                host.client("m32.key", "no", "")
            }
        };
        assert!(code == Some(0) && held.exists(), "by a member {by_member}: {code:?}: {said}");
    }
}

/// A node that took the place of the binary before it goes on where the first
/// fetch fails, its net's door shut, as its sessions would end with it; each
/// other start ends with 69. The word of a hand-over that does not read is
/// enough here, and the node says what went with it.
#[test]
fn a_node_that_took_over_goes_on_with_its_door_shut_where_the_url_does_not_answer() {
    let host = Host::new("took");
    let (code, said) = host.node(&[], "lets nobody in");
    assert!(code == Some(69) && said.contains("HTTP 503"), "{said}");
    let (_, said) = host.node(&[("PODSSH_HANDOVER", "spoilt")], "no copy of the net from");
    for part in [
        "are lost",
        "its word which net is the door",
        "HTTP 503",
        "the node of the binary before this one goes on",
        "so the net lets nobody in",
    ] {
        assert!(said.contains(part), "{part}: {said}");
    }
}
