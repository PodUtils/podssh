//! The doors for a credential of the net, as each road of a node builds them
//! (`net::admit::doors`, `grants::door`), with the net's document read from
//! its file: each issuer (the owner, a member who stayed, the node's own
//! key, a removed member, a member removed later, a guest) by each holder,
//! for the node's target and for a route, with `--allow` and without. The
//! same objects are asked again after each `podssh net rm` and `net add`,
//! which reach the node by `podssh net take` and by the fetch of
//! `--net-url`. Beside them the doors that take no credential: the iroh
//! road's, the relay role's mint and the login by the net's policy, whose
//! rules name the removed members to the end.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use podssh_cli::bearer::{self, Signer};
use podssh_cli::net::{admit, login, mint, policy_ssh::Account, remote, store};
use podssh_relay::e2e::ends::{self, Admit, Node, Redeem};
use podssh_relay::e2e::{Ask, Binding};
use podssh_relay::grant::{self, Mint};
use podssh_relay::identity::{Identity, KeyName, PublicKey};
use podssh_relay::serve::keys::list::{Fetch, Fetching};
use podssh_relay::serve::keys::Members;
use podssh_ssh::russh::keys::PrivateKey;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

const NODE: u8 = 0x21;
/// A member to the end.
const A: u8 = 0x31;
/// Removed first, and taken back at last.
const B: u8 = 0x41;
/// A guest, never in the net.
const C: u8 = 0x51;
/// Removed after B.
const D: u8 = 0x61;

fn public(seed: u8) -> PublicKey {
    Identity::from_seed(&[seed; 32]).public()
}

fn grant(issuer: &Identity, holder: u8, route: Option<&str>) -> Vec<u8> {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    let principals = vec![grant::principal(&public(NODE), route)];
    let once: &[(&str, &[u8])] = &[(grant::ONCE, &[])];
    let mint = Mint {
        nonce: rand::random(),
        key: public(holder),
        serial: rand::random(),
        key_id: "t",
        principals: &principals,
        valid_after: now,
        valid_before: now + 86_400,
        critical: once,
    };
    mint.sign(issuer).blob()
}

/// `podssh ARGS` with the net at `doc`.
fn run(doc: &Path, args: &[&str]) {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_podssh"));
    let out = cmd.args(args).env("PODSSH_NET", doc).stdin(Stdio::null()).output().unwrap();
    assert!(out.status.success(), "{args:?}: {}", String::from_utf8_lossy(&out.stderr));
}

/// The server of `--net-url`: the owner's document as it is now.
struct Served(PathBuf);

impl Fetch for Served {
    fn fetch(&self) -> Fetching<'_> {
        Box::pin(async { std::fs::read(&self.0).map_err(|e| e.to_string()) })
    }

    fn shown(&self) -> String {
        "https://net.test/...".into()
    }
}

/// The newer document that the node fetches from `url` and takes.
fn fetched(url: &remote::Remote) {
    let rt = tokio::runtime::Builder::new_current_thread().build().unwrap();
    let got = rt.block_on(url.refresh()).expect("the document of the URL");
    assert!(matches!(got, remote::Got::New { .. }), "{got:?}");
}

/// One door of a node: its `--allow` names `allows`, for the target alone.
struct Door {
    name: &'static str,
    allows: Option<u8>,
    admit: Arc<Admit>,
    redeem: Arc<Redeem>,
}

impl Door {
    fn new(name: &'static str, root: &Path, allows: Option<u8>) -> Door {
        let file = allows.map(|seed| {
            let path = root.join(format!("allow-{seed:x}"));
            podssh_relay::cache::create_private(&path, format!("{}\n", public(seed).openssh()).as_bytes()).unwrap();
            path
        });
        let (admit, _) = admit::doors(file.clone(), public(NODE), true);
        Door { name, allows, admit, redeem: podssh_cli::grants::door(name, public(NODE), file).unwrap() }
    }

    /// One session of `holder` with a bearer of `signer`, through the real
    /// channel: whether it came in, and the node's lines. `between` runs once
    /// the bearer is signed.
    fn bearer(&self, signer: &Identity, holder: u8, between: Option<Box<dyn Fn() + Send>>) -> (bool, Vec<String>) {
        let lines = Arc::new(Mutex::new(Vec::new()));
        let kept = lines.clone();
        let identity = Arc::new(Identity::from_seed(&[NODE; 32]));
        let say = Arc::new(move |line: String| kept.lock().unwrap().push(line));
        let node = podssh_relay::e2e::node(identity, self.admit.clone(), say, Some(self.redeem.clone()), None);
        let node = Node { docs: None, holds: Default::default(), ..node };
        let signer = Signer::File(Arc::new(Identity::from_seed(&signer.seed())));
        let make = move |_: PublicKey, binding: Binding| async move {
            let blob = bearer::make(&signer, public(holder), &binding, podssh_cli::net::now() as u64).await.unwrap();
            if let Some(between) = between {
                // Off the runtime's thread: it runs commands and a fetch of its own.
                std::thread::spawn(between).join().unwrap();
            }
            Some(blob)
        };
        let rt = tokio::runtime::Runtime::new().unwrap();
        let came = rt.block_on(async move {
            let (app, app_end) = tokio::io::duplex(65_536);
            let client = Arc::new(Identity::from_seed(&[holder; 32]));
            let (cipher, channel) = ends::operator_bound(app_end, client, |_| Ok(()), None, make, None, |_| {});
            let open = || {
                let (ours, mut theirs) = tokio::io::duplex(4096);
                tokio::spawn(async move {
                    let _ = theirs.write_all(b"in").await;
                });
                std::future::ready(Ok(ours))
            };
            tokio::spawn(async move { ends::serve_node(cipher, &node, open).await });
            let talk = async move {
                let (mut r, mut w) = tokio::io::split(app);
                let _ = w.shutdown().await;
                let mut read = Vec::new();
                let _ = r.read_to_end(&mut read).await;
                read == b"in"
            };
            let both = async { tokio::join!(channel, talk).1 };
            tokio::time::timeout(Duration::from_secs(30), both).await.unwrap_or(false)
        });
        let lines = lines.lock().unwrap().clone();
        (came, lines)
    }
}

/// What the net says at one moment: its members, and the keys it removed.
struct Net<'a> {
    when: &'a str,
    members: &'a [u8],
    removed: &'a [u8],
}

/// Each door asked each question of the table; what came out otherwise than
/// the rule says goes in `wrong`. The rule: the issuer is the node's own
/// key, a member, or a key that `--allow` gives the same; and the holder is
/// no removed key, or one that `--allow` gives the same.
fn table(net: &Net<'_>, doors: &[Door], issuers: &[(&str, Option<u8>, Identity)], wrong: &mut Vec<String>) {
    let member = |seed: u8| net.members.contains(&seed);
    let mut check = |line: String, came: bool, want: bool| {
        if came != want {
            wrong.push(format!("{}; {line}: came in {came}", net.when));
        }
    };
    for door in doors {
        let gives = |seed: Option<u8>, route: Option<&str>| route.is_none() && seed.is_some() && door.allows == seed;
        for holder in [A, B, C, D] {
            let alone = (door.admit)(&public(holder), &Ask::Target);
            let want = member(holder) || gives(Some(holder), None);
            check(format!("{}; {holder:x} alone: {alone:?}", door.name), alone.is_ok(), want);
            for (ask, route) in [(Ask::Target, None), (Ask::Route("web".into()), Some("web"))] {
                for (who, seed, issuer) in issuers {
                    let may = seed.is_some_and(|s| s == NODE || member(s)) || gives(*seed, route);
                    let want = may && (!net.removed.contains(&holder) || gives(Some(holder), route));
                    let got = (door.redeem)(&public(holder), &ask, &grant(issuer, holder, route)).result;
                    check(format!("{}; {ask:?}; {holder:x}, a grant of {who}: {got:?}", door.name), got.is_ok(), want);
                    if route.is_none() {
                        let (came, lines) = door.bearer(issuer, holder, None);
                        check(format!("{}; {holder:x}, a bearer of {who}: {lines:?}", door.name), came, want);
                    }
                }
            }
        }
    }
    // The doors that take no credential, and an exit's target, whose door
    // says the removal before it reads the grant.
    let me = public(NODE);
    for seed in [A, B, C, D] {
        let peer = public(seed);
        check(format!("the iroh door for {seed:x}"), admit::lets_in(&me, &peer), member(seed));
        check(format!("the mint for {seed:x}"), mint::Members::new(Some(me)).mints(&peer).is_ok(), member(seed));
        let login = login::verdict(&me, &peer, &Account::named("deploy"));
        check(format!("the login of {seed:x}"), login.is_ok(), member(seed));
        let exit = Ask::Exit { host: "example.org".into(), port: 443 };
        let own = grant(&Identity::from_seed(&[NODE; 32]), seed, None);
        let why = (doors[0].redeem)(&peer, &exit, &own).result.expect_err("no exit here");
        let kept_out = why.contains("its owner removed");
        check(format!("the exit for {seed:x}: {why}"), !kept_out, !net.removed.contains(&seed));
    }
}

#[test]
fn the_doors_after_a_removal() {
    let root = std::env::temp_dir().join(format!("podssh-issuer-{}-{:08x}", std::process::id(), rand::random::<u32>()));
    podssh_relay::cache::private_dir(&root).unwrap();
    let (owner_doc, doc, other_doc) = (root.join("owner.doc"), root.join("net.doc"), root.join("other.doc"));
    // SAFETY: the one test of this process, before it starts a thread.
    unsafe {
        std::env::set_var("PODSSH_NET", &doc);
        std::env::set_var("PODSSH_CACHE_DIR", &root);
    }
    let owner = root.join("owner").display().to_string();
    run(&owner_doc, &["keygen", "-q", "-t", "ed25519", "-N", "", "-f", &owner]);
    let owned = |args: &[&str]| run(&owner_doc, &[args, &["--owner-key", &owner]].concat());
    owned(&["net", "init", "home"]);
    for (name, seed) in [("lab", NODE), ("a", A), ("b", B), ("d", D)] {
        owned(&["net", "add", name, &public(seed).hex()]);
    }
    // The rule names each member to the end, also one that is removed.
    let policy = root.join("policy.json");
    let rule = r#"{"rules": [{"from": ["a", "b", "d"], "to": ["lab", "relay:lab"], "ssh": ["deploy"]}]}"#;
    std::fs::write(&policy, rule).unwrap();
    owned(&["net", "policy", "set", &policy.display().to_string()]);
    // Another net at the same node, of the same owner's key.
    run(&other_doc, &["net", "init", "other", "--owner-key", &owner]);
    for (name, seed) in [("lab", NODE), ("a", A), ("b", B)] {
        run(&other_doc, &["net", "add", name, &public(seed).hex(), "--owner-key", &owner]);
    }

    let key = PrivateKey::from_openssh(std::fs::read(&owner).unwrap()).unwrap();
    let seed: [u8; 32] = key.key_data().ed25519().unwrap().private.to_bytes();
    let of = |seed: u8| Identity::from_seed(&[seed; 32]);
    let issuers = [
        ("the owner", None, Identity::from_seed(&seed)),
        ("the node's own key", Some(NODE), of(NODE)),
        ("a member who stayed", Some(A), of(A)),
        ("the member removed first", Some(B), of(B)),
        ("the member removed later", Some(D), of(D)),
        ("a guest", Some(C), of(C)),
    ];
    let named = KeyName::parse(&podssh_ssh::known_hosts::fingerprint(key.public_key())).unwrap();
    let clock: remote::Clock = Arc::new(|| podssh_cli::net::now() * 1000);
    let from = Box::new(Served(owner_doc.clone()));
    let place = store::Place::File(doc.clone());
    let url = Arc::new(remote::Remote::new(from, named, 60, 600, place, clock, "id".into(), None));
    let copies = std::cell::Cell::new(0);
    let by_take = || {
        copies.set(copies.get() + 1);
        let copy = root.join(format!("copy-{}", copies.get()));
        std::fs::copy(&owner_doc, &copy).unwrap();
        run(&doc, &["net", "take", &copy.display().to_string()]);
    };

    by_take();
    let doors = [Door::new("no --allow", &root, None), Door::new("--allow b", &root, Some(B))];
    let mut wrong = Vec::new();
    let mut at = |when: &str, members: &[u8], removed: &[u8]| {
        table(&Net { when, members, removed }, &doors, &issuers, &mut wrong);
    };
    at("before", &[NODE, A, B, D], &[]);
    owned(&["net", "rm", "b"]);
    by_take();
    at("b removed, by net take", &[NODE, A, D], &[B]);
    // A bearer names its channel, so none is older than the channel: d signs
    // one as a member, and its removal comes before the node reads it.
    let (at_owner, by, from) = (owner_doc.clone(), owner.clone(), url.clone());
    let removal = move || {
        run(&at_owner, &["net", "rm", "d", "--owner-key", &by]);
        fetched(&from);
    };
    let (came, lines) = doors[0].bearer(&of(D), C, Some(Box::new(removal)));
    assert!(!came, "a bearer of d for c, d removed meanwhile: {lines:?}");
    at("b and d removed, by --net-url", &[NODE, A], &[B, D]);
    owned(&["net", "add", "b", &public(B).hex()]);
    fetched(&url);
    at("b taken back", &[NODE, A, B], &[D]);
    // The key itself, of no member, as after a removal by an earlier podssh.
    owned(&["net", "rm", &public(C).hex()]);
    by_take();
    at("a guest's key removed", &[NODE, A, B], &[C, D]);
    assert!(wrong.is_empty(), "{wrong:#?}");
    // A removal is of one net: the other net's member comes in there.
    owned(&["net", "rm", "b"]);
    by_take();
    let ask = |seed: u8| (doors[0].redeem)(&public(seed), &Ask::Target, &grant(&of(A), seed, None)).result;
    assert!(ask(B).unwrap_err().contains("removed this key"), "in the net that removed it");
    // SAFETY: each runtime of the test ended, and its threads with it.
    unsafe { std::env::set_var("PODSSH_NET", &other_doc) };
    assert!(ask(B).is_ok() && (doors[0].admit)(&public(B), &Ask::Target).is_ok(), "in the other net");
    // A document that fails its check cannot name the keys that it removed.
    std::fs::write(&other_doc, b"{}\n").unwrap();
    assert!(ask(C).unwrap_err().contains("cannot be trusted"), "a document that does not verify");
    // Nor can a named one that is not there; what --allow gives stays.
    std::fs::remove_file(&other_doc).unwrap();
    assert!(ask(C).unwrap_err().contains("no such file"), "a document that is gone");
    let own = grant(&of(NODE), B, None);
    assert!((doors[1].redeem)(&public(B), &Ask::Target, &own).result.is_ok(), "a grant for a key of --allow");
    assert!((doors[1].admit)(&public(B), &Ask::Target).is_ok(), "a key of --allow");
    let _ = std::fs::remove_dir_all(&root);
}
