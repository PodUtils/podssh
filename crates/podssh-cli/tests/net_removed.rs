//! `podssh net rm` and its list of removed keys (T-1372), through the real
//! command: a member by its name or by its key, a key of no member, a member
//! taken back, a new key of a member, a full list, and what `ls` and `show`
//! say of it.

use std::path::Path;
use std::process::{Command, Stdio};

use podssh_cli::net::NetArgs;
use podssh_relay::identity::Identity;

struct Scratch(std::path::PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn podssh(home: &Path, args: &[&str]) -> (i32, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_podssh"))
        .args(args)
        .env("PODSSH_NET", home.join("net.doc"))
        .env("PODSSH_CACHE_DIR", home)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
    (out.status.code().unwrap_or(-1), text(&out.stdout), text(&out.stderr))
}

#[test]
fn rm_keeps_the_key_of_a_member_and_a_key_that_is_no_member_s() {
    let name = format!("podssh-net-removed-{}-{:08x}", std::process::id(), rand::random::<u32>());
    let home = Scratch(std::env::temp_dir().join(name));
    podssh_relay::cache::private_dir(&home.0).unwrap();
    let home = home.0.as_path();
    let owner = home.join("owner").display().to_string();
    assert_eq!(podssh(home, &["keygen", "-q", "-t", "ed25519", "-N", "", "-f", &owner]).0, 0);
    let key = |seed: u8| Identity::from_seed(&[seed; 32]).public();
    let net = |args: &[&str]| podssh(home, &[&["net"], args, &["--owner-key", &owner]].concat());
    // The keys that the document names as removed, each by its seed.
    let removed = || {
        let (rc, out, err) = podssh(home, &["net", "show"]);
        assert_eq!(rc, 0, "{err}");
        let doc: serde_json::Value = serde_json::from_str(&out).unwrap();
        let list = doc["removed"].as_object().cloned().unwrap_or_default();
        let seeds: Vec<u8> = (1..=9).filter(|seed| list.contains_key(&key(*seed).fingerprint())).collect();
        assert_eq!(seeds.len(), list.len(), "{list:?}");
        seeds
    };
    let steps: [(&[&str], i32, &str, &[u8]); 11] = [
        (&["init", "home"], 0, "serial 1", &[]),
        (&["add", "a", &key(1).hex()], 0, "added the member a", &[]),
        (&["add", "b", &key(2).hex()], 0, "added the member b", &[]),
        (&["rm", "b"], 0, "removed the member b", &[2]),
        // By its key, in another form than the list has it.
        (&["rm", &key(1).openssh()], 0, "removed the member a", &[1, 2]),
        // A key that an earlier podssh took off the list, twice.
        (&["rm", &key(3).hex()], 0, "no member's now, is kept as removed", &[1, 2, 3]),
        (&["rm", &key(3).fingerprint()], 0, "no member's now, is kept as removed", &[1, 2, 3]),
        (&["rm", "nobody"], 64, "has no member nobody", &[1, 2, 3]),
        (&["add", "a", &key(3).hex()], 0, "added the member a", &[1, 2]),
        // A new key of a, whose old one leaves the members.
        (&["add", "a", &key(4).hex()], 0, "changed the member a: the key", &[1, 2, 3]),
        (&["renew"], 0, "renewed", &[1, 2, 3]),
    ];
    for (args, code, says, list) in steps {
        let (rc, _, err) = net(args);
        assert!(rc == code && err.contains(says), "{args:?}: {rc} {err}");
        assert_eq!(removed(), list, "{args:?}");
    }
    let (rc, out, err) = podssh(home, &["net", "ls"]);
    assert!(rc == 0 && out.lines().count() == 1 && err.contains("1 members, 3 removed keys"), "{out}{err}");

    // To the bound of 256 and one past it, in this process: the oldest goes
    // (b's, of serial 4), and the command names it, once.
    // SAFETY: the one test of this process, which starts no thread.
    unsafe { std::env::set_var("PODSSH_NET", home.join("net.doc")) };
    let mut warned = Vec::new();
    for n in 0..254u32 {
        let mut seed = [0xee; 32];
        seed[..4].copy_from_slice(&n.to_le_bytes());
        let args = NetArgs {
            subcommand: Some("rm".into()),
            args: vec![Identity::from_seed(&seed).public().hex()],
            owner_key: Some(owner.clone()),
            ..NetArgs::default()
        };
        let mut err = Vec::new();
        assert_eq!(podssh_cli::net::run(&args, &mut Vec::new(), &mut err), 0, "{n}");
        let err = String::from_utf8(err).unwrap();
        warned.extend(err.lines().filter(|line| line.contains("warning")).map(|line| (n, line.to_string())));
    }
    let oldest = format!("the oldest is off it now: {} (serial 4)", key(2).fingerprint());
    assert!(matches!(&warned[..], [(253, line)] if line.contains(&oldest)), "{warned:?}");
    let (_, _, err) = podssh(home, &["net", "ls"]);
    assert!(err.contains("256 removed keys"), "{err}");
}

/// A cache whose first directory takes no new file keeps the older document
/// there, which each reader finds first: `take` says so and fails, and the
/// new one counts once that file is out of the way.
#[cfg(unix)]
#[test]
fn a_take_that_an_older_document_stays_in_front_of_fails_and_names_both() {
    use std::os::unix::fs::PermissionsExt;
    let name = format!("podssh-net-front-{}-{:08x}", std::process::id(), rand::random::<u32>());
    let root = Scratch(std::env::temp_dir().join(name));
    let (own, first, second) = (root.0.join("own"), root.0.join("first"), root.0.join("second"));
    for dir in [&root.0, &own, &first, &second] {
        podssh_relay::cache::private_dir(dir).unwrap();
    }
    let owner = own.join("owner").display().to_string();
    assert_eq!(podssh(&own, &["keygen", "-q", "-t", "ed25519", "-N", "", "-f", &owner]).0, 0);
    let member = Identity::from_seed(&[1; 32]).public().hex();
    let given = |args: &[&str], to: &str| {
        let (rc, _, err) = podssh(&own, &[&["net"], args, &["--owner-key", &owner]].concat());
        assert_eq!(rc, 0, "{err}");
        let copy = own.join(to);
        std::fs::copy(own.join("net.doc"), &copy).unwrap();
        copy.display().to_string()
    };
    let (_, with, without) =
        (given(&["init", "home"], "one"), given(&["add", "a", &member], "two"), given(&["rm", "a"], "three"));
    let take = |file: &str| {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_podssh"));
        cmd.args(["net", "take", file]).env_remove("PODSSH_NET").env("PODSSH_CACHE_DIR", &first);
        cmd.env("HOME", &second).env("XDG_CACHE_HOME", second.join("cache")).stdin(Stdio::null());
        let out = cmd.output().unwrap();
        (out.status.code().unwrap_or(-1), String::from_utf8_lossy(&out.stderr).into_owned())
    };
    let (rc, err) = take(&with);
    assert_eq!(rc, 0, "{err}");
    let mode = |mode| std::fs::set_permissions(&first, std::fs::Permissions::from_mode(mode)).unwrap();
    mode(0o500);
    if std::fs::write(first.join("probe"), "").is_ok() {
        mode(0o700);
        eprintln!("did not run: this user writes in each directory");
        return;
    }
    let (rc, err) = take(&without);
    mode(0o700);
    assert_ne!(rc, 0, "the removed member would stay in: {err}");
    let front = first.join("net.doc").display().to_string();
    assert!(err.contains(&format!("{front} with serial 2 is read before it")) && err.contains("(serial 3)"), "{err}");
    std::fs::remove_file(&front).unwrap();
    let (rc, err) = take(&without);
    assert!(rc == 0 && err.contains("already"), "{err}");
}
