//! A login by a rule `ssh` of the net's policy (T-1228), a module of
//! `tests/net.rs`. With no connection: `podssh net policy set` takes a rule
//! with `ssh`, refuses a word of another form, and `check FROM USER@NODE`
//! names the rule that lets a member log in, root only by its own word.
//! On the stand-in relay: `podssh serve lab`, a node of the net with no
//! authorized key at all, lets in with no key the member that a rule `ssh`
//! names, says it with the member and the rule's note, and refuses a member
//! with no such rule, naming the rule that would let it in beside T-1220's
//! remedy. As root, a rule of `*` lets nobody in. A member that no rule lets
//! in and that offers no key is told the rule that would let it in, in the
//! banner, and the node logs one line with the whole reason (T-1279).

#[cfg(unix)]
use std::path::Path;
#[cfg(unix)]
use std::process::{Command, Stdio};

#[cfg(unix)]
use crate::throughput_harness::{lines_of, wait_for, Cell, Session};
use crate::{key_hex, net, owner_key, private};

#[test]
fn a_rule_ssh_is_set_and_checked_with_no_connection() {
    let home = private("net-login");
    let doc = home.join("net.doc");
    let (owner, _) = owner_key(&home, "owner");
    let o = owner.display().to_string();
    let says = |args: &[&str]| net(&home, &doc, args);
    assert_eq!(says(&["net", "init", "home", "--owner-key", &o]).0, 0);
    for (name, seed) in [("lab", 0x21), ("gw", 0x22), ("laptop", 0x31), ("phone", 0x41)] {
        let (rc, _, err) = says(&["net", "add", name, &key_hex(seed), "--owner-key", &o]);
        assert_eq!(rc, 0, "{err}");
    }
    // No policy: each member reaches each, and none logs in by the net.
    let (rc, out, _) = says(&["net", "policy", "check", "laptop", "deploy@lab"]);
    assert!(rc == 77 && out.starts_with("refused\t") && out.contains("has no policy, so no rule ssh"), "{out}");
    let file = home.join("policy.json");
    let f = file.display().to_string();
    let policy = r#"{"tags": {"ops": ["laptop"], "servers": ["lab"]}, "rules": [
        {"from": ["laptop"], "to": ["lab"], "ssh": ["deploy"], "note": "deploys"},
        {"from": ["tag:ops"], "to": ["tag:servers"], "ssh": ["*"]},
        {"from": ["laptop"], "to": ["gw"], "ssh": ["root"], "note": "the gateway's admin"},
        {"from": ["phone"], "to": ["lab"]}
    ]}"#;
    std::fs::write(&file, policy).unwrap();
    let (rc, _, err) = says(&["net", "policy", "set", &f, "--owner-key", &o]);
    assert!(rc == 0 && err.contains("set the policy: 4 rules"), "{err}");
    // What a new rule ssh widens is said before it is signed (T-749).
    assert!(err.contains("+ laptop -> deploy@lab (rule 1 "), "{err}");
    for (from, to, code, words) in [
        ("laptop", "deploy@lab", 0, "rule 1 of the net home's policy (serial 6): from laptop to lab, ssh as deploy"),
        ("laptop", "alice@lab", 0, "rule 2 "),
        ("laptop", "root@lab", 77, "not as root (root is taken only by the word root)"),
        ("laptop", "root@gw", 0, "rule 3 "),
        ("laptop", "deploy@gw", 77, "lets laptop log in to gw as root, not as deploy"),
        ("phone", "deploy@lab", 77, "no rule ssh of the net home's policy (serial 6) lets phone log in to lab"),
        ("phone", "lab", 0, "rule 4 "),
    ] {
        let (rc, out, err) = says(&["net", "policy", "check", from, to]);
        let verdict = if code == 0 { "allowed\t" } else { "refused\t" };
        assert!(rc == code && out.starts_with(verdict) && out.contains(words), "{from} {to}: {rc} {out} {err}");
    }
    // The owner's command of a refusal adds the rule that lets it.
    let (_, out, _) = says(&["net", "policy", "check", "phone", "deploy@lab"]);
    assert!(out.contains(r#"{"from": ["phone"], "to": ["lab"], "ssh": ["deploy"]}"#), "{out}");
    // A word of `ssh` of another form is refused, and signs nothing.
    for (text, why) in [
        (r#"{"rules": [{"from": ["laptop"], "to": ["lab"], "ssh": "deploy"}]}"#, "\"ssh\" is a list of login users"),
        (r#"{"rules": [{"from": ["laptop"], "to": ["lab"], "ssh": ["a b"]}]}"#, "is not a login user"),
        (r#"{"rules": [{"from": ["laptop"], "to": ["lab"], "ssh": [{"user": "x"}]}]}"#, "is a list of login users"),
    ] {
        std::fs::write(&file, text).unwrap();
        let (rc, _, err) = says(&["net", "policy", "set", &f, "--owner-key", &o]);
        assert!(rc == 65 && err.contains(why), "{text}: {rc} {err}");
    }
    let (rc, _, err) = says(&["net", "policy", "check", "laptop", "a b@lab"]);
    assert!(rc == 64 && err.contains("is not a login user"), "{rc} {err}");
}

// serve is Unix's.
#[cfg(unix)]
#[test]
fn a_member_logs_in_to_serve_by_a_rule_ssh_with_no_key_and_another_is_told_the_rule() {
    let s = Session::start("net-login-serve");
    let cell = match Cell::fake_relay_mode(&s, "normal", "the stand-in relay") {
        Ok(cell) => cell,
        Err((_, why)) => {
            eprintln!("did not run: {why}");
            return;
        }
    };
    let Some((account, root)) = account() else {
        eprintln!("did not run: id gives no name of this account");
        return;
    };
    let at = |flag: &str| cell.args.iter().position(|a| a == flag).map(|i| cell.args[i + 1].clone()).unwrap();
    let (relay, ca) = (at("--relay-host"), at("--ca-file"));
    let pins = ("PODSSH_RELAY_ADDR", "relay-a.test=127.0.0.1");
    let dir = s.home.join("private");
    podssh_relay::cache::private_dir(&dir).unwrap();
    let doc = dir.join("net.doc");
    let (owner, _) = owner_key(&dir, "owner");
    let o = owner.display().to_string();
    let owner_says = |args: &[&str]| {
        let (rc, _, err) = net(&s.home, &doc, args);
        assert_eq!(rc, 0, "{args:?}: {err}");
    };
    owner_says(&["net", "init", "home", "--owner-key", &o]);
    for (name, seed) in [("lab", 0x21), ("laptop", 0x31), ("phone", 0x41), ("other", 0x51)] {
        owner_says(&["net", "add", name, &key_hex(seed), "--owner-key", &o]);
    }
    // laptop by `*`, phone by this account's name, other reaches lab alone.
    let policy = dir.join("policy.json");
    let text = format!(
        r#"{{"rules": [{{"from": ["laptop"], "to": ["lab"], "ssh": ["*"], "note": "any but root"}},
        {{"from": ["phone"], "to": ["lab"], "ssh": ["{account}"], "note": "by name"}},
        {{"from": ["other"], "to": ["lab"]}}]}}"#
    );
    std::fs::write(&policy, text).unwrap();
    owner_says(&["net", "policy", "set", &policy.display().to_string(), "--owner-key", &o]);
    let end = |args: &[String]| {
        let mut cmd = s.stand_in(args, &ca);
        cmd.env(pins.0, pins.1).env("PODSSH_NET", &doc);
        cmd
    };
    let words = |list: &[&str]| list.iter().map(|w| w.to_string()).collect::<Vec<_>>();
    let (rc, _, err) = crate::ran(&mut end(&words(&["relay", "pair", "lab", "--relay-host", &relay])));
    assert_eq!(rc, 0, "podssh relay pair: {err}");
    // serve lab with no authorized key: HOME has no ~/.ssh, and the net is
    // the way in.
    let node_key = key_file(&dir, "node.key", 0x21);
    let serve = words(&["serve", "lab", "--key", &node_key, "--shell", "/bin/sh"]);
    let mut node = end(&serve).stdin(Stdio::null()).stderr(Stdio::piped()).spawn().unwrap();
    let lines = lines_of(&mut node);
    s.keep(node);
    let member = wait_for(&lines, "a member of the net home as lab").expect("the node says its net");
    assert!(member.contains("2 of them (ssh) let members log in here with no key"), "{member}");
    wait_for(&lines, "online").expect("the node is online");
    let said = || lines.try_iter().collect::<Vec<_>>().join("\n");
    // Each client has an SSH key that serve does not list.
    let ssh_key = s.home.join("ssh_key");
    let ssh_key_arg = ssh_key.display().to_string();
    let mut made = s.command(&words(&["keygen", "-q", "-t", "ed25519", "-N", "", "-f", &ssh_key_arg]));
    assert_eq!(crate::ran(&mut made).0, 0, "podssh keygen");
    let login_with = |seed: u8, name: &str, keyed: bool| {
        let key = key_file(&dir, &format!("{name}.key"), seed);
        let mut args = words(&["ssh", "--client-key", &key]);
        if keyed {
            args.extend(words(&["-i", &ssh_key_arg]));
        }
        args.extend(words(&["-o", "IdentitiesOnly=yes"]));
        args.extend(s.common());
        args.extend(words(&["tester@lab", "echo SERVED-$((40+2)); exit 3"]));
        crate::ran(&mut end(&args))
    };
    let login = |seed: u8, name: &str| login_with(seed, name, true);
    // phone, by this account's name: in with no key, said with the rule's note.
    let (rc, out, err) = login(0x41, "phone");
    assert_eq!((rc, out.as_str()), (3, "SERVED-42\n"), "{err}\nthe node:\n{}", said());
    let line = wait_for(&lines, "logged in with no key").expect("the node says the login");
    assert!(line.contains("the member phone of the net home") && line.contains("(by name)"), "{line}");
    // laptop, by `*`: in, unless this account is root.
    let (rc, out, err) = login(0x31, "laptop");
    if root {
        assert_eq!(rc, 255, "root by *: {out} {err}\nthe node:\n{}", said());
        let line = wait_for(&lines, "not an authorized key").expect("the node names the refusal");
        assert!(line.contains("root is taken only by the word root"), "{line}");
    } else {
        assert_eq!((rc, out.as_str()), (3, "SERVED-42\n"), "{err}\nthe node:\n{}", said());
    }
    // other reaches lab, and has no rule ssh: T-1220's refusal, with the
    // rule that would let it in.
    let (rc, out, err) = login(0x51, "other");
    assert!(rc == 255 && out.is_empty(), "{rc} {out} {err}\nthe node:\n{}", said());
    let line = wait_for(&lines, "not an authorized key").expect("the node names the refusal");
    assert!(line.contains("a login takes an SSH key"), "T-1220's remedy: {line}");
    assert!(line.contains("no rule ssh of the net home's policy") && line.contains("podssh net policy set"), "{line}");
    // other with no key at all: the client is told the rule that would let
    // it in (never the policy's serial or another rule), and the node logs
    // the refusal with its whole reason (T-1279).
    said();
    let (rc, out, err) = login_with(0x51, "other", false);
    assert!(rc == 255 && out.is_empty(), "{rc} {out} {err}\nthe node:\n{}", said());
    assert!(err.contains("has no rule ssh that lets other log in to lab with no key"), "{err}");
    let word = if root { "root" } else { account.as_str() };
    assert!(err.contains(&format!(r#"{{"from": ["other"], "to": ["lab"], "ssh": ["{word}"]}}"#)), "{err}");
    assert!(!err.contains("serial") && !err.contains("rule 1"), "the policy's own words: {err}");
    let line = wait_for(&lines, "login with no key refused by the net").expect("the node says the refusal");
    assert!(line.contains("no rule ssh of the net home's policy (serial "), "{line}");
    s.revoke_later("lab");
}

/// A login by the net ends once no rule lets it in more (T-1319); a session
/// whose login was by an authorized key goes on with no rule at all, as does
/// one of a member whose rule stays.
#[cfg(unix)]
#[test]
fn a_login_by_the_net_ends_with_its_rule_and_one_by_a_key_does_not() {
    let s = Session::start("net-login-ends");
    let cell = match Cell::fake_relay_mode(&s, "normal", "the stand-in relay") {
        Ok(cell) => cell,
        Err((_, why)) => {
            eprintln!("did not run: {why}");
            return;
        }
    };
    let Some((account, _)) = account() else {
        eprintln!("did not run: id gives no name of this account");
        return;
    };
    let at = |flag: &str| cell.args.iter().position(|a| a == flag).map(|i| cell.args[i + 1].clone()).unwrap();
    let (relay, ca) = (at("--relay-host"), at("--ca-file"));
    let dir = s.home.join("private");
    podssh_relay::cache::private_dir(&dir).unwrap();
    let doc = dir.join("net.doc");
    let (owner, _) = owner_key(&dir, "owner");
    let o = owner.display().to_string();
    let owner_says = |args: &[&str]| {
        let (rc, _, err) = net(&s.home, &doc, args);
        assert_eq!(rc, 0, "{args:?}: {err}");
    };
    owner_says(&["net", "init", "home", "--owner-key", &o]);
    for (name, seed) in [("lab", 0x21), ("off", 0x31), ("on", 0x41), ("keyed", 0x51)] {
        owner_says(&["net", "add", name, &key_hex(seed), "--owner-key", &o]);
    }
    let policy = dir.join("policy.json");
    let set = |by_net: &str| {
        let text = format!(
            r#"{{"rules": [{{"from": [{by_net}], "to": ["lab"], "ssh": ["{account}"]}},
            {{"from": ["off", "on", "keyed"], "to": ["lab"]}}]}}"#
        );
        std::fs::write(&policy, text).unwrap();
        owner_says(&["net", "policy", "set", &policy.display().to_string(), "--owner-key", &o]);
    };
    set(r#""off", "on""#);
    let end = |args: &[String]| {
        let mut cmd = s.stand_in(args, &ca);
        cmd.env("PODSSH_RELAY_ADDR", "relay-a.test=127.0.0.1").env("PODSSH_NET", &doc);
        cmd
    };
    let words = |list: &[&str]| list.iter().map(|w| w.to_string()).collect::<Vec<_>>();
    let (rc, _, err) = crate::ran(&mut end(&words(&["relay", "pair", "lab", "--relay-host", &relay])));
    assert_eq!(rc, 0, "podssh relay pair: {err}");
    let ssh_key = dir.join("listed").display().to_string();
    let made = crate::ran(&mut s.command(&words(&["keygen", "-q", "-t", "ed25519", "-N", "", "-f", &ssh_key])));
    assert_eq!(made.0, 0, "podssh keygen");
    let (node_key, listed) = (key_file(&dir, "node.key", 0x21), format!("{ssh_key}.pub"));
    let serve = ["serve", "lab", "--key", &node_key, "--shell", "/bin/sh", "--authorized-keys", &listed];
    let mut node = end(&words(&serve)).stdin(Stdio::null()).stderr(Stdio::piped()).spawn().unwrap();
    let lines = lines_of(&mut node);
    s.keep(node);
    wait_for(&lines, "online").expect("the node is online");
    let open = |seed: u8, name: &str, keyed: bool| {
        let key = key_file(&dir, &format!("{name}.key"), seed);
        let mut args = words(&["ssh", "--client-key", &key, "-o", "IdentitiesOnly=yes"]);
        if keyed {
            args.extend(words(&["-i", &ssh_key, "-o", "PreferredAuthentications=publickey"]));
        }
        args.extend(s.common());
        args.extend(words(&["tester@lab", "cat"]));
        crate::open_cat::Open::new(&mut end(&args))
    };
    let (mut off, mut on, mut keyed) = (open(0x31, "off", false), open(0x41, "on", false), open(0x51, "keyed", true));
    set(r#""on""#);
    assert_ne!(off.ended().0, 0);
    let line = wait_for(&lines, "its login by the net").expect("the node says the end of the login");
    assert!(line.contains("no rule ssh of the net home's policy"), "{line}");
    assert!(on.echoes(), "the login of a rule that stays ended");
    assert!(keyed.echoes(), "a login by an authorized key ended with the rule");
    s.revoke_later("lab");
}

/// This account's name, and whether it is root; None where `id` says none.
#[cfg(unix)]
fn account() -> Option<(String, bool)> {
    let id = |flag: &str| Command::new("id").arg(flag).output().ok().filter(|o| o.status.success());
    let name = String::from_utf8(id("-un")?.stdout).ok()?.trim().to_string();
    let uid = String::from_utf8(id("-u")?.stdout).ok()?.trim().to_string();
    (!name.is_empty()).then(|| (name.clone(), uid == "0"))
}

/// An end's key in a private file of `dir`, from one byte.
#[cfg(unix)]
fn key_file(dir: &Path, name: &str, seed: u8) -> String {
    let path = dir.join(name);
    let hex: String = [seed; 32].iter().map(|b| format!("{b:02x}")).collect();
    let _ = std::fs::remove_file(&path);
    podssh_relay::cache::create_private(&path, format!("{hex}\n").as_bytes()).unwrap();
    path.display().to_string()
}
