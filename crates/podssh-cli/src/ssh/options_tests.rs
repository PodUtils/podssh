//! The tests of `-o`: its three spellings, the first value, the refusals
//! that name the real keyword, and the keywords that are accepted with no
//! effect.

use super::*;

#[test]
fn three_spellings_and_first_value_wins() {
    let mut s = Settings::default();
    s.apply("StrictHostKeyChecking=accept-new").unwrap();
    s.apply("StrictHostKeyChecking yes").unwrap();
    assert_eq!(s.strict, Some(StrictHostKeyChecking::AcceptNew));
    s.apply("Port = 2222").unwrap();
    assert_eq!(s.port, Some(2222));
    s.apply("identityfile=a").unwrap();
    s.apply("IdentityFile b").unwrap();
    assert_eq!(s.identity_files, vec!["a", "b"]);
}

#[test]
fn a_typo_is_an_error_that_names_the_real_option() {
    let err = Settings::default().apply("StrictHostKeyChekcing=no").unwrap_err();
    assert!(err.contains("unknown option"), "{err}");
    assert!(err.contains("StrictHostKeyChecking"), "{err}");
    assert!(Settings::default().apply("NoSuchThing=1").unwrap_err().contains("unknown option"));
}

#[test]
fn bad_values_and_refused_keywords_are_errors() {
    assert!(Settings::default().apply("StrictHostKeyChecking=maybe").is_err());
    assert!(Settings::default().apply("ConnectTimeout=30x").is_err());
    assert!(Settings::default().apply("LocalForward=8080").unwrap_err().contains("LocalForward"));
    Settings::default().apply("LocalForward=8080 db:5432").unwrap();
    assert!(Settings::default().apply("ProxyCommand=nc %h %p").unwrap_err().contains("podssh proxy"));
    Settings::default().apply("ProxyCommand=none").unwrap();
}

/// One rule for the keywords that are noted: OpenSSH's own values pass, any
/// other is bad (64), never "not applied"; and 0 of ConnectTimeout, a number
/// that OpenSSH takes, is refused with words that are true of it.
#[test]
fn a_value_of_a_noted_keyword_is_checked_and_zero_is_not_called_not_a_number() {
    let good = [
        "UpdateHostKeys=ask",
        "UpdateHostKeys=yes",
        "TCPKeepAlive=no",
        "IPQoS=none",
        "IPQoS=af21 cs1",
        "IPQoS=af43 cs7",
        "IPQoS=lowdelay",
        "IPQoS=0x10",
        "IPQoS=46",
        "RekeyLimit=default",
        "RekeyLimit=1G",
        "RekeyLimit=512M 1h",
        "RekeyLimit=default none",
    ];
    for line in good {
        Settings::default().apply(line).unwrap_or_else(|e| panic!("{line}: {e}"));
    }
    let bad = [
        ("UpdateHostKeys=x", "expected yes, no or ask"),
        ("IPQoS=nonsense", "expected one or two of"),
        ("IPQoS=af21 cs1 ef", "expected one or two of"),
        ("IPQoS=af44", "expected one or two of"),
        ("IPQoS=cs8", "expected one or two of"),
        ("IPQoS=300", "expected one or two of"),
        ("RekeyLimit=bad", "expected default, none"),
        ("RekeyLimit=1G 2 3", "expected default, none"),
        ("TCPKeepAlive=maybe", "expected yes or no"),
    ];
    for (line, words) in bad {
        let err = Settings::default().apply(line).unwrap_err();
        assert!(err.starts_with("-o ") && err.contains(words), "{line}: {err}");
    }
    let err = Settings::default().apply("ConnectTimeout=0").unwrap_err();
    assert!(err.contains("0 would end each wait at once") && !err.contains("not a number"), "{err}");
    assert!(Settings::default().apply("ConnectTimeout=-1").unwrap_err().contains("not a number of seconds"));
    Settings::default().apply("ConnectTimeout=1").unwrap();
}

#[test]
fn ignored_keywords_are_accepted_and_remembered() {
    let mut s = Settings::default();
    s.apply("CheckHostIP=yes").unwrap();
    s.apply("HashKnownHosts=yes").unwrap();
    s.apply("hashknownhosts=no").unwrap();
    let names: Vec<&str> = s.ignored.iter().map(|g| g.name.as_str()).collect();
    assert_eq!(names, ["CheckHostIP", "HashKnownHosts"], "the first of each, once");
    // A restriction that podssh does not apply is kept apart, for its note
    // at the default level (T-505).
    s.apply("UpdateHostKeys=yes").unwrap();
    assert_eq!(s.noted, [Given::new("UpdateHostKeys", "yes", &Place::CommandLine)]);
    assert_eq!(s.ignored.len(), 2);
}

/// A list of a restriction is read with its place and applied (T-505): the
/// first holds, and one that leaves nothing is refused where it is read.
#[test]
fn the_lists_of_a_restriction_are_read_where_they_are_given() {
    let mut s = Settings::default();
    s.apply("Ciphers=aes128-ctr").unwrap();
    s.apply_at("Ciphers=3des-cbc", &Place::line("/f", 2, false)).unwrap();
    assert_eq!(s.algorithms.chosen().ciphers, Some(vec!["aes128-ctr".to_string()]));
    assert!(s.ignored.is_empty() && s.noted.is_empty());
    let err = Settings::default().apply("KexAlgorithms=no-such-kex").unwrap_err();
    assert!(err.starts_with("-o KexAlgorithms=no-such-kex: leaves no key exchange"), "{err}");
    assert!(Settings::default().apply("Ciphers=").unwrap_err().contains("missing value"));
}

#[test]
fn set_env_takes_several_pairs() {
    let mut s = Settings::default();
    s.apply("SetEnv=A=1 B=two").unwrap();
    assert_eq!(s.set_env, vec![("A".into(), "1".into()), ("B".into(), "two".into())]);
}

/// LocalCommand and PermitLocalCommand are applied (T-191), not ignored.
#[test]
fn local_command_and_its_permit_are_read() {
    let mut s = Settings::default();
    s.apply("LocalCommand=touch /tmp/lc-%h").unwrap();
    s.apply("PermitLocalCommand yes").unwrap();
    assert_eq!((s.local_command.as_deref(), s.permit_local_command), (Some("touch /tmp/lc-%h"), Some(true)));
    assert!(s.ignored.is_empty(), "{:?}", s.ignored);
    assert!(Settings::default().apply("PermitLocalCommand=maybe").is_err());
}

/// The first ProxyCommand holds, as OpenSSH reads the first alone (T-502):
/// `none`, or podssh's own proxy, and a later one is not read, so the
/// command line's `none` beats a file's command.
#[test]
fn the_first_proxy_command_holds_and_a_later_one_is_not_read() {
    let mut s = Settings::default();
    s.apply("ProxyCommand=none").unwrap();
    let file = Place::line("/etc/f", 2, false);
    s.apply_at("ProxyCommand=ssh -W %h:%p b", &file).unwrap();
    assert_eq!(s.proxy_command, Some(super::ProxyCommand::None));
    let mut s = Settings::default();
    s.apply_at("ProxyCommand=podssh proxy %h %p", &file).unwrap();
    s.apply("ProxyCommand=nc %h %p").unwrap();
    assert_eq!(
        s.proxy_command,
        Some(super::ProxyCommand::Builtin(Given::new("ProxyCommand", "podssh proxy %h %p", &file)))
    );
}

/// A ProxyCommand that holds goes before a later ProxyJump, which OpenSSH
/// 10.3p1 does not read then (`parse_jump` of its `readconf.c`); a
/// ProxyJump given first keeps its hops.
#[test]
fn a_proxy_command_that_holds_goes_before_a_later_proxy_jump() {
    let mut s = Settings::default();
    s.apply("ProxyCommand=none").unwrap();
    s.apply_at("ProxyJump=bastion", &Place::line("/etc/f", 3, false)).unwrap();
    assert_eq!(s.proxy_jump, None, "not read after the ProxyCommand that holds");
    let mut s = Settings::default();
    s.apply("ProxyJump=bastion").unwrap();
    s.apply("ProxyCommand=none").unwrap();
    assert_eq!(s.proxy_jump.as_deref(), Some("bastion"), "given first, it holds");
}

/// A file's command is refused, and names the flag that goes past it with
/// the file's other settings (Q70); the command line's names OpenSSH's way.
#[test]
fn a_proxy_command_that_runs_a_program_is_refused_with_the_way_out() {
    let file = Place::line("/etc/f", 2, false);
    // A file's is kept with its place, and needs a consent to start (#462).
    for value in ["ssh -W %h:%p b", "exec:ssh -W %h:%p b"] {
        let mut s = Settings::default();
        s.apply_at(&format!("ProxyCommand={value}"), &file).unwrap();
        assert_eq!(s.proxy_command, Some(super::ProxyCommand::File(Given::new("ProxyCommand", value, &file))));
    }
    let err = Settings::default().apply_at("ProxyCommand=podssh proxy --relay-host r %h %p", &file).unwrap_err();
    assert!(err.contains("podssh proxy %h %p") && err.contains("-o ProxyCommand=none"), "{err}");
    let err = Settings::default().apply("ProxyCommand=nc %h %p").unwrap_err();
    assert!(err.contains("podssh proxy %h %p") && !err.contains("ProxyCommand=none"), "{err}");
}

/// A value of one word in double quotes is the word, for each keyword that
/// podssh applies, as OpenSSH splits a line: `Port "2201"` is port 2201.
#[test]
fn each_keyword_takes_its_value_in_double_quotes() {
    // A list, a command and a forward keep their quotes for their own reading.
    let one_word = |k: &&keywords::Keyword| {
        !k.sample.contains(' ') && !values::SPLIT_LATER.contains(&k.name.to_ascii_lowercase().as_str())
    };
    for k in keywords::HONOURED.iter().filter(one_word) {
        let (mut plain, mut quoted) = (Settings::default(), Settings::default());
        plain.apply(&format!("{} {}", k.name, k.sample)).unwrap_or_else(|e| panic!("{}: {e}", k.name));
        quoted.apply(&format!("{} \"{}\"", k.name, k.sample)).unwrap_or_else(|e| panic!("{} quoted: {e}", k.name));
        assert_eq!(format!("{plain:?}"), format!("{quoted:?}"), "{} \"{}\"", k.name, k.sample);
    }
    let mut s = Settings::default();
    s.apply("User \"a b\"").unwrap();
    s.apply("HostName=\"127.0.0.1\"").unwrap();
    assert_eq!((s.user.as_deref(), s.host_name.as_deref()), (Some("a b"), Some("127.0.0.1")));
    assert!(Settings::default().apply("Port \"\"").unwrap_err().contains("missing value"));
    // A list keeps its quotes for its own reading, which removes them.
    s.apply("UserKnownHostsFile \"/a b\" /c").unwrap();
    assert_eq!(s.user_known_hosts, Some(vec!["/a b".to_string(), "/c".to_string()]));
}
