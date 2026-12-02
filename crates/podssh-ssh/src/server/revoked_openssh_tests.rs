//! The KRLs of OpenSSH's own `ssh-keygen -k` (T-1101): one for a CA, with
//! serials that it writes as a list, a range and a bitmap, a key ID, and
//! keys by blob, by SHA-1 and by SHA-256; and one for each CA (`-s none`).
//! Each probe is asked of serve's set and of `ssh-keygen -Q`, which reads
//! the KRL as sshd does, and both must agree with the case. A host with no
//! ssh-keygen says that the test did not run.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use russh::keys::ssh_key::HashAlg;

use super::*;

fn have_ssh_keygen() -> bool {
    let mut probe = Command::new("ssh-keygen");
    probe.arg("-?").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    probe.status().is_ok()
}

/// OpenSSH's `ssh-keygen` with `args`, which must succeed: its stdout.
fn ssh_keygen(args: &[&str]) -> String {
    let out = Command::new("ssh-keygen").args(args).stdin(Stdio::null()).output().expect("ssh-keygen runs");
    assert!(out.status.success(), "ssh-keygen {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn path(p: &Path) -> &str {
    p.to_str().expect("a scratch path in UTF-8")
}

fn scratch() -> PathBuf {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.subsec_nanos());
    let dir = std::env::temp_dir().join(format!("podssh-revoked-krl-{}-{nanos}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A new Ed25519 key `name` in `dir`: its path, with `.pub` beside it.
fn key(dir: &Path, name: &str) -> PathBuf {
    let file = dir.join(name);
    ssh_keygen(&["-q", "-t", "ed25519", "-N", "", "-C", name, "-f", path(&file)]);
    file
}

fn public_line(key: &Path) -> String {
    std::fs::read_to_string(key.with_extension("pub")).unwrap().trim().to_string()
}

/// The certificate `name` of `user`'s key, signed by `ca` with `serial`
/// and `id`: the path of `NAME-cert.pub`.
fn certify(dir: &Path, ca: &Path, user: &Path, name: &str, serial: u64, id: &str) -> PathBuf {
    let public = dir.join(format!("{name}.pub"));
    std::fs::copy(user.with_extension("pub"), &public).unwrap();
    let serial = serial.to_string();
    ssh_keygen(&["-q", "-s", path(ca), "-I", id, "-n", "alice", "-z", &serial, path(&public)]);
    dir.join(format!("{name}-cert.pub"))
}

/// What `ssh-keygen -Q` says of `file` against `krl`: revoked or not.
fn openssh_revokes(krl: &Path, file: &Path) -> bool {
    let out = Command::new("ssh-keygen")
        .args(["-Q", "-f", path(krl), path(file)])
        .stdin(Stdio::null())
        .output()
        .expect("ssh-keygen runs");
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(said.contains(": REVOKED") || said.contains(": ok"), "ssh-keygen -Q {}: {said}", file.display());
    said.contains(": REVOKED")
}

/// What serve's set says of `file`, a public key or a certificate.
fn serve_revokes(set: &Revoked, file: &Path) -> Option<String> {
    let text = std::fs::read_to_string(file).unwrap();
    match Certificate::from_openssh(text.trim()) {
        Ok(cert) => set.certificate(&cert),
        Err(_) => set.key(PublicKey::from_openssh(text.trim()).unwrap().key_data()),
    }
}

/// The types of the sections and of the certificates' subsections of a
/// KRL, read with no check: what ssh-keygen chose to write.
fn kinds(bytes: &[u8]) -> BTreeSet<u8> {
    let u32_at = |at: usize| u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;
    let comment = 8 + 4 + 24 + 4 + u32_at(8 + 4 + 24);
    let mut at = comment + 4 + u32_at(comment);
    let mut kinds = BTreeSet::new();
    while at < bytes.len() {
        let (kind, len) = (bytes[at], u32_at(at + 1));
        kinds.insert(kind);
        if kind == 1 {
            let body = &bytes[at + 5..at + 5 + len];
            let ca_end = 4 + u32::from_be_bytes(body[..4].try_into().unwrap()) as usize;
            let mut sub = ca_end + 4 + u32::from_be_bytes(body[ca_end..ca_end + 4].try_into().unwrap()) as usize;
            while sub < body.len() {
                kinds.insert(body[sub]);
                sub += 5 + u32::from_be_bytes(body[sub + 1..sub + 5].try_into().unwrap()) as usize;
            }
        }
        at += 5 + len;
    }
    kinds
}

#[test]
fn the_krls_of_ssh_keygen_revoke_what_openssh_revokes() {
    if !have_ssh_keygen() {
        eprintln!("did not run: no ssh-keygen here");
        return;
    }
    let dir = scratch();
    let (ca, other_ca, user) = (key(&dir, "ca"), key(&dir, "other_ca"), key(&dir, "user"));
    let (explicit, hashed, by_sha1, by_sha256, kept) =
        (key(&dir, "explicit"), key(&dir, "hashed"), key(&dir, "by_sha1"), key(&dir, "by_sha256"), key(&dir, "kept"));
    let fingerprint = PublicKey::from_openssh(&public_line(&hashed)).unwrap().fingerprint(HashAlg::Sha256);
    // Serials that ssh-keygen writes as a list (5; 1000000 and 5000000), a
    // range (1000-2000) and a bitmap (3000 to 3040, every second one).
    let mut spec = String::from("serial: 5\nserial: 1000-2000\nserial: 1000000\nserial: 5000000\n");
    for serial in (3000..=3040).step_by(2) {
        spec.push_str(&format!("serial: {serial}\n"));
    }
    spec.push_str(&format!(
        "id: bob@desk\nkey: {}\nhash: {fingerprint}\nsha1: {}\nsha256: {}\n",
        public_line(&explicit),
        public_line(&by_sha1),
        public_line(&by_sha256)
    ));
    let (spec_file, krl) = (dir.join("spec"), dir.join("krl"));
    std::fs::write(&spec_file, spec).unwrap();
    ssh_keygen(&["-q", "-k", "-f", path(&krl), "-s", &format!("{}.pub", path(&ca)), path(&spec_file)]);
    // A KRL of each CA: ssh-keygen's `-s none`.
    let (wild_spec, wild) = (dir.join("wild_spec"), dir.join("wild"));
    std::fs::write(&wild_spec, "serial: 77\nid: carol@any\n").unwrap();
    ssh_keygen(&["-q", "-k", "-f", path(&wild), "-s", "none", path(&wild_spec)]);

    let bytes = std::fs::read(&krl).unwrap();
    let seen = kinds(&bytes);
    for kind in [1, 2, 3, 5, 0x20, 0x21, 0x22, 0x23] {
        assert!(seen.contains(&kind), "ssh-keygen wrote no section {kind:#04x}: {seen:?}");
    }
    let set = Revoked::read(&bytes, "krl").unwrap_or_else(|why| panic!("{why}"));
    let wild_set = Revoked::read(&std::fs::read(&wild).unwrap(), "wild").unwrap_or_else(|why| panic!("{why}"));

    let c = |ca: &PathBuf, name: &str, serial: u64, id: &str| certify(&dir, ca, &user, name, serial, id);
    let pub_of = |key: &PathBuf| key.with_extension("pub");
    let (krl, wild) = (krl.as_path(), wild.as_path());
    let cases: Vec<(&Revoked, &Path, PathBuf, Option<&str>)> = vec![
        (&set, krl, c(&ca, "s5", 5, "alice"), Some("its serial 5")),
        (&set, krl, c(&ca, "s6", 6, "alice"), None),
        (&set, krl, c(&ca, "s1500", 1500, "alice"), Some("its serial 1500")),
        (&set, krl, c(&ca, "s2001", 2001, "alice"), None),
        (&set, krl, c(&ca, "s3004", 3004, "alice"), Some("its serial 3004")),
        (&set, krl, c(&ca, "s3005", 3005, "alice"), None),
        (&set, krl, c(&ca, "s3040", 3040, "alice"), Some("its serial 3040")),
        (&set, krl, c(&ca, "s3042", 3042, "alice"), None),
        (&set, krl, c(&ca, "s5000000", 5_000_000, "alice"), Some("its serial 5000000")),
        (&set, krl, c(&other_ca, "o5", 5, "alice"), None),
        (&set, krl, c(&ca, "bob", 9, "bob@desk"), Some("its key ID \"bob@desk\"")),
        (&set, krl, c(&other_ca, "obob", 9, "bob@desk"), None),
        (&set, krl, pub_of(&explicit), Some("the key is in")),
        (&set, krl, pub_of(&hashed), Some("the key's fingerprint is in")),
        (&set, krl, pub_of(&by_sha1), Some("the key's SHA-1 hash is in")),
        (&set, krl, pub_of(&by_sha256), Some("the key's fingerprint is in")),
        (&set, krl, pub_of(&kept), None),
        (&set, krl, pub_of(&user), None),
        (&wild_set, wild, c(&ca, "w77", 77, "alice"), Some("its serial 77")),
        (&wild_set, wild, c(&other_ca, "ow77", 77, "alice"), Some("its serial 77")),
        (&wild_set, wild, c(&other_ca, "carol", 78, "carol@any"), Some("its key ID \"carol@any\"")),
        (&wild_set, wild, c(&ca, "w78", 78, "alice"), None),
    ];
    for (set, krl, file, want) in cases {
        let (ours, theirs) = (serve_revokes(set, &file), openssh_revokes(krl, &file));
        assert_eq!(ours.is_some(), theirs, "{}: serve says {ours:?}, OpenSSH says revoked: {theirs}", file.display());
        match (want, &ours) {
            (None, None) => {}
            (Some(words), Some(why)) if why.contains(words) => {}
            _ => panic!("{}: wanted {want:?}, got {ours:?}", file.display()),
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}
