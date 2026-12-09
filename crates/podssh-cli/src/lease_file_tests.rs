use super::*;
use crate::exitmap::sysexits::EX_CONFIG;

/// A lease for `relay.example` and `/`, signed by a throwaway key.
fn lease() -> String {
    let issuer = podssh_relay::identity::Identity::from_seed(&[7; 32]);
    podssh_relay::lease::mint(&issuer, "relay.example", "/", 1_700_000_000, 60, [1; 16]).unwrap().to_string()
}

/// One table: what the flag and the variable give, and the line of each
/// refusal. A refusal names its source and the file, never the lease.
#[cfg(unix)]
#[test]
fn a_lease_file_is_read_as_a_secret_file_and_a_refusal_never_shows_the_lease() {
    use std::os::unix::fs::PermissionsExt as _;
    let dir = std::env::temp_dir().join(format!("podssh-lease-file-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let write = |name: &str, body: &str, mode: u32| {
        let path = dir.join(name);
        std::fs::write(&path, body).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode)).unwrap();
        path.to_str().unwrap().to_string()
    };
    let text = lease();
    let good = write("good", &format!("{text}\n"), 0o600);
    let open = write("open", &text, 0o644);
    let junk = write("junk", "not a lease\n", 0o600);
    let missing = dir.join("none").to_str().unwrap().to_string();
    // (flag, variable, the refusal's start, or none for an install)
    let table: &[(Option<&str>, Option<&str>, Option<&str>)] = &[
        (Some(&good), None, None),
        (None, Some(&good), None),
        (None, Some("  "), None),
        (None, None, None),
        (Some(&open), None, Some("--lease-file: ")),
        (None, Some(&open), Some("PODSSH_LEASE_FILE: ")),
        (Some(&junk), None, Some("--lease-file: ")),
        (Some(&missing), None, Some("--lease-file: ")),
        // The flag wins: a bad variable beside it is not read.
        (Some(&good), Some(&junk), None),
    ];
    for (flag, env, refusal) in table {
        let got = install(*flag, env.map(String::from));
        match (got, refusal) {
            (Ok(()), None) => {}
            (Err(r), Some(start)) => {
                assert_eq!(r.code, EX_CONFIG, "{flag:?} {env:?}");
                assert!(r.message.starts_with(start) && !r.message.contains(&text), "{}", r.message);
            }
            (got, want) => panic!("{flag:?} {env:?}: {got:?}, wanted {want:?}"),
        }
    }
    let nonlease = install(Some(&junk), None).unwrap_err();
    assert!(nonlease.message.contains("holds no relay lease"), "{nonlease}");
    podssh_relay::context::give_lease(None);
    let _ = std::fs::remove_dir_all(&dir);
}
