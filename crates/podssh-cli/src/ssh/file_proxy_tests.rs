use super::*;

fn tokens() -> Tokens {
    Tokens {
        home: None,
        host: "10.0.0.7".into(),
        original: "build".into(),
        port: 2222,
        remote_user: "ann".into(),
        local_user: None,
        local_host: None,
        uid: None,
        alias: "build".into(),
        jump: String::new(),
    }
}

/// The words of a command, or what in it needs a shell.
#[cfg(unix)]
#[test]
fn a_command_is_split_as_a_shell_would_or_refused() {
    let home = Path::new("/home/ann");
    for (command, wanted) in [
        ("nc %h %p", &["nc", "%h", "%p"][..]),
        ("exec nc %h %p", &["nc", "%h", "%p"]),
        ("exec:nc %h", &["nc", "%h"]),
        ("  /opt/my\ttool   x ", &["/opt/my", "tool", "x"]),
        ("'/opt/my tool' 'a b' \"c d\"", &["/opt/my tool", "a b", "c d"]),
        ("tool a''b ''", &["tool", "ab", ""]),
        ("tool '$(x); `y` && \\ *'", &["tool", "$(x); `y` && \\ *"]),
        ("tool \"a;b|c>d(e)*\"", &["tool", "a;b|c>d(e)*"]),
        ("tool a#b a~b", &["tool", "a#b", "a~b"]),
        ("~/bin/tool %n", &["/home/ann/bin/tool", "%n"]),
        ("sh -c 'nc %h %p'", &["sh", "-c", "nc %h %p"]),
        ("/a=b/tool", &["/a=b/tool"]),
    ] {
        assert_eq!(words(command, Some(home)).unwrap(), wanted, "{command}");
    }
    for (command, why) in [
        ("nc %h %p; touch x", "';'"),
        ("nc %h %p & touch x", "'&'"),
        ("nc %h %p | tee x", "'|'"),
        ("nc %h %p 2>/dev/null", "'>'"),
        ("nc < x", "'<'"),
        ("nc $(touch x)", "'$'"),
        ("nc \"$(touch x)\"", "'$'"),
        ("nc \"$HOME\"", "'$'"),
        ("nc `touch x`", "'`'"),
        ("nc \"`touch x`\"", "'`'"),
        ("(nc)", "'('"),
        ("nc a\\ b", "'\\\\'"),
        ("nc \"a\\\"b\"", "'\\\\'"),
        ("nc *", "'*'"),
        ("nc {a,b}", "'{'"),
        ("nc # x", "'#'"),
        ("nc ~/x", "'~'"),
        ("nc\ntouch x", "'\\n'"),
        ("nc 'a\nb'", "'\\n'"),
        ("X=1 nc", "sets a variable"),
        ("./nc %h", "working directory"),
        ("bin/nc %h", "working directory"),
        ("~root/nc", "working directory"),
        ("%h x", "named literally"),
        ("''", "named literally"),
        ("", "names no program"),
        ("exec:", "names no program"),
        ("nc 'x", "not closed"),
    ] {
        let got = words(command, Some(home)).expect_err(command);
        assert!(got.contains(why), "{command}: {got}");
    }
}

/// Each token in a word, and no value that would be more than a name.
#[test]
fn the_tokens_go_into_the_words_and_make_no_new_ones() {
    for (word, wanted) in
        [("%h:%p", "10.0.0.7:2222"), ("%r@%n", "ann@build"), ("100%%", "100%"), ("%%h", "%h"), ("x", "x")]
    {
        assert_eq!(expanded(word, &tokens()).unwrap(), wanted, "{word}");
    }
    for word in ["%", "%d", "%C", "a%"] {
        assert!(expanded(word, &tokens()).is_err(), "{word}");
    }
    for bad in [
        "-oProxyCommand=x",
        "a b",
        "a;b",
        "$(x)",
        "a`b",
        "a'b",
        "a\"b",
        "a|b",
        "a\nb",
        "a&b",
        "ann\\",
        "{a}",
        "a\u{1b}b",
    ] {
        for word in ["%h", "%n", "%r"] {
            let tokens = Tokens { host: bad.into(), original: bad.into(), remote_user: bad.into(), ..tokens() };
            assert!(expanded(word, &tokens).unwrap_err().contains("no plain name"), "{word} {bad:?}");
        }
    }
    let windows = Tokens { remote_user: "CORP\\ann".into(), ..tokens() };
    assert_eq!(expanded("%r", &windows).unwrap(), "CORP\\ann");
}
