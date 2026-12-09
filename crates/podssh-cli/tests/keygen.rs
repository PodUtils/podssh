//! `podssh keygen` as a process. OpenSSH's own `ssh-keygen` checks the keys
//! in the interop harness (`scripts/interop-keygen.sh`); these tests hold the
//! command line, the files and the refusals, and that no private key is ever
//! printed.

mod cleanup;
mod keygen_support;

use std::path::Path;

use keygen_support::*;

#[test]
fn a_key_pair_is_made_and_read_back_and_the_private_key_is_never_printed() {
    let dir = scratch();
    let key = file(&dir, "id_ed25519");
    let made = podssh(&["keygen", "-N", "", "-C", "test@podssh", "-f", &key]);
    assert_eq!(made.code, 0, "{}{}", made.out, made.err);
    assert!(made.out.contains("Your identification has been saved in"), "{}", made.out);
    assert!(made.out.contains("SHA256:") && made.out.contains("test@podssh"), "{}", made.out);
    let public = std::fs::read_to_string(format!("{key}.pub")).unwrap();
    assert!(public.starts_with("ssh-ed25519 ") && public.trim_end().ends_with(" test@podssh"), "{public}");
    let private = std::fs::read_to_string(&key).unwrap();
    assert!(private.starts_with("-----BEGIN OPENSSH PRIVATE KEY-----"), "not OpenSSH's format");
    let body = private.lines().nth(1).unwrap();

    let printed = podssh(&["keygen", "-y", "-f", &key]);
    assert_eq!(printed.code, 0, "{}", printed.err);
    assert_eq!(printed.out.trim_end(), public.trim_end());

    let line = podssh(&["keygen", "-l", "-f", &format!("{key}.pub")]);
    assert_eq!(line.code, 0, "{}", line.err);
    assert!(
        line.out.starts_with("256 SHA256:") && line.out.trim_end().ends_with(" test@podssh (ED25519)"),
        "{}",
        line.out
    );

    for run in [&made, &printed, &line] {
        assert!(!run.out.contains("PRIVATE KEY") && !run.out.contains(body), "a private key was printed");
        assert!(!run.err.contains("PRIVATE KEY") && !run.err.contains(body), "a private key was printed");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn quiet_prints_nothing_and_sizes_are_honoured() {
    let dir = scratch();
    let key = file(&dir, "id_ecdsa");
    let made = podssh(&["ssh-keygen", "-t", "ecdsa", "-b", "384", "-N", "", "-q", "-f", &key]);
    assert_eq!(made.code, 0, "{}", made.err);
    assert!(made.out.is_empty() && made.err.is_empty(), "{}{}", made.out, made.err);
    let line = podssh(&["keygen", "-l", "-f", &key]);
    assert!(line.out.starts_with("384 SHA256:") && line.out.trim_end().ends_with("(ECDSA)"), "{}", line.out);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn an_existing_key_is_never_overwritten() {
    let dir = scratch();
    let key = file(&dir, "id_ed25519");
    assert_eq!(podssh(&["keygen", "-N", "", "-q", "-f", &key]).code, 0);
    let before = std::fs::read(&key).unwrap();
    let again = podssh(&["keygen", "-N", "", "-q", "-f", &key]);
    assert_eq!(again.code, 1, "{}", again.err);
    assert!(again.err.contains("already exists"), "{}", again.err);
    assert_eq!(std::fs::read(&key).unwrap(), before);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_passphrase_on_the_command_line_is_refused_and_nothing_is_written() {
    let dir = scratch();
    let key = file(&dir, "id_ed25519");
    let run = podssh(&["keygen", "-N", "secret words", "-f", &key]);
    assert_eq!(run.code, 64, "{}", run.err);
    assert!(run.err.contains("every process on this host can read it"), "{}", run.err);
    assert!(!run.err.contains("secret words") && !run.out.contains("secret words"));
    assert!(!Path::new(&key).exists());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn with_no_way_to_ask_for_a_passphrase_the_refusal_names_the_remedy() {
    let dir = scratch();
    let key = file(&dir, "id_ed25519");
    let run = podssh(&["keygen", "-f", &key]);
    assert_eq!(run.code, 1, "{}{}", run.out, run.err);
    assert!(run.err.contains("-N ''"), "{}", run.err);
    assert!(!Path::new(&key).exists());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn usage_errors_exit_64_with_nothing_on_stdout() {
    let dir = scratch();
    let key = file(&dir, "k");
    for args in [
        vec!["keygen", "-t", "dsa", "-N", "", "-f", &key],
        vec!["keygen", "-t", "rsa", "-b", "1024", "-N", "", "-f", &key],
        vec!["keygen", "-y"],
        vec!["keygen", "-y", "-l", "-f", &key],
        vec!["keygen", "-N", "", "-C", "two\nlines", "-f", &key],
    ] {
        let run = podssh(&args);
        assert_eq!(run.code, 64, "{args:?}: {}", run.err);
        assert!(run.out.is_empty(), "{args:?}: {}", run.out);
        assert!(run.err.starts_with("podssh keygen: "), "{args:?}: {}", run.err);
    }
    assert!(!Path::new(&key).exists());
    std::fs::remove_dir_all(&dir).unwrap();
}

/// `-p` asks for the old passphrase and the new one two times, and the
/// file keeps its key: `-y` with the new passphrase prints the same public
/// key, and the old passphrase no longer opens it (T-018).
#[test]
fn change_passphrase_keeps_the_key() {
    let dir = scratch();
    let key = file(&dir, "k");
    let ask = askpass(&dir);
    assert_eq!(podssh(&["keygen", "-q", "-N", "", "-C", "the-comment", "-f", &key]).code, 0);
    let public = key_part(&std::fs::read_to_string(format!("{key}.pub")).unwrap());
    let run = podssh_asked(&["keygen", "-p", "-f", &key], &ask, "", "first passphrase");
    assert_eq!(run.code, 0, "{}", run.err);
    assert!(run.out.contains("new passphrase"), "{}", run.out);
    let run = podssh_asked(&["keygen", "-p", "-f", &key], &ask, "first passphrase", "second-one");
    assert_eq!(run.code, 0, "{}", run.err);
    let shown = podssh_asked(&["keygen", "-y", "-f", &key], &ask, "second-one", "");
    assert_eq!(shown.code, 0, "{}", shown.err);
    assert_eq!(key_part(&shown.out), public, "the key changed");
    assert!(shown.out.contains("the-comment"), "the comment is kept: {}", shown.out);
    let old = podssh_asked(&["keygen", "-y", "-f", &key], &ask, "first passphrase", "");
    assert_eq!(old.code, 1, "the old passphrase still opens the key");
    assert!(old.err.contains("incorrect passphrase"), "{}", old.err);
    let wrong = podssh_asked(&["keygen", "-p", "-f", &key], &ask, "not it", "third");
    assert_eq!(wrong.code, 1, "{}", wrong.err);
    let left: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name()).collect();
    assert_eq!(left.len(), 3, "a file was left beside the key: {left:?}");
}

/// A passphrase on the command line, old or new, is refused, and the file
/// is not touched; with nobody to ask, an encrypted key is refused at once.
#[test]
fn change_refuses_a_passphrase_on_the_command_line() {
    let dir = scratch();
    let key = file(&dir, "k");
    let ask = askpass(&dir);
    assert_eq!(podssh_asked(&["keygen", "-q", "-f", &key], &ask, "", "a passphrase").code, 0);
    let before = std::fs::read(&key).unwrap();
    for args in [
        vec!["keygen", "-p", "-P", "secret", "-f", &key],
        vec!["keygen", "-p", "-N", "secret", "-f", &key],
        vec!["keygen", "-c", "-P", "secret", "-C", "x", "-f", &key],
        vec!["keygen", "-p", "-c", "-f", &key],
        vec!["keygen", "-p"],
    ] {
        let run = podssh(&args);
        assert_eq!(run.code, 64, "{args:?}: {}", run.err);
    }
    let run = podssh(&["keygen", "-p", "-N", "", "-f", &key]);
    assert_eq!(run.code, 1, "{}", run.err);
    assert!(run.err.contains("-P ''") && run.err.contains("-N ''"), "{}", run.err);
    assert_eq!(std::fs::read(&key).unwrap(), before, "the key file changed");
}

/// `-c -C NEW` changes the comment in the key and in FILE.pub, and keeps
/// the key and its passphrase.
#[test]
fn change_comment_in_the_key_and_in_its_public_file() {
    let dir = scratch();
    let key = file(&dir, "k");
    let ask = askpass(&dir);
    assert_eq!(podssh_asked(&["keygen", "-q", "-C", "old-comment", "-f", &key], &ask, "", "pass").code, 0);
    let public = key_part(&std::fs::read_to_string(format!("{key}.pub")).unwrap());
    let run = podssh_asked(&["keygen", "-c", "-C", "new-comment", "-f", &key], &ask, "pass", "");
    assert_eq!(run.code, 0, "{}", run.err);
    assert!(run.out.contains("Old comment: old-comment"), "{}", run.out);
    let line = std::fs::read_to_string(format!("{key}.pub")).unwrap();
    assert!(line.trim_end().ends_with(" new-comment"), "{line}");
    assert_eq!(key_part(&line), public);
    let shown = podssh_asked(&["keygen", "-y", "-f", &key], &ask, "pass", "");
    assert_eq!(shown.code, 0, "the passphrase was kept: {}", shown.err);
    assert!(shown.out.trim_end().ends_with(" new-comment"), "{}", shown.out);
}

/// A new key is a file that only its owner may open, and its `.pub` one that
/// others may read and not change, also in a directory that lets others in
/// (T-288): on Windows the group Users may modify each file of the scratch
/// directory, and OpenSSH's own `ssh-keygen`, which refuses a key that
/// others may open, uses the key when it is installed. A missing directory
/// is made private, and `-c` writes the `.pub` again as a new file of the
/// same kind.
#[test]
fn a_new_key_is_private() {
    use podssh_relay::cache::{closed, Others};
    let dir = scratch();
    #[cfg(windows)]
    {
        let out = std::process::Command::new("icacls")
            .arg(&dir)
            .args(["/grant", "*S-1-5-32-545:(OI)(CI)(M)"])
            .output()
            .unwrap();
        assert!(out.status.success(), "icacls: {}", String::from_utf8_lossy(&out.stdout));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let open = |path: &Path| {
        let mut options = std::fs::OpenOptions::new();
        options.read(true);
        // A directory opens on Windows with FILE_FLAG_BACKUP_SEMANTICS.
        #[cfg(windows)]
        std::os::windows::fs::OpenOptionsExt::custom_flags(&mut options, 0x0200_0000);
        options.open(path).unwrap()
    };
    let key = dir.join("k");
    let public = dir.join("k.pub");
    let shown = key.to_string_lossy().into_owned();
    let run = podssh(&["keygen", "-q", "-N", "", "-C", "closed", "-f", &shown]);
    assert_eq!(run.code, 0, "{}", run.err);
    closed(&key, &open(&key), Others::NoAccess).expect("the key is closed to others");
    closed(&public, &open(&public), Others::Read).expect("others may not change the .pub");
    #[cfg(windows)]
    {
        let openssh = Path::new(r"C:\Windows\System32\OpenSSH\ssh-keygen.exe");
        if openssh.exists() {
            let out = std::process::Command::new(openssh).args(["-y", "-f"]).arg(&key).output().unwrap();
            assert!(out.status.success(), "OpenSSH refused the key: {}", String::from_utf8_lossy(&out.stderr));
            assert!(String::from_utf8_lossy(&out.stdout).starts_with("ssh-ed25519 "));
        }
    }
    let run = podssh(&["keygen", "-c", "-C", "renamed", "-q", "-f", &shown]);
    assert_eq!(run.code, 0, "{}", run.err);
    closed(&public, &open(&public), Others::Read).expect("others may not change the new .pub");
    assert!(std::fs::read_to_string(&public).unwrap().trim_end().ends_with(" renamed"));

    // A missing directory of -f is refused, as ssh-keygen refuses it, with
    // nothing made (T-1040); ~/.ssh of the default path is made, private.
    let missing = dir.join("missing");
    let run = podssh(&["keygen", "-q", "-N", "", "-f", &missing.join("k").to_string_lossy()]);
    assert_eq!(run.code, 73, "{}", run.err);
    let want = format!("podssh keygen: no such directory: {}", missing.display());
    assert_eq!(run.err.trim_end(), want);
    assert!(!missing.exists(), "no directory made");
    let home = dir.join("home");
    std::fs::create_dir(&home).unwrap();
    let shown_home = home.to_string_lossy().into_owned();
    let run = podssh_with(
        &["keygen", "-q", "-N", "", "-t", "ed25519"],
        &[("HOME", shown_home.as_str()), ("USERPROFILE", shown_home.as_str())],
    );
    assert_eq!(run.code, 0, "{}", run.err);
    let sub = home.join(".ssh");
    closed(&sub, &open(&sub), Others::NoAccess).expect("the new directory is closed to others");
    let made = sub.join("id_ed25519");
    closed(&made, &open(&made), Others::NoAccess).expect("the key is closed to others");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = |path: &Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!((mode(&key), mode(&public), mode(&sub)), (0o600, 0o644, 0o700));
    }
}

/// An encrypted key of another format is asked for, and `-p` writes it in
/// the format of OpenSSH, the same key (T-287): here a key of PKCS#8. A key
/// of a scheme that podssh does not open (one of PKCS#12) is refused before
/// any question.
#[test]
fn encrypted_formats_are_asked_for_and_converted() {
    let dir = scratch();
    let ask = askpass(&dir);
    let key = podssh_ssh::keygen::generate(podssh_ssh::keygen::KeyKind::Ed25519, "p8").unwrap();
    let mut text = Vec::new();
    podssh_ssh::russh::keys::encode_pkcs8_pem_encrypted(&key, b"p8 words", 2048, &mut text).unwrap();
    let path = file(&dir, "p8");
    std::fs::write(&path, &text).unwrap();
    let run = podssh_asked(&["keygen", "-p", "-f", &path], &ask, "p8 words", "");
    assert_eq!(run.code, 0, "{}", run.err);
    assert!(std::fs::read_to_string(&path).unwrap().starts_with("-----BEGIN OPENSSH PRIVATE KEY-----"));
    let shown = podssh(&["keygen", "-y", "-f", &path]);
    assert_eq!(shown.code, 0, "{}", shown.err);
    assert_eq!(key_part(&shown.out), key_part(&key.public_key().to_openssh().unwrap()), "another key");

    // pbeWithSHA1And3-KeyTripleDES-CBC, as OpenSSL's -v1 PBE-SHA1-3DES writes it.
    let mut der = vec![0x30, 0x30, 0x30, 0x1c, 0x06, 0x0a, 0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x0c, 0x01, 0x03];
    der.extend_from_slice(&[0x30, 0x0e, 0x04, 0x08, 1, 2, 3, 4, 5, 6, 7, 8, 0x02, 0x02, 0x08, 0x00, 0x04, 0x10]);
    der.extend_from_slice(&[0u8; 16]);
    use base64::Engine;
    let body = base64::engine::general_purpose::STANDARD.encode(&der);
    let path = file(&dir, "p12");
    std::fs::write(
        &path,
        format!("-----BEGIN ENCRYPTED PRIVATE KEY-----\n{body}\n-----END ENCRYPTED PRIVATE KEY-----\n"),
    )
    .unwrap();
    let run = podssh(&["keygen", "-p", "-f", &path]);
    assert_eq!(run.code, 1, "{}", run.err);
    assert!(run.err.contains("PKCS#12") && !run.err.contains("terminal"), "asked, or no name: {}", run.err);
}

/// A new key replaces no file (T-970): a `FILE.pub` alone blocks `-f FILE`,
/// and an empty `-f` is a usage error before any line; with a umask of 077
/// the `.pub` is still 0644, as the manual says others may read it.
#[test]
fn a_lone_public_file_blocks_a_new_key_and_an_empty_file_is_refused() {
    let dir = scratch();
    let key = file(&dir, "only");
    std::fs::write(format!("{key}.pub"), "theirs\n").unwrap();
    let run = podssh(&["keygen", "-N", "", "-f", &key]);
    assert_eq!(run.code, 1, "{}{}", run.out, run.err);
    assert!(run.err.contains(&format!("{key}.pub already exists")) && run.out.is_empty(), "{}{}", run.out, run.err);
    assert_eq!(std::fs::read_to_string(format!("{key}.pub")).unwrap(), "theirs\n");
    assert!(!Path::new(&key).exists());
    let run = podssh(&["keygen", "-N", "", "-f", ""]);
    assert_eq!(run.code, 64, "{}{}", run.out, run.err);
    assert!(run.out.is_empty() && run.err.contains("-f needs a file"), "{}{}", run.out, run.err);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let key = file(&dir, "masked");
        let shell = format!("umask 077; exec '{}' keygen -q -N '' -f '{key}'", env!("CARGO_BIN_EXE_podssh"));
        let made = std::process::Command::new("sh").args(["-c", &shell]).output().unwrap();
        assert!(made.status.success(), "{}", String::from_utf8_lossy(&made.stderr));
        let mode = |path: &str| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!((mode(&key), mode(&format!("{key}.pub"))), (0o600, 0o644));
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A key file is read within 1 MiB (T-966), and a damaged one is refused
/// in podssh's words, not a library's (T-974); `-p` with nothing to ask on
/// names the flags that stand in for both passphrases (T-971).
#[test]
fn a_file_too_large_or_damaged_is_refused_in_podssh_s_words() {
    let dir = scratch();
    let big = file(&dir, "big");
    std::fs::write(&big, vec![b'a'; (1 << 20) + 1]).unwrap();
    for flag in ["-l", "-y", "-L"] {
        let run = podssh(&["keygen", flag, "-f", &big]);
        assert_eq!(run.code, 1, "{flag}: {}", run.err);
        assert!(run.err.contains("larger than 1 MiB"), "{flag}: {}", run.err);
    }
    let key = file(&dir, "k");
    assert_eq!(podssh(&["keygen", "-q", "-N", "", "-f", &key]).code, 0);
    let text = std::fs::read_to_string(&key).unwrap();
    let cut = file(&dir, "cut");
    std::fs::write(&cut, &text[..text.len() / 2]).unwrap();
    let run = podssh(&["keygen", "-y", "-f", &cut]);
    assert_eq!(run.code, 1, "{}", run.err);
    assert!(run.err.contains("not a key that podssh reads"), "{}", run.err);
    for library in ["Base64 decoding", "SshKey:", "os error", "stream did not contain"] {
        assert!(!run.err.contains(library), "{library}: {}", run.err);
    }
    let run = podssh(&["keygen", "-p", "-f", &key]);
    assert_eq!(run.code, 1, "{}", run.err);
    assert!(run.err.contains("-N ''") && run.err.contains("-P ''"), "{}", run.err);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Each reader of a private key file that the user names says that others
/// can read it, and goes on, as `podssh ssh -i` does (T-1211): one row for
/// each mode, run on a key of mode 0644 and again on one of 0600, which
/// says nothing.
#[cfg(unix)]
#[test]
fn each_reader_of_a_key_that_others_can_read_says_so_and_goes_on() {
    use std::os::unix::fs::PermissionsExt;
    let dir = scratch();
    let user = file(&dir, "user");
    assert_eq!(podssh(&["keygen", "-q", "-N", "", "-f", &user]).code, 0);
    let user_pub = format!("{user}.pub");
    #[rustfmt::skip]
    let rows: [(&str, &[&str]); 5] = [
        ("-y", &["-y", "-f", "KEY"]),
        ("-s", &["-s", "KEY", "-I", "id", "-n", "me", user_pub.as_str()]),
        ("-Y sign", &["-Y", "sign", "-n", "file", "-f", "KEY"]),
        ("-p", &["-p", "-P", "", "-N", "", "-f", "KEY"]),
        ("-c", &["-c", "-C", "changed", "-f", "KEY"]),
    ];
    for (name, args) in rows {
        for (mode, said) in [(0o644, true), (0o600, false)] {
            let key = file(&dir, &format!("key-{}-{mode:o}", name.replace(' ', "-")));
            let _ = std::fs::remove_file(&key);
            let _ = std::fs::remove_file(format!("{key}.pub"));
            assert_eq!(podssh(&["keygen", "-q", "-N", "", "-f", &key]).code, 0, "{name}");
            std::fs::set_permissions(&key, std::fs::Permissions::from_mode(mode)).unwrap();
            let mut all = vec!["keygen"];
            all.extend(args.iter().map(|a| if *a == "KEY" { key.as_str() } else { *a }));
            let run = podssh(&all);
            assert_eq!(run.code, 0, "{name} {mode:o}: {}", run.err);
            let line = format!("podssh keygen: warning: the key file {key} can be read by others (mode 0644)");
            assert_eq!(run.err.contains(&line), said, "{name} {mode:o}: {}", run.err);
        }
    }
}

/// The smaller lines of the fifth outside pass (T-1213), one table: each
/// says what is there in one line, with its code. An empty principal or
/// host is a usage error; a private key under -L is said once; a file to
/// sign that is a directory is named; -m PEM of an Ed25519 key is a note.
#[test]
fn each_smaller_fault_is_one_true_line() {
    let dir = scratch();
    let key = file(&dir, "key");
    assert_eq!(podssh(&["keygen", "-q", "-N", "", "-f", &key]).code, 0);
    let (public, hosts, new) = (format!("{key}.pub"), file(&dir, "known_hosts"), file(&dir, "new"));
    std::fs::write(&hosts, "").unwrap();
    let shown_dir = dir.display().to_string();
    let signed_dir = format!("podssh keygen: {shown_dir}: ");
    #[rustfmt::skip]
    let rows: [(&[&str], i32, &str); 8] = [
        (&["-s", &key, "-I", "x", "-n", "", &public], 64, "Empty principal name"),
        (&["-s", &key, "-I", "x", "-n", "a,,b", &public], 64, "Empty principal name"),
        (&["-L", "-f", &key], 1, "holds a private key, not a certificate"),
        (&["-R", "", "-f", &hosts], 64, "-R needs a host"),
        (&["-F", "", "-f", &hosts], 64, "-F needs a host"),
        (&["-q", "-Y", "sign", "-n", "file", "-f", &key, &shown_dir], 1, signed_dir.as_str()),
        (&["-q", "-t", "ed25519", "-m", "PEM", "-N", "", "-f", &new], 0, "note: an ED25519 key has no PEM form"),
        (&["-L", "-f", &public], 1, "is not a certificate"),
    ];
    for (args, code, words) in rows {
        let mut all = vec!["keygen"];
        all.extend_from_slice(args);
        let run = podssh(&all);
        assert_eq!(run.code, code, "{args:?}: {}", run.err);
        assert_eq!(run.err.lines().count(), 1, "{args:?}: {}", run.err);
        assert!(run.err.contains(words), "{args:?}: {}", run.err);
    }
    assert!(!Path::new(&file(&dir, "key-cert.pub")).exists(), "an empty principal wrote a certificate");
}
