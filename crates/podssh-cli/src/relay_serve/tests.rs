//! The tests of `podssh relay serve`'s own steps: the drop of the
//! capabilities after the bind (T-629), and the ranges of `--routes`
//! (T-635). Apart from `relay_serve.rs`, so that it stays within 500 lines.

use podssh_relay::serve::keys::List;
use podssh_relay::serve::Mint;

use super::*;

// T-629: the drop comes once, after the bind, on a listener that is
// bound; a bind that fails drops nothing; a drop that fails refuses the
// start and its words reach the first line.
#[test]
fn the_drop_happens_once_and_only_after_the_bind() {
    let mut seen = Vec::new();
    let (listener, words) = bind_then_drop("127.0.0.1:0", |bound| {
        seen.push(bound.local_addr().map(|a| a.port() != 0).unwrap_or(false));
        Ok(Some(", dropped".into()))
    })
    .unwrap();
    assert_eq!(seen, [true], "one drop, on a bound listener");
    assert_eq!(words.as_deref(), Some(", dropped"));
    let taken = listener.local_addr().unwrap().to_string();
    let mut called = false;
    let refused = bind_then_drop(&taken, |_| {
        called = true;
        Ok(None)
    })
    .unwrap_err();
    assert_eq!(refused.code, EX_UNAVAILABLE, "{refused:?}");
    assert!(!called, "a bind that failed dropped nothing");
    let refused = bind_then_drop("127.0.0.1:0", |_| Err(Refusal::config("capset after the bind: no"))).unwrap_err();
    assert_eq!((refused.code, refused.message.as_str()), (EX_CONFIG, "capset after the bind: no"));
}

// T-635: the ranges of --routes, strictly, never with --allow-private,
// and named in the first line.
#[test]
fn the_routes_are_read_strictly_and_never_beside_allow_private() {
    assert_eq!(routes_of(None, true), Ok(Vec::new()));
    let routes = routes_of(Some("10.4.0.9, 10.4.1.0/24"), false).unwrap();
    assert_eq!(inside_shown(false, &routes), ", the private targets in 10.4.0.9, 10.4.1.0/24 too");
    assert_eq!(inside_shown(false, &[]), "");
    assert_eq!(inside_shown(true, &[]), ", private targets too");
    let wide = routes_of(Some("10.0.0.5/8"), false).unwrap_err();
    assert_eq!(wide.code, crate::exit_codes::EXIT_USAGE);
    assert!(wide.message.starts_with("--routes 10.0.0.5/8: ") && wide.message.contains("10.0.0.0/8"), "{wide}");
    let both = routes_of(Some("10.4.0.9"), true).unwrap_err();
    assert!(both.code == crate::exit_codes::EXIT_USAGE && both.message.contains("--allow-private"), "{both}");
}

// T-646: the words of `--mint`, a list of a URL among them, and the words
// of the first line for a list whose copy has not come.
#[test]
fn a_list_of_a_url_is_a_word_of_mint_and_its_first_words_need_no_copy() {
    let lists = keys_url::Lists::default();
    let url = mint_of("keys:https://keys.example/owners", None, &lists).unwrap();
    assert!(matches!(&url, Mint::Keys(list) if list.fetched().is_some()), "{url:?}");
    assert_eq!(minting_for(&url).unwrap(), "the keys of the list at https://keys.example/...");
    assert!(matches!(mint_of("keys:owners", None, &lists).unwrap(), Mint::Keys(List::File(_))));
    let refused = mint_of("keys:http://keys.example/owners", None, &lists).unwrap_err();
    assert_eq!(refused.code, crate::exit_codes::EXIT_USAGE, "{refused}");
    let wrong = mint_of("some", None, &lists).unwrap_err();
    assert!(wrong.message.ends_with("where FILE may be an https:// URL"), "{wrong}");
    // No copy, no fetch: a list of a file needs none either.
    assert_eq!(keys_url::first(&Mint::Anyone), Ok(String::new()));
}

// T-1239: the role's secret files open with no wait and have a bound, and
// no rule of the mode: a FIFO with no writer, a device, a directory and a
// file past the bound each stop the start at once (78), in words that hold
// no byte of the file. Each read runs under a time limit: a hang was the
// defect.
#[cfg(unix)]
#[test]
fn a_secret_file_of_the_role_that_is_no_regular_file_stops_the_start_at_once() {
    use std::path::{Path, PathBuf};
    use std::time::Duration;
    let dir = std::env::temp_dir().join(format!("podssh-role-secrets-{:016x}", rand::random::<u64>()));
    std::fs::create_dir_all(&dir).unwrap();
    let fifo = dir.join("fifo");
    let name = std::ffi::CString::new(fifo.as_os_str().as_encoded_bytes()).unwrap();
    // SAFETY: a valid C string; mkfifo reads it and keeps nothing.
    assert_eq!(unsafe { libc::mkfifo(name.as_ptr(), 0o600) }, 0, "{}", std::io::Error::last_os_error());
    // Past each bound: 4096 bytes of a token's secret, 64 KiB of the others.
    let large = dir.join("large");
    std::fs::write(&large, vec![b'a'; 64 * 1024 + 1]).unwrap();
    let paths: [(PathBuf, &str); 4] = [
        (fifo, "a pipe (FIFO), not a regular file"),
        (PathBuf::from("/dev/zero"), "a device, not a regular file"),
        (dir.clone(), "a directory, not a file"),
        (large, "more than the"),
    ];
    // A refusal of the start is 78; its message is the line.
    fn config(r: Refusal) -> String {
        assert_eq!(r.code, EX_CONFIG, "{r}");
        r.message
    }
    fn token_secret(p: &Path) -> Result<(), String> {
        secrets::tokens(&[format!("forward={}", p.display())], |_: &str| None).map(drop).map_err(config)
    }
    fn issuer_key(p: &Path) -> Result<(), String> {
        cover::issuer(Some(p.to_str().unwrap()), None).map(drop).map_err(config)
    }
    fn derp_token(p: &Path) -> Result<(), String> {
        derp_keys::bearer(p).map(drop)
    }
    type Read = fn(&Path) -> Result<(), String>;
    let reads: [(&str, Read); 3] =
        [("--token-secret", token_secret), ("--cover-issuer-key", issuer_key), ("--derp-keys-token", derp_token)];
    for (flag, read) in reads {
        for (path, words) in &paths {
            let (tx, rx) = std::sync::mpsc::channel();
            let owned = path.clone();
            std::thread::spawn(move || {
                let _ = tx.send(read(&owned));
            });
            let shown = path.display();
            let got = rx.recv_timeout(Duration::from_secs(10));
            let got = got.unwrap_or_else(|_| panic!("{flag} {shown}: no end in 10 s"));
            let why = got.expect_err(&format!("{flag} {shown}"));
            assert!(why.starts_with(flag) && why.contains(words), "{flag} {shown}: {why}");
            assert!(!why.contains("os error") && !why.contains("aaaa"), "{flag} {shown}: {why}");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}
