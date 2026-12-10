//! One table of names against each command that takes one (T-1123): a
//! pair's label (`ssh node://NAME`, `node NAME`, `operator NAME`, `relay
//! status --pair-file FILE NAME`), a route's and a share's name, and a
//! member's name (`net add`, `net mint-token`, `net invite`). Each name that
//! the rule refuses exits 64 with a line that names its cause; each that it
//! takes is not refused for its name. A member that an older owner named in
//! upper case is refused (64) by `podssh ssh NAME` before any road. Each run
//! is offline, and the roads of other parties are off, as a bad name must
//! never reach one. The four commands that make a name (`relay pair`,
//! `node`, `serve NAME`, `net add`) say each fault in one form, with the rule
//! of their name named whole (T-1251): a label takes a dot and 128
//! characters, a member's name neither, so a pair may be no member's.

mod pair_harness;

use std::path::Path;

use pair_harness::{podssh, scratch};

/// The roads of other parties off, beside `PODSSH_OFFLINE`.
const NO_ROADS: &[(&str, &str)] =
    &[("PODSSH_LAST_RESORT", "no"), ("PODSSH_TRANSIT", "no"), ("PODSSH_FORWARDER_FALLBACK", "no")];

/// The words of a refusal for its name, which a name taken never gets.
const REFUSED: &[&str] = &["is not a pair name", "is not a route", "is not a share's name", "is not a name"];

/// A name; the cause that a label, a route and a share say for it, or
/// `None` when the rule takes it; and the cause of a member's name.
struct Case {
    name: String,
    label: Option<&'static str>,
    member: Option<&'static str>,
}

fn cases() -> Vec<Case> {
    let case = |name: &str, label, member| Case { name: name.to_string(), label, member };
    vec![
        case("lab", None, None),
        case("_x", None, None),
        case("web-1", None, None),
        case("a.b", None, Some("'.' is not allowed")),
        case(&"a".repeat(64), None, Some("it has 64 characters, 63 at most")),
        case(&"a".repeat(128), None, Some("it has 128 characters, 63 at most")),
        case(&"a".repeat(129), Some("it has 129 characters, 128 at most"), Some("it has 129 characters, 63 at most")),
        case("Lab", Some("'L' is upper case"), Some("'L' is upper case")),
        case("LAB2", Some("'L' is upper case"), Some("'L' is upper case")),
        case(".lab", Some("it begins with '.'"), Some("'.' is not allowed")),
        case("-x", Some("it begins with '-'"), Some("it begins with '-'")),
        // Not a '/', which `node://NAME/ROUTE` reads as the start of a route.
        case("a b", Some("' ' is not allowed"), Some("' ' is not allowed")),
    ]
}

/// An owner's key made by podssh keygen, and a net of it held in `doc`.
fn a_net(home: &Path, doc: &str) -> String {
    let key = home.join("owner").display().to_string();
    let (rc, _, err) = podssh(home, &["keygen", "-q", "-t", "ed25519", "-N", "", "-f", &key], &[]);
    assert_eq!(rc, 0, "podssh keygen: {err}");
    let (rc, _, err) = podssh(home, &["net", "init", "home", "--owner-key", &key], &[("PODSSH_NET", doc)]);
    assert_eq!(rc, 0, "podssh net init: {err}");
    key
}

/// The verdict of one run: 64 with `cause` when the rule refuses the name,
/// else no refusal of its name.
fn judged(args: &[String], cause: Option<&str>, (rc, out, err): (i32, String, String)) {
    match cause {
        Some(cause) => {
            assert_eq!(rc, 64, "{args:?}: {err}");
            assert!(err.contains(cause), "{args:?} says its cause {cause:?}: {err}");
            assert!(!err.contains("the relay takes"), "{args:?}: no relay reads this name: {err}");
            assert!(out.is_empty(), "{args:?}: stdout {out:?}");
            assert_eq!(err.lines().count(), 1, "{args:?}: one line: {err}");
        }
        None => assert!(!REFUSED.iter().any(|w| err.contains(w)), "{args:?} refused a good name: {err}"),
    }
}

#[test]
fn each_command_that_takes_a_name_holds_one_rule() {
    let home = scratch("names");
    let doc = home.join("net.doc").display().to_string();
    let owner = a_net(&home, &doc);
    let pair_file = home.join("no-pair.json").display().to_string();
    let mut env: Vec<(&str, &str)> = NO_ROADS.to_vec();
    env.push(("PODSSH_NET", doc.as_str()));
    for (i, case) in cases().iter().enumerate() {
        let n = case.name.as_str();
        let token = home.join(format!("token-{i}")).display().to_string();
        let member_key = podssh_relay::identity::Identity::from_seed(&[i as u8 + 1; 32]).public().hex();
        let labels: Vec<Vec<String>> = vec![
            words(&["ssh", &format!("node://{n}"), "true"]),
            words(&["node", n, "127.0.0.1:1"]),
            words(&["operator", n]),
            words(&["relay", "status", "--pair-file", &pair_file, n]),
            words(&["node", "lab", &format!("{n}=127.0.0.1:1")]),
            words(&["ssh", &format!("node://lab/{n}"), "true"]),
            words(&["share", "add", &format!("{n}=127.0.0.1:80"), "--node", "lab"]),
        ];
        for args in labels.iter().filter(|args| !a_flag(args, n)) {
            let refs: Vec<&str> = args.iter().map(String::as_str).collect();
            judged(args, case.label, podssh(&home, &refs, &env));
        }
        let mut members: Vec<Vec<String>> = vec![
            words(&["net", "add", n, &member_key, "--owner-key", &owner]),
            words(&["net", "mint-token", n, "--token-file", &token, "--owner-key", &owner]),
        ];
        // invite of a good name goes on to the run's terminal, which a test
        // may have: only its refusal, which comes first, is run.
        if case.member.is_some() {
            members.push(words(&["net", "invite", n]));
        }
        for args in members.iter().filter(|args| !a_flag(args, n)) {
            let refs: Vec<&str> = args.iter().map(String::as_str).collect();
            judged(args, case.member, podssh(&home, &refs, &env));
        }
    }
}

/// A net's document with the member "Lab", as an older podssh signed one:
/// it reads, and `podssh ssh Lab` and `node://Lab` are refused (64) before
/// any road, with the label's line. Signed by OpenSSH's ssh-keygen, as no
/// podssh signs that name now; a host with no ssh-keygen says that it did
/// not run.
#[test]
fn a_member_named_in_upper_case_is_refused_before_any_road() {
    let home = scratch("names-upper");
    let key = home.join("owner").display().to_string();
    let (rc, _, err) = podssh(&home, &["keygen", "-q", "-t", "ed25519", "-N", "", "-f", &key], &[]);
    assert_eq!(rc, 0, "podssh keygen: {err}");
    let public = std::fs::read_to_string(format!("{key}.pub")).unwrap();
    let public = public.split_whitespace().take(2).collect::<Vec<_>>().join(" ");
    let member = podssh_relay::identity::Identity::from_seed(&[0x21; 32]).public().hex();
    let given = home.join("net.json");
    let text = format!(
        "{{\"podssh-net\":1,\"name\":\"home\",\"serial\":1,\"issued\":1793577600,\"expires\":4102444800,\
         \"owner\":\"{public}\",\"members\":[{{\"name\":\"Lab\",\"key\":\"{member}\",\"roles\":[\"node\"]}}]}}\n"
    );
    std::fs::write(&given, text).unwrap();
    let signed = std::process::Command::new("ssh-keygen")
        .args(["-q", "-Y", "sign", "-f", &key, "-n", "podssh-net"])
        .arg(&given)
        .stdin(std::process::Stdio::null())
        .output();
    let Ok(signed) = signed else {
        eprintln!("did not run: this host has no ssh-keygen");
        return;
    };
    assert!(signed.status.success(), "ssh-keygen -Y sign: {}", String::from_utf8_lossy(&signed.stderr));
    let doc = home.join("held.doc").display().to_string();
    let mut env: Vec<(&str, &str)> = NO_ROADS.to_vec();
    env.push(("PODSSH_NET", doc.as_str()));
    let given = given.display().to_string();
    let (rc, _, err) = podssh(&home, &["net", "take", &given, "--owner", &public], &env);
    assert_eq!(rc, 0, "an older document still reads: {err}");
    let line = "the label \"Lab\" is not a pair name: 'L' is upper case";
    for destination in ["Lab", "tester@Lab", "node://Lab"] {
        let started = std::time::Instant::now();
        let (rc, out, err) = podssh(&home, &["ssh", destination, "true"], &env);
        assert_eq!(rc, 64, "{destination}: {err}");
        assert!(err.contains(line) && out.is_empty(), "{destination}: {err}");
        assert_eq!(err.lines().count(), 1, "{destination}: one line, no road tried: {err}");
        assert!(started.elapsed().as_secs() < 10, "{destination}: refused before any road");
    }
    let (rc, _, err) = podssh(&home, &["ssh", "Lab", "true"], &env);
    assert!(rc == 64 && err.contains("its owner names it again in lower case"), "{err}");
    // podssh ping refuses it the same way, never measuring a host "Lab"
    // (T-1124).
    for destination in ["Lab", "node://Lab"] {
        let (rc, out, err) = podssh(&home, &["ping", destination], &env);
        assert_eq!(rc, 64, "ping {destination}: {err}");
        assert!(err.contains(line) && out.is_empty(), "ping {destination}: {err}");
        assert_eq!(err.lines().count(), 1, "ping {destination}: one line: {err}");
    }
}

/// What a pair's label takes, after each cause of a character.
const LABEL_TAKES: &str = "a name takes lower-case letters, digits, '.', '-' and '_' alone";
/// What a member's name takes, after its upper-case letter.
const MEMBER_TAKES: &str = "a member's name takes lower-case letters, digits, '-' and '_' alone, and no dot";
/// What a name of the net takes, after a character that none takes
/// (`pod-identity`'s words, which a member's name says too).
const NET_TAKES: &str = "letters, digits, '-' and '_' alone, and no dot";

/// The four commands that make a name, on the same names: the line of a
/// refusal, whole, of a pair's label (`relay pair`, `node`, `serve NAME`)
/// and of a member's name (`net add`); `None` when the rule takes it. One
/// fault has one cause in each, then the rule of that name.
#[test]
fn the_four_commands_that_make_a_name_say_each_fault_in_one_form() {
    let home = scratch("names-four");
    let doc = home.join("net.doc").display().to_string();
    let owner = a_net(&home, &doc);
    let mut env: Vec<(&str, &str)> = NO_ROADS.to_vec();
    env.push(("PODSSH_NET", doc.as_str()));
    let long = "a".repeat(64);
    let cut = format!("{:?}...", "a".repeat(32));
    #[rustfmt::skip]
    let rows: Vec<(&str, Option<String>, Option<String>)> = vec![
        (long.as_str(), None, Some(format!("the member's name {cut} is not a name: it has 64 characters, 63 at most"))),
        ("a.b", None, Some(format!("the member's name \"a.b\" is not a name: '.' is not allowed: {NET_TAKES}"))),
        ("a1_b", None, None),
        (
            "Upper",
            Some(format!("the label \"Upper\" is not a pair name: 'U' is upper case: {LABEL_TAKES}")),
            Some(format!("the member's name \"Upper\" is not a name: 'U' is upper case: {MEMBER_TAKES}")),
        ),
        (
            "\u{fc}ber",
            Some(format!("the label \"\u{fc}ber\" is not a pair name: '\u{fc}' is not allowed: {LABEL_TAKES}")),
            Some(format!("the member's name \"\u{fc}ber\" is not a name: '\u{fc}' is not allowed: {NET_TAKES}")),
        ),
        (
            "",
            Some("the label \"\" is not a pair name: it is empty".to_string()),
            Some("the member's name \"\" is not a name: it is empty".to_string()),
        ),
    ];
    for (i, (n, label, member)) in rows.iter().enumerate() {
        let n: &str = n;
        let member_key = podssh_relay::identity::Identity::from_seed(&[i as u8 + 0x41; 32]).public().hex();
        let labels = [
            words(&["relay", "pair", n]),
            words(&["node", n, "127.0.0.1:1"]),
            words(&["serve", n]),
        ];
        for args in &labels {
            let refs: Vec<&str> = args.iter().map(String::as_str).collect();
            judged(args, label.as_deref(), podssh(&home, &refs, &env));
        }
        let args = words(&["net", "add", n, &member_key, "--owner-key", &owner]);
        let refs: Vec<&str> = args.iter().map(String::as_str).collect();
        judged(&args, member.as_deref(), podssh(&home, &refs, &env));
    }
    // No rule says "lower-case letters alone", which leaves out the digits,
    // '-' and '_' that each takes.
    assert!([LABEL_TAKES, MEMBER_TAKES, NET_TAKES].iter().all(|rule| !rule.contains("letters alone")));
}

/// Whether the name `n` is a word of its own that begins with '-', which
/// the parser reads as a flag; `node://-x` and the unit tests of the rule
/// hold that cause.
fn a_flag(args: &[String], n: &str) -> bool {
    n.starts_with('-') && args.iter().any(|a| a.starts_with(n))
}

fn words(list: &[&str]) -> Vec<String> {
    list.iter().map(|w| w.to_string()).collect()
}
