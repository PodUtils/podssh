//! A join of the net with no person at either end (T-1079), from end to
//! end, between two homes with no connection: the owner's host runs `podssh
//! net mint-token`, which signs a new member in and writes a token, and the
//! device runs `podssh net join --token-file`. The device holds the owner's
//! document with the member and its key; the token's file is removed. Then
//! each refusal, each with its code and nothing kept: a host with no net and
//! no `--owner` (64, before the file is read), the token again on the same
//! host (77, its one marker kept), a token past its end (77), one of another owner by
//! `--owner` or of another net held (77), a changed role or another key's
//! signature (65), and a token's file that others can read or that is a
//! link (78). The mint's own refusals: no `--token-file`, a file that is
//! there, a `--ttl` or a `--role` out of range, a member's name taken. A
//! token signed by OpenSSH's `ssh-keygen -Y sign -n podssh-net-token` is
//! read as podssh's own: software that podssh did not write; a host with
//! no ssh-keygen says that those cases did not run. Unix alone: the modes.
#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// The longest that one run of podssh may take: each is local.
const LIMIT: Duration = Duration::from_secs(60);

/// A private directory of one test, removed when the test ends.
struct Dir(PathBuf);

impl Dir {
    fn new(tag: &str) -> Dir {
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().subsec_nanos();
        let dir = std::env::temp_dir().join(format!("podssh-net-token-{tag}-{}-{nanos}", std::process::id()));
        podssh_relay::cache::private_dir(&dir).unwrap();
        Dir(dir)
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// One home of a test: its HOME and cache, and its net's document.
struct Home {
    dir: PathBuf,
    doc: PathBuf,
}

impl Home {
    fn new(root: &Dir, name: &str) -> Home {
        let dir = root.0.join(name);
        podssh_relay::cache::private_dir(&dir).unwrap();
        Home { doc: dir.join("net.doc"), dir }
    }

    /// `podssh ARGS` in this home: its exit, stdout and stderr, within
    /// [`LIMIT`].
    fn run(&self, args: &[&str]) -> (i32, String, String) {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_podssh"));
        cmd.args(args).env("PODSSH_NET", &self.doc).env("PODSSH_SSH_CONFIG", "none");
        cmd.env("HOME", &self.dir).env("USERPROFILE", &self.dir);
        cmd.env("XDG_CACHE_HOME", self.dir.join("cache")).env("LOCALAPPDATA", self.dir.join("cache"));
        cmd.env_remove("SSH_AUTH_SOCK").env_remove("PODSSH_CACHE_DIR");
        cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut child = cmd.spawn().unwrap();
        let start = Instant::now();
        while child.try_wait().unwrap().is_none() {
            if start.elapsed() > LIMIT {
                let _ = child.kill();
                panic!("podssh {args:?} ran past {LIMIT:?}");
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let out = child.wait_with_output().unwrap();
        let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
        (out.status.code().unwrap_or(-1), text(&out.stdout), text(&out.stderr))
    }

    fn at(&self, name: &str) -> String {
        self.dir.join(name).display().to_string()
    }
}

/// An owner's key made by podssh keygen, its file and its public line.
fn owner_key(home: &Home, name: &str) -> (String, String) {
    let path = home.at(name);
    let (rc, _, err) = home.run(&["keygen", "-q", "-t", "ed25519", "-N", "", "-f", &path]);
    assert_eq!(rc, 0, "podssh keygen: {err}");
    let public = std::fs::read_to_string(format!("{path}.pub")).unwrap();
    (path, public.split_whitespace().take(2).collect::<Vec<_>>().join(" "))
}

/// The owner's home with the net `home` made, its key's file and its
/// public line, which a device with no net names with --owner.
fn owner(root: &Dir) -> (Home, String, String) {
    let home = Home::new(root, "owner");
    let (key, public) = owner_key(&home, "owner");
    let (rc, _, err) = home.run(&["net", "init", "home", "--owner-key", &key]);
    assert_eq!(rc, 0, "{err}");
    (home, key, public)
}

/// A token minted by `owner` into `file`, with `extra`: the member's name
/// from the line of stdout.
fn mint(owner: &Home, key: &str, file: &str, extra: &[&str]) -> String {
    let mut args = vec!["net", "mint-token", "--token-file", file, "--owner-key", key];
    args.extend_from_slice(extra);
    let (rc, out, err) = owner.run(&args);
    assert_eq!(rc, 0, "{err}");
    assert!(!out.contains("\"key\"") && !err.contains("\"key\""), "a line holds the token: {out}{err}");
    // Which key of this host's client the net needs (T-1220): this home has none yet.
    assert!(err.contains("podssh net: this host has no client key yet"), "{err}");
    let mode = std::fs::metadata(file).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600, "the token's file");
    out.split(':').next().unwrap().to_string()
}

/// `text` in the file `path`, of mode 0600.
fn private_file(path: &str, text: &str) {
    std::fs::write(path, text).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600)).unwrap();
}

/// The fingerprint that `podssh net ls` shows for the member `name`.
fn listed(home: &Home, name: &str) -> Option<String> {
    let (rc, out, _) = home.run(&["net", "ls"]);
    (rc == 0).then_some(())?;
    out.lines().find(|line| line.starts_with(&format!("{name}\t")))?.split('\t').nth(2).map(str::to_string)
}

#[test]
fn a_device_joins_by_a_token_once_and_the_token_goes() {
    let root = Dir::new("join");
    let (owner, key, public) = owner(&root);
    let token = owner.at("token");
    let name = mint(&owner, &key, &token, &["--ttl", "15m", "--role", "node"]);
    assert!(name.starts_with("node-") && name.len() == 13, "{name}");
    let print = listed(&owner, &name).expect("the owner's net names the member");
    // A copy, as one that leaked would be: the same bytes and mode.
    let copy = owner.at("token-copy");
    std::fs::copy(&token, &copy).unwrap();
    let device = Home::new(&root, "device");
    // No --owner on a host with no net: refused before the file is read.
    let (rc, _, err) = device.run(&["net", "join", "--token-file", &token]);
    assert_eq!(rc, 64, "{err}");
    assert!(err.contains("--owner") && Path::new(&token).exists() && !device.doc.exists(), "{err}");
    let (rc, out, err) = device.run(&["net", "join", "--token-file", &token, "--owner", &public]);
    assert_eq!(rc, 0, "{err}");
    assert!(out.starts_with(&format!("{name}: joined the net home of the owner SHA256:")), "{out}");
    assert!(!Path::new(&token).exists(), "the token's file stays: {err}");
    assert_eq!(listed(&device, &name).as_deref(), Some(print.as_str()), "the device holds the member's key");
    let key_file = device.dir.join("cache").join("podssh").join(format!("node-{name}.key"));
    assert!(key_file.exists() || err.contains(&format!("node-{name}.key")), "{err}");
    // The same token again on this host: refused, and nothing changes.
    let held = std::fs::read(&device.doc).unwrap();
    let (rc, out, err) = device.run(&["net", "join", "--token-file", &copy]);
    assert_eq!(rc, 77, "{err}");
    assert!(out.is_empty() && err.contains("used on this host already"), "{err}");
    let marker = format!("{}.token-", device.doc.display());
    let markers = std::fs::read_dir(&device.dir).unwrap().flatten();
    let markers: Vec<_> = markers.filter(|e| e.path().display().to_string().starts_with(&marker)).collect();
    assert_eq!(markers.len(), 1, "one marker of the token's use");
    assert_eq!(std::fs::read(&device.doc).unwrap(), held, "a refusal kept something");
    assert!(Path::new(&copy).exists(), "a refused token's file is removed");
}

#[test]
fn a_token_of_another_owner_or_net_or_changed_is_refused_and_nothing_is_kept() {
    let root = Dir::new("scope");
    let (owner, key, public) = owner(&root);
    let token = owner.at("token");
    mint(&owner, &key, &token, &["--role", "exit"]);
    let text = std::fs::read_to_string(&token).unwrap();
    // --owner names another owner.
    let device = Home::new(&root, "device");
    let (_, stranger) = owner_key(&device, "stranger");
    let (rc, _, err) = device.run(&["net", "join", "--token-file", &token, "--owner", &stranger]);
    assert_eq!(rc, 77, "{err}");
    assert!(err.contains("which --owner names") && !device.doc.exists(), "{err}");
    // The device holds a net of its own owner.
    let (rc, _, err) = device.run(&["net", "init", "own", "--owner-key", &device.at("stranger")]);
    assert_eq!(rc, 0, "{err}");
    let (rc, _, err) = device.run(&["net", "join", "--token-file", &token]);
    assert_eq!(rc, 77, "{err}");
    assert!(err.contains("a host keeps one net"), "{err}");
    // A changed role: the owner's signature fails.
    let fresh = Home::new(&root, "fresh");
    let changed = fresh.at("changed");
    assert!(text.contains("\"role\":\"exit\""), "the token's line");
    private_file(&changed, &text.replacen("\"role\":\"exit\"", "\"role\":\"node\"", 1));
    let (rc, _, err) = fresh.run(&["net", "join", "--token-file", &changed, "--owner", &public]);
    assert_eq!(rc, 65, "{err}");
    assert!(!fresh.doc.exists(), "a changed token kept a net: {err}");
    // Not a token at all.
    let junk = fresh.at("junk");
    private_file(&junk, "not a token\n");
    let (rc, _, err) = fresh.run(&["net", "join", "--token-file", &junk, "--owner", &public]);
    assert_eq!(rc, 65, "{err}");
    // A token's file that others can read, or a link to a private one.
    let open = fresh.at("open");
    std::fs::copy(&token, &open).unwrap();
    std::fs::set_permissions(&open, std::fs::Permissions::from_mode(0o644)).unwrap();
    let link = fresh.at("link");
    std::os::unix::fs::symlink(&token, &link).unwrap();
    for (file, cause) in [(&open, "chmod 600"), (&link, "symbolic link")] {
        let (rc, _, err) = fresh.run(&["net", "join", "--token-file", file, "--owner", &public]);
        assert_eq!(rc, 78, "{file}: {err}");
        assert!(err.contains(cause) && err.contains(file.as_str()), "{err}");
        assert!(!err.contains("\"key\""), "a line holds the token: {err}");
    }
    assert!(!fresh.doc.exists() && Path::new(&token).exists(), "a refusal kept a net or spent the token");
}

#[test]
fn the_mint_refuses_what_it_cannot_make() {
    let root = Dir::new("mint");
    let (owner, key, _) = owner(&root);
    let token = owner.at("token");
    let (k, t) = (key.as_str(), token.as_str());
    let cases: Vec<(Vec<&str>, i32, &str)> = vec![
        (vec!["net", "mint-token", "--owner-key", k], 64, "--token-file"),
        (vec!["net", "mint-token", "--token-file", t, "--ttl", "10s", "--owner-key", k], 64, "--ttl"),
        (vec!["net", "mint-token", "--token-file", t, "--ttl", "721h", "--owner-key", k], 64, "--ttl"),
        (vec!["net", "mint-token", "--token-file", t, "--ttl", "soon", "--owner-key", k], 64, "--ttl"),
        (vec!["net", "mint-token", "--token-file", t, "--role", "admin", "--owner-key", k], 64, "--role"),
        (vec!["net", "mint-token", "a", "b", "--token-file", t, "--owner-key", k], 64, "mint-token [NAME]"),
        (vec!["net", "join", "--ttl", "15m", "--token-file", t], 64, "--ttl is for podssh net mint-token"),
    ];
    for (args, code, said) in &cases {
        let (rc, _, err) = owner.run(args);
        assert_eq!(rc, *code, "{args:?}: {err}");
        assert!(err.contains(said), "{args:?}: {err}");
        assert!(!Path::new(&token).exists(), "{args:?} left a file");
    }
    mint(&owner, &key, &token, &["lab"]);
    let other = owner.at("other");
    // A file that is there, and a member's name that is taken.
    let (rc, _, err) = owner.run(&["net", "mint-token", "--token-file", &token, "--owner-key", &key]);
    assert_eq!(rc, 73, "{err}");
    let (rc, _, err) = owner.run(&["net", "mint-token", "lab", "--token-file", &other, "--owner-key", &key]);
    assert_eq!(rc, 64, "{err}");
    assert!(err.contains("lab is a member") && !Path::new(&other).exists(), "{err}");
}

/// `ssh-keygen ARGS`: `None` when this host has none.
fn ssh_keygen(args: &[&str]) -> Option<(i32, String)> {
    let out = Command::new("ssh-keygen").args(args).stdin(Stdio::null()).output().ok()?;
    let said = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    Some((out.status.code().unwrap_or(-1), said))
}

/// The token's line with `edit` made to its JSON, signed again by `key`
/// with OpenSSH's ssh-keygen in the token's namespace: the new token's
/// file, or `None` with no ssh-keygen.
fn signed_again(
    home: &Home,
    token: &str,
    key: &str,
    name: &str,
    edit: &dyn Fn(&mut serde_json::Value),
) -> Option<String> {
    let text = std::fs::read_to_string(token).unwrap();
    let line = text.lines().next().unwrap();
    let mut value: serde_json::Value = serde_json::from_str(line).unwrap();
    edit(&mut value);
    let body = home.at(name);
    private_file(&body, &format!("{value}\n"));
    let (rc, said) = ssh_keygen(&["-q", "-Y", "sign", "-f", key, "-n", "podssh-net-token", &body])?;
    assert_eq!(rc, 0, "ssh-keygen -Y sign: {said}");
    let signature = std::fs::read_to_string(format!("{body}.sig")).unwrap();
    let file = home.at(&format!("{name}.token"));
    private_file(&file, &format!("{value}\n{signature}"));
    Some(file)
}

#[test]
fn a_token_that_openssh_signs_is_read_and_one_past_its_end_is_refused() {
    let root = Dir::new("openssh");
    let (owner, key, public) = owner(&root);
    let token = owner.at("token");
    let name = mint(&owner, &key, &token, &[]);
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64;
    let ended = |v: &mut serde_json::Value| {
        v["issued"] = serde_json::json!(now - 7200);
        v["expires"] = serde_json::json!(now - 3600);
    };
    let Some(past) = signed_again(&owner, &token, &key, "past", &ended) else {
        eprintln!("did not run: this host has no ssh-keygen");
        return;
    };
    let device = Home::new(&root, "device");
    let (rc, _, err) = device.run(&["net", "join", "--token-file", &past, "--owner", &public]);
    assert_eq!(rc, 77, "{err}");
    assert!(err.contains("ended at") && !device.doc.exists(), "{err}");
    // Another key's signature over the owner's token: refused.
    let (other, _) = owner_key(&owner, "other");
    let forged = signed_again(&owner, &token, &other, "forged", &|_| {}).unwrap();
    let (rc, _, err) = device.run(&["net", "join", "--token-file", &forged, "--owner", &public]);
    assert_eq!(rc, 65, "{err}");
    assert!(err.contains("not by its owner") && !device.doc.exists(), "{err}");
    // The owner's own key through OpenSSH: the token joins.
    let same = signed_again(&owner, &token, &key, "same", &|_| {}).unwrap();
    let (rc, out, err) = device.run(&["net", "join", "--token-file", &same, "--owner", &public]);
    assert_eq!(rc, 0, "{err}");
    assert!(out.starts_with(&format!("{name}: joined the net home")), "{out}");
}
