//! SSH certificates of `podssh serve` against OpenSSH (T-1078): OpenSSH's
//! `ssh-keygen -s` signs a user certificate and serve's host key, and
//! OpenSSH's `ssh`, with `podssh serve --stdio` as its ProxyCommand, logs in
//! by the certificate beside its key under `--trusted-user-ca-keys`, takes
//! the host certificate under a `@cert-authority` line with strict checking,
//! and is refused a certificate for another principal and a revoked serial.
//! A host with no OpenSSH client or no ssh-keygen says that the test did not
//! run. Unix's, as serve is.

#![cfg(unix)]

mod serve_kit;

use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Command, Stdio};

use serve_kit::{finish, have_openssh, keygen, openssh_proxy, scratch, BIN};

fn have_ssh_keygen() -> bool {
    let mut probe = Command::new("ssh-keygen");
    probe.arg("-?").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    probe.status().is_ok()
}

/// OpenSSH's `ssh-keygen` with `args`, which must succeed.
fn ssh_keygen(args: &[&str]) {
    let out = Command::new("ssh-keygen").args(args).stdin(Stdio::null()).output().expect("ssh-keygen runs");
    assert!(out.status.success(), "ssh-keygen {args:?}: {}", String::from_utf8_lossy(&out.stderr));
}

/// A file that serve reads as public: no other may write it, whatever the
/// umask that made it.
fn public(path: &Path) {
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o644)).unwrap();
}

/// `KEY.pub` signed by the CA `ca` for `principal`, valid for an hour
/// from 5 minutes ago, with `more` flags: `KEY-cert.pub`.
fn certify(ca: &Path, key: &Path, principal: &str, more: &[&str]) {
    let public = key.with_extension("pub");
    let mut args = vec!["-q", "-s", path(ca), "-I", principal, "-n", principal, "-V", "-5m:+1h"];
    args.extend_from_slice(more);
    args.push(path(&public));
    ssh_keygen(&args);
}

fn path(p: &Path) -> &str {
    p.to_str().expect("a scratch path in UTF-8")
}

/// The ProxyCommand: serve with the CA file, the principal `anyone` (the
/// login name of the kit, which grants nothing by itself), the host key and
/// its certificate, and `more` after them; no authorized key, so that only
/// a certificate logs in.
fn proxy(home: &Path, more: &str) -> String {
    format!(
        "'{BIN}' serve --stdio --trusted-user-ca-keys '{}' --cert-principals anyone --host-key '{}' \
         --host-certificate '{}'{more}",
        home.join("ca.pub").display(),
        home.join("host_key").display(),
        home.join("host_key-cert.pub").display()
    )
}

#[test]
fn openssh_logs_in_by_a_user_certificate_and_takes_the_host_certificate() {
    if !have_openssh() || !have_ssh_keygen() {
        eprintln!("did not run: no OpenSSH client or ssh-keygen here");
        return;
    }
    let dir = scratch("certificates-openssh");
    let home = dir.0.clone();
    let (ca, id, other, host) = (home.join("ca"), home.join("id"), home.join("other"), home.join("host_key"));
    ssh_keygen(&["-q", "-t", "ed25519", "-N", "", "-C", "test CA", "-f", path(&ca)]);
    keygen(&home, &id);
    keygen(&home, &other);
    keygen(&home, &host);
    // The login name of the kit is anyone; HostKeyAlias names the host.
    certify(&ca, &id, "anyone", &["-z", "77"]);
    certify(&ca, &other, "nobody", &["-z", "78"]);
    certify(&ca, &host, "podssh-serve-test", &["-h"]);
    public(&home.join("ca.pub"));
    public(&home.join("host_key-cert.pub"));
    let ca_line = std::fs::read_to_string(home.join("ca.pub")).unwrap();
    std::fs::write(home.join("known_hosts"), format!("@cert-authority podssh-serve-test {ca_line}")).unwrap();

    // The certificate beside the key logs in, and the host certificate is
    // taken under strict checking with no key of the host recorded.
    let (code, err) = finish(openssh_proxy(&home, &id, "yes", &proxy(&home, ""), &[], &["true"]));
    assert_eq!(code, Some(0), "{err}");
    // serve names the certificate that it took; ssh, that it logged in.
    let taken = err.contains("(certificate ID \"anyone\", serial 77") && err.contains("\"anyone\" is taken");
    assert!(taken && err.contains("Authenticated to"), "the certificate logged in: {err}");
    assert!(err.contains("host certificate of the CA"), "serve's line: {err}");

    // A certificate for another principal is refused, and serve says why.
    let (code, err) = finish(openssh_proxy(&home, &other, "yes", &proxy(&home, ""), &[], &["true"]));
    assert_eq!(code, Some(255), "{err}");
    assert!(err.contains("Permission denied") && err.contains("none of the principals of --cert-principals"), "{err}");

    // A revoked serial is refused.
    std::fs::write(home.join("revoked"), "serial: 77\n").unwrap();
    public(&home.join("revoked"));
    let revoked = format!(" --revoked-keys '{}'", home.join("revoked").display());
    let (code, err) = finish(openssh_proxy(&home, &id, "yes", &proxy(&home, &revoked), &[], &["true"]));
    assert_eq!(code, Some(255), "{err}");
    assert!(err.contains("serial 77 is in the revoked keys"), "{err}");
}
