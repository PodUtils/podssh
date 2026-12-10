//! The grant of a login by a rule `ssh` (T-1228), on documents made here:
//! one table of who logs in at a node as which account, and why not, for
//! the rule's words, root, a key that is no member, a document that fails
//! its check, ends or is too old, and no rule; and the words of `ssh`.

use podssh_relay::identity::PublicKey;
use serde_json::{json, Value};

use super::{judge, Refusal};
use crate::net::doc::Doc;
use crate::net::policy::{self, Want};
use crate::net::policy_ssh::{self, Account};
use crate::net::sign;

const OWNER: &str = include_str!("testdata/owner.pub");

/// A document of the net home with lab (0x21), gw (0x22), laptop (0x31),
/// phone (0x41) and `policy`, if one; members' keys are their bytes.
fn doc_with(policy: Option<Value>) -> Doc {
    let first = Doc::new("home", OWNER.trim(), 1_793_577_600, 4_102_444_800).unwrap();
    let hex = |seed: u8| format!("{seed:02x}").repeat(32);
    let member = |name: &str, seed: u8| json!({"name": name, "key": hex(seed), "roles": ["node"]});
    let members = json!([member("lab", 0x21), member("gw", 0x22), member("laptop", 0x31), member("phone", 0x41)]);
    let next = first.next_whole(1_793_577_700, 4_102_444_800, |whole| {
        whole.insert("members".into(), members);
        if let Some(policy) = policy {
            whole.insert("policy".into(), policy);
        }
    });
    next.unwrap()
}

/// The policy of the table: laptop as deploy, and as each but root by its
/// tag; laptop as root at gw by name; phone reaches lab with no `ssh`.
fn policy() -> Value {
    json!({"tags": {"ops": ["laptop"], "servers": ["lab"]}, "rules": [
        {"from": ["laptop"], "to": ["lab"], "ssh": ["deploy"], "note": "deploys"},
        {"from": ["tag:ops"], "to": ["tag:servers"], "ssh": ["*"]},
        {"from": ["laptop"], "to": ["gw"], "ssh": ["root"]},
        {"from": ["phone"], "to": ["lab"]}
    ]})
}

fn key(seed: u8) -> PublicKey {
    PublicKey([seed; 32])
}

fn user(name: &str) -> Account {
    Account { name: Some(name.into()), root: false }
}

/// uid 0, by any name.
fn root(name: &str) -> Account {
    Account { name: Some(name.into()), root: true }
}

/// What the table wants: in by a rule that the words start, nothing said,
/// or a refusal with these words.
enum Expect {
    In(&'static str),
    Silent,
    Said(&'static str),
}

const NOW: i64 = 1_800_000_000;

/// One row: what, the held document, a closed door, the node's key, the
/// peer's, the account, the time, and what is wanted.
type Row = (&'static str, Result<Option<Doc>, String>, Option<String>, u8, u8, Account, i64, Expect);

/// One rule for each login at a node: the channel's peer must be a member
/// that a rule `ssh` of a signed document in force lets in, as this
/// account; root only by the word root; and with no net, no member or no
/// rule, nothing is granted.
#[test]
fn a_login_is_granted_only_by_a_rule_ssh_of_a_trusted_document_for_a_member() {
    let with = doc_with(Some(policy()));
    // The document's bytes with no signature, as a file that lost its own.
    let unsigned = sign::verify_signed(&with.to_bytes()).map(|signed| Some(signed.doc));
    let other: (&[u8], &[u8]) = (include_bytes!("testdata/net.json"), include_bytes!("testdata/by-other.sig"));
    let by_other = sign::verify(other.0, other.1).map(|signed| Some(signed.doc));
    // A later podssh's field beside `ssh`, and an `ssh` of another form.
    let one = |rule: Value| doc_with(Some(json!({ "rules": [rule] })));
    let later = one(json!({"from": ["laptop"], "to": ["lab"], "ssh": ["deploy"], "later": 1}));
    let other_form = one(json!({"from": ["laptop"], "to": ["lab"], "ssh": [{"user": "deploy"}]}));
    let held = |doc: &Doc| Ok(Some(doc.clone()));
    #[rustfmt::skip]
    let table: Vec<Row> = vec![
        ("a rule names the user", held(&with), None, 0x21, 0x31, user("deploy"), NOW, Expect::In("rule 1 ")),
        ("the rule's note is said", held(&with), None, 0x21, 0x31, user("deploy"), NOW, Expect::In("from laptop to lab, ssh as deploy (deploys)")),
        ("* by a tag, another user", held(&with), None, 0x21, 0x31, user("alice"), NOW, Expect::In("rule 2 ")),
        ("* never takes root", held(&with), None, 0x21, 0x31, root("root"), NOW, Expect::Said("root is taken only by the word root")),
        ("uid 0 by another name", held(&with), None, 0x21, 0x31, root("toor"), NOW, Expect::Said("not as toor")),
        ("root by its word", held(&with), None, 0x22, 0x31, root("root"), NOW, Expect::In("rule 3 ")),
        ("uid 0 named otherwise, by root", held(&with), None, 0x22, 0x31, root("toor"), NOW, Expect::In("rule 3 ")),
        ("root's rule takes no user", held(&with), None, 0x22, 0x31, user("deploy"), NOW, Expect::Said("as root, not as deploy")),
        ("a reach with no ssh", held(&with), None, 0x21, 0x41, user("deploy"), NOW, Expect::Said("no rule ssh of the net home's policy")),
        ("a key that is no member", held(&with), None, 0x21, 0x99, user("deploy"), NOW, Expect::Silent),
        ("a node that is no member", held(&with), None, 0x98, 0x31, user("deploy"), NOW, Expect::Silent),
        ("no net held", Ok(None), None, 0x21, 0x31, user("deploy"), NOW, Expect::Silent),
        ("another key's signature", by_other, None, 0x21, 0x31, user("deploy"), NOW, Expect::Said("not by its owner")),
        ("a document that fails its check", unsigned, None, 0x21, 0x31, user("deploy"), NOW, Expect::Said("cannot be trusted")),
        ("a copy too old", held(&with), Some("its copy is too old".into()), 0x21, 0x31, user("deploy"), NOW, Expect::Said("too old")),
        ("a document that ended", held(&with), None, 0x21, 0x31, user("deploy"), 4_102_444_800, Expect::Said("ended")),
        ("no policy", held(&doc_with(None)), None, 0x21, 0x31, user("deploy"), NOW, Expect::Said("has no policy, so no rule ssh")),
        ("a later field", held(&later), None, 0x21, 0x31, user("deploy"), NOW, Expect::Said("no rule ssh")),
        ("ssh of another form", held(&other_form), None, 0x21, 0x31, user("deploy"), NOW, Expect::Said("no rule ssh")),
    ];
    for (what, held, closed, me, peer, account, now, want) in table {
        let got = judge(held, closed, &key(me), &key(peer), &account, now);
        match (want, got) {
            (Expect::In(words), Ok(granted)) => {
                assert!(granted.by.contains(words), "{what}: {}", granted.by);
                assert_eq!(granted.key, key(peer).fingerprint(), "{what}: the channel's key");
                assert!(granted.who.starts_with("the member laptop of the net home"), "{what}: {}", granted.who);
            }
            (Expect::Silent, Err(None)) => {}
            (Expect::Said(words), Err(Some(Refusal { why, told }))) => {
                assert!(why.contains(words), "{what}: {why}");
                assert!(!why.contains('\n'), "{what}: one line");
                // Only a member that no rule lets in is told the rule that
                // would; the document's state is the node's word alone.
                let by_rule =
                    !["cannot be trusted", "lets no login", "too old", "ended"].iter().any(|s| why.contains(s));
                assert_eq!(told.is_some(), by_rule, "{what}: {told:?}");
                if let Some(told) = told {
                    for part in [r#"{"from": [""#, r#"], "to": [""#, r#"], "ssh": [""#] {
                        assert!(told.contains(part), "{what}: {told}");
                    }
                    for secret in ["serial", "rule 1", "rule 2", "rule 3", "rule 4", "deploys", "not as"] {
                        assert!(!told.contains(secret), "{what}: {secret:?} in {told}");
                    }
                    assert!(!told.contains('\n'), "{what}: one line");
                }
            }
            (_, got) => panic!("{what}: {got:?}"),
        }
    }
}

/// The words of `ssh` against each kind of account, as one rule.
#[test]
fn root_is_taken_only_by_its_word_and_a_name_only_by_its_account() {
    #[rustfmt::skip]
    let table: [(&str, Account, bool); 10] = [
        ("*", user("alice"), true),
        ("*", Account { name: None, root: false }, true),
        ("*", root("root"), false),
        ("root", root("root"), true),
        ("root", root("toor"), true),
        ("root", user("root"), false),
        ("alice", user("alice"), true),
        ("alice", user("bob"), false),
        ("toor", root("toor"), false),
        ("autogroup:nonroot", user("alice"), false),
    ];
    for (word, account, takes) in table {
        assert_eq!(policy_ssh::takes(word, &account), takes, "{word} {account:?}");
    }
    for good in ["deploy", "a.b-c_d", "machine$", "A1"] {
        assert!(policy_ssh::check_user(good).is_ok(), "{good}");
    }
    let long = "a".repeat(33);
    for bad in ["", "a b", "-x", "x/y", "$", long.as_str(), "tag:x"] {
        assert!(policy_ssh::check_user(bad).is_err(), "{bad:?}");
    }
}

/// `net policy check FROM USER@NODE` asks the same rule as the node, and a
/// rule's `ssh` is read, said and checked as the owner sets it.
#[test]
fn a_rule_ssh_is_read_shown_and_checked_strictly() {
    let doc = doc_with(Some(policy()));
    let laptop = doc.member("laptop").unwrap();
    let why = policy::check(&doc, laptop, Want::Login { node: "lab", user: "deploy" }).unwrap();
    assert!(why.starts_with("rule 1 of the net home's policy (serial 2): from laptop to lab, ssh as deploy"), "{why}");
    let why = policy::check(&doc, laptop, Want::Login { node: "lab", user: "root" }).unwrap_err();
    assert!(why.contains(r#""ssh": ["root"]"#), "the owner's rule: {why}");
    // A rule with no `ssh` reads as before, and lets no login.
    let plain = doc_with(Some(json!({"rules": [{"from": ["*"], "to": ["*"]}]})));
    assert!(policy::check(&plain, laptop, Want::Login { node: "lab", user: "deploy" }).is_err());
    assert!(policy::check(&plain, laptop, Want::Node { node: "lab", route: None }).is_ok());
    let set = |rules: Value| policy::checked(&json!({"rules": rules}), &doc);
    let (read, said) = set(json!([{"from": ["laptop"], "to": ["lab"], "ssh": ["deploy", "*", "root"]}])).unwrap();
    assert_eq!(read.rules[0].ssh, ["deploy", "*", "root"]);
    assert!(said.is_empty(), "{said:?}");
    let (_, said) = set(json!([{"from": ["laptop"], "to": ["exit:gw"], "ssh": ["deploy"]}])).unwrap();
    assert!(said.iter().any(|s| s.contains("its \"ssh\" takes nothing")), "{said:?}");
    for (rules, words) in [
        (json!([{"from": ["laptop"], "to": ["lab"], "ssh": "deploy"}]), "\"ssh\" is a list of login users"),
        (json!([{"from": ["laptop"], "to": ["lab"], "ssh": ["a b"]}]), "is not a login user"),
        (json!([{"from": ["laptop"], "to": ["lab"], "ssh": ["deploy"], "ports": [22]}]), "\"ports\" is not one"),
    ] {
        let why = set(rules.clone()).unwrap_err();
        assert!(why.contains(words), "{rules}: {why}");
    }
}

/// pod-e2e sets the session's keys only while a node opens its target, so a
/// call from anywhere else (`--no-e2e`, `--stdio`, a spawned task) has no
/// channel and grants no login by the net, even with a net held.
#[tokio::test]
async fn no_channel_opens_now_so_no_login_by_the_net() {
    assert_eq!(podssh_relay::e2e::ends::opening(), None);
    assert!(super::by_channel().is_none(), "no channel on a plain thread");
    // A task of its own does not inherit a channel's task-local either.
    let spawned = tokio::spawn(async { super::by_channel().is_none() }).await.unwrap();
    assert!(spawned, "no channel on a spawned task");
}
