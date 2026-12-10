//! `podssh serve --gateway FILE` on the command line (T-836): the route
//! table read at the start, which refuses a file that others may write,
//! that does not read, or that holds no route (78), with one line that
//! names the file and its line; and the flags of serve's own sessions,
//! which a gateway refuses (64): it runs nothing here, and lets in the keys
//! of its routes alone, so a flag that would rule a local session or add a
//! key would be a promise that nothing keeps. `--gateway net:NAME` takes
//! the routes of the net's signed document instead (T-902,
//! `serve_gateway_net.rs`). `--gateway approve:URL` asks an approval service
//! at each login (T-1087, `serve_gateway_approve.rs`).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use podssh_ssh::server::gateway::Table;

use crate::relay_settings::Refusal;
use crate::serve::ServeArgs;
use crate::serve_keys::Sources;

/// The usage errors of `--gateway` and its kin (64), which read no file and
/// need no bind: `serve` asks for them before it binds and drops its
/// capabilities (T-1261), and [`sources`] asks again where a caller skips it.
pub fn usage(args: &ServeArgs) -> Result<(), Refusal> {
    let Some(path) = args.gateway.as_deref() else {
        // With NAME, --net-url and its kin name the net of the node's door
        // too (T-1075); a CA's key is a gateway's alone.
        let node_reads = |flag: &str| args.name.is_some() && flag != "--gateway-ca";
        if let Some(flag) = args.net.given().filter(|flag| !node_reads(flag)) {
            return Err(Refusal::usage(format!("{flag} goes with --gateway net:NAME, a gateway of the net")));
        }
        if let Some(flag) = args.approve.given() {
            return Err(Refusal::usage(format!("{flag} goes with --gateway approve:URL, an approval gateway")));
        }
        return Ok(());
    };
    if let Some(flag) = refused_with(args) {
        return Err(Refusal::usage(format!(
            "--gateway and {flag}: a gateway runs nothing on this host and lets in the keys of its routes alone"
        )));
    }
    if crate::serve_gateway_approve::url_of(path).is_some() {
        return Ok(());
    }
    if let Some(flag) = args.approve.given() {
        return Err(Refusal::usage(format!("{flag} goes with --gateway approve:URL, an approval gateway")));
    }
    if crate::serve_gateway_net::name_of(path).is_none()
        && let Some(flag) = args.net.given()
    {
        return Err(Refusal::usage(format!(
            "--gateway FILE and {flag}: a route file names its own ca-key FILE; {flag} goes with --gateway net:NAME"
        )));
    }
    Ok(())
}

/// Where the keys come from: the route table of `--gateway`, else the
/// authorized keys as before.
pub fn sources(args: &ServeArgs, default: Option<PathBuf>) -> Result<Sources, Refusal> {
    usage(args)?;
    let Some(path) = args.gateway.as_deref() else {
        let certs = crate::serve_cert_files::CertFiles::of(args)?;
        return Sources::of(&args.authorized_key, &args.authorized_keys, default).map(|s| s.with_certificates(certs));
    };
    // An approval service in place of routes (T-1087).
    if let Some(url) = crate::serve_gateway_approve::url_of(path) {
        return crate::serve_gateway_approve::open(url, args).map(Sources::approval_of);
    }
    // The routes of the net's signed document (T-902).
    if let Some(name) = crate::serve_gateway_net::name_of(path) {
        return crate::serve_gateway_net::open(name, args).map(Sources::gateway);
    }
    let table = Table::open(Path::new(path)).map_err(|why| Refusal::config(format!("--gateway {why}")))?;
    Ok(Sources::gateway(Arc::new(table)))
}

/// The first flag given that only serve's own sessions use.
fn refused_with(args: &ServeArgs) -> Option<&'static str> {
    let given = [
        ("--authorized-key", !args.authorized_key.is_empty()),
        ("--authorized-keys", !args.authorized_keys.is_empty()),
        ("--trusted-user-ca-keys", args.trusted_user_ca_keys.is_some()),
        ("--cert-principals", args.cert_principals.is_some()),
        ("--revoked-keys", args.revoked_keys.is_some()),
        ("--shell", args.shell.is_some()),
        ("--pty", args.pty.is_some()),
        ("--motd", args.motd.is_some()),
        ("--shell-integration", args.shell_integration),
        ("--share", args.share),
        ("--keep-lease", args.keep_lease.is_some()),
        ("--totp", args.totp.is_some()),
        ("--publish-remote", args.publish_remote),
        ("--remote-listen", args.remote_listen),
        ("--revoke-ends-sessions", args.revoke_ends_sessions),
        ("--allow-vsock", args.allow_vsock),
    ];
    given.into_iter().find(|(_, set)| *set).map(|(flag, _)| flag)
}

// Unix's, as serve is: the modes are Unix's.
#[cfg(all(test, unix))]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;
    use crate::exitmap::sysexits::{EX_CONFIG, EX_USAGE};

    /// A scratch directory, removed when the test ends, also on a failure.
    struct Scratch(PathBuf);

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn scratch() -> Scratch {
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.subsec_nanos());
        let dir = std::env::temp_dir().join(format!("podssh-serve-gateway-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        Scratch(dir)
    }

    fn key_line() -> String {
        let key = podssh_ssh::keygen::generate(podssh_ssh::keygen::KeyKind::Ed25519, "").unwrap();
        key.public_key().to_openssh().unwrap()
    }

    /// `text` at `name` in `dir`, of `mode`.
    fn write(dir: &Path, name: &str, text: &str, mode: u32) -> PathBuf {
        let path = dir.join(name);
        std::fs::write(&path, text).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode)).unwrap();
        path
    }

    /// Each refusal at the start, by its code and its words: a flag of a
    /// local session (64); a table that is missing, open to others' writes,
    /// broken, empty, or whose CA key others may read (78); a flag of a
    /// gateway of the net where none is, or a net gateway with no CA, a bad
    /// name or an open CA (T-902). A good table gives the gateway's
    /// sources, which read no authorized key.
    #[test]
    fn a_table_is_refused_at_the_start_with_its_code_and_one_true_line() {
        let s = scratch();
        let ca = podssh_ssh::keygen::generate(podssh_ssh::keygen::KeyKind::Ed25519, "").unwrap();
        let ca_text = ca.to_openssh(podssh_ssh::russh::keys::ssh_key::LineEnding::LF).unwrap();
        write(&s.0, "ca", &ca_text, 0o600);
        write(&s.0, "open_ca", &ca_text, 0o644);
        let route = |ca: &str| {
            format!(
                "route alice\nupstream 127.0.0.1:22\nhost-key {}\nprincipal alice\nca-key {ca}\nkey {}\n",
                key_line(),
                key_line()
            )
        };
        let good = write(&s.0, "good", &route("ca"), 0o644);
        let cases: Vec<(&str, ServeArgs, i32, &str)> = vec![
            (
                "a key flag",
                args(&good, |a| a.authorized_key = vec![key_line()]),
                EX_USAGE,
                "--gateway and --authorized-key",
            ),
            ("a shell", args(&good, |a| a.shell = Some("/bin/sh".into())), EX_USAGE, "--gateway and --shell"),
            ("a second factor", args(&good, |a| a.totp = Some("t".into())), EX_USAGE, "--gateway and --totp"),
            ("a share", args(&good, |a| a.share = true), EX_USAGE, "--gateway and --share"),
            ("no file", args(&s.0.join("none"), |_| ()), EX_CONFIG, "none: no such file"),
            ("others may write", args(&write(&s.0, "open", &route("ca"), 0o666), |_| ()), EX_CONFIG, "open"),
            ("a broken line", args(&write(&s.0, "broken", "route a\nbogus x\n", 0o644), |_| ()), EX_CONFIG, "line 2"),
            ("no route", args(&write(&s.0, "empty", "# none\n", 0o644), |_| ()), EX_CONFIG, "holds no route"),
            ("an open CA", args(&write(&s.0, "open_ca_route", &route("open_ca"), 0o644), |_| ()), EX_CONFIG, "ca-key"),
            // The flags of a gateway of the net (T-902), refused before any
            // document is read.
            ("a CA with no gateway", no_gateway(|a| a.net.ca = vec!["ca".into()]), EX_USAGE, "--gateway-ca goes with"),
            ("an owner with no gateway", no_gateway(|a| a.net.owner = Some("k".into())), EX_USAGE, "--net-owner goes"),
            (
                "a URL beside a route file",
                args(&good, |a| a.net.url = Some("https://h/".into())),
                EX_USAGE,
                "--net-url",
            ),
            ("a CA beside a route file", args(&good, |a| a.net.ca = vec!["ca".into()]), EX_USAGE, "own ca-key FILE"),
            ("a net gateway with no CA", args(Path::new("net:gw"), |_| ()), EX_USAGE, "needs --gateway-ca FILE"),
            ("a net gateway's bad name", args(Path::new("net:a.b"), |a| a.net.ca = vec!["c".into()]), EX_USAGE, "name"),
            (
                "an open CA of the net",
                args(Path::new("net:gw"), |a| a.net.ca = vec![s.0.join("open_ca").display().to_string()]),
                EX_CONFIG,
                "--gateway-ca",
            ),
        ];
        for (what, given, code, words) in cases {
            let refusal = sources(&given, None).expect_err(what);
            assert_eq!(refusal.code, code, "{what}: {}", refusal.message);
            assert!(refusal.message.contains(words), "{what}: {}", refusal.message);
            assert!(!refusal.message.contains('\n'), "{what}: one line");
        }
        let sources = sources(&args(&good, |_| ()), None).expect("a good table");
        assert_eq!(sources.table().map(|t| t.now().len()), Some(1));
        let mut said = Vec::new();
        assert!(sources.read(&mut said).expect("no key file is read").is_empty());
    }

    /// The usage errors need no file: serve asks for them before the bind (T-1261), with a table
    /// that is not there.
    #[test]
    fn the_usage_errors_come_before_any_file_is_read() {
        let missing = Path::new("/nonexistent/routes");
        for flag in ["--shell", "--pty", "--motd", "--authorized-key"] {
            let args = args(missing, |a| match flag {
                "--shell" => a.shell = Some("/bin/sh".into()),
                "--pty" => a.pty = Some("no".into()),
                "--motd" => a.motd = Some("/etc/motd".into()),
                _ => a.authorized_key = vec![key_line()],
            });
            let refused = usage(&args).expect_err(flag);
            assert_eq!(refused.code, EX_USAGE, "{flag}");
            assert!(refused.message.contains(flag), "{flag}: {}", refused.message);
        }
        assert!(usage(&args(missing, |_| ())).is_ok(), "a table that is not there is the open's to refuse (78)");
    }

    fn args(table: &Path, change: impl FnOnce(&mut ServeArgs)) -> ServeArgs {
        let mut args = ServeArgs { stdio: true, gateway: Some(table.display().to_string()), ..ServeArgs::default() };
        change(&mut args);
        args
    }

    /// Serve's own keys, with no gateway.
    fn no_gateway(change: impl FnOnce(&mut ServeArgs)) -> ServeArgs {
        let mut args = ServeArgs { stdio: true, authorized_key: vec![key_line()], ..ServeArgs::default() };
        change(&mut args);
        args
    }
}
