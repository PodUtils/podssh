use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;

use super::*;
use crate::exitmap::sysexits::{EX_CONFIG, EX_USAGE};
use crate::serve_keys::Sources;

/// A scratch directory, removed when the test ends, also on a failure.
struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn scratch() -> Scratch {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.subsec_nanos());
    let dir = std::env::temp_dir().join(format!("podssh-serve-approve-{}-{nanos}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    Scratch(dir)
}

fn write(s: &Scratch, name: &str, text: &str, mode: u32) -> String {
    let path = s.0.join(name);
    std::fs::write(&path, text).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode)).unwrap();
    path.display().to_string()
}

const URL: &str = "approve:https://gw.example.org/api/gw";

/// Each refusal at the start, by its code and its words, and one line that
/// never holds a secret: a flag of an approval gateway with no approve:URL
/// or with another gateway (64), no token or not one CA (64), a hold, a
/// network or a label that does not read (64), a URL in clear to another
/// host (64), a token or a via key open to others, empty or too short, and
/// a CA that does not read (78). A good set gives the service with its
/// defaults, and reads no key.
#[test]
fn an_approval_gateway_is_refused_at_the_start_with_its_code_and_one_true_line() {
    let s = scratch();
    let ca = podssh_ssh::keygen::generate(podssh_ssh::keygen::KeyKind::Ed25519, "").unwrap();
    let ca_text = ca.to_openssh(podssh_ssh::russh::keys::ssh_key::LineEnding::LF).unwrap();
    let ca = write(&s, "ca", &ca_text, 0o600);
    let token = write(&s, "token", "  the-token-s3cret\n", 0o600);
    let open_token = write(&s, "open_token", "the-token-s3cret", 0o644);
    let empty = write(&s, "empty", " \n", 0o600);
    let via = write(&s, "via", &format!("{}\n", "ab".repeat(32)), 0o600);
    let short_via = write(&s, "short_via", "the-short-via-s3cret", 0o600);
    let not_a_key = write(&s, "not_a_key", "x", 0o600);
    let good = |change: &dyn Fn(&mut ServeArgs)| {
        let mut args = ServeArgs { stdio: true, gateway: Some(URL.into()), ..ServeArgs::default() };
        args.net.ca = vec![ca.clone()];
        args.approve.token = Some(token.clone());
        change(&mut args);
        args
    };
    let cases: Vec<(&str, ServeArgs, i32, &str)> = vec![
        (
            "a token with no gateway",
            ServeArgs {
                stdio: true,
                authorized_key: vec!["k".into()],
                approve: ApproveFlags { token: Some("t".into()), ..Default::default() },
                ..ServeArgs::default()
            },
            EX_USAGE,
            "--gateway-token goes with --gateway approve:URL",
        ),
        (
            "a label of a route file",
            good(&|a| a.gateway = Some("routes".into())).with_label(),
            EX_USAGE,
            "--gateway-label goes with",
        ),
        ("no token", good(&|a| a.approve.token = None), EX_USAGE, "needs --gateway-token FILE"),
        ("no CA", good(&|a| a.net.ca.clear()), EX_USAGE, "needs one --gateway-ca FILE"),
        ("two CAs", good(&|a| a.net.ca.push(a.net.ca[0].clone())), EX_USAGE, "needs one --gateway-ca FILE"),
        (
            "a net's URL",
            good(&|a| a.net.url = Some("https://h/".into())),
            EX_USAGE,
            "--net-url goes with --gateway net:NAME",
        ),
        ("a hold of 0", good(&|a| a.approve.hold = Some("0".into())), EX_USAGE, "--gateway-hold \"0\""),
        ("a long hold", good(&|a| a.approve.hold_pty = Some("3601".into())), EX_USAGE, "--gateway-hold-pty"),
        ("a bad network", good(&|a| a.approve.nets = vec!["100.64.0.1/10".into()]), EX_USAGE, "--gateway-upstream-net"),
        ("a bad label", good(&|a| a.approve.label = Some("two words".into())), EX_USAGE, "--gateway-label"),
        (
            "http to another host",
            good(&|a| a.gateway = Some("approve:http://gw.example.org/api/gw".into())),
            EX_USAGE,
            "loopback",
        ),
        ("an open token", good(&|a| a.approve.token = Some(open_token.clone())), EX_CONFIG, "--gateway-token"),
        ("an empty token", good(&|a| a.approve.token = Some(empty.clone())), EX_CONFIG, "is empty"),
        (
            "no token file",
            good(&|a| a.approve.token = Some(s.0.join("none").display().to_string())),
            EX_CONFIG,
            "no such file",
        ),
        (
            "a short via key",
            good(&|a| a.approve.via_key = Some(short_via.clone())),
            EX_CONFIG,
            "32 characters at least",
        ),
        ("a CA that is no key", good(&|a| a.net.ca = vec![not_a_key.clone()]), EX_CONFIG, "--gateway-ca"),
    ];
    for (what, given, code, words) in cases {
        let refusal = crate::serve_gateway::sources(&given, None).expect_err(what);
        assert_eq!(refusal.code, code, "{what}: {}", refusal.message);
        assert!(refusal.message.contains(words), "{what}: {}", refusal.message);
        assert!(!refusal.message.contains('\n'), "{what}: one line");
        assert!(!refusal.message.contains("s3cret"), "{what}: a secret in the line: {}", refusal.message);
    }
    let sources: Sources = crate::serve_gateway::sources(&good(&|a| a.approve.via_key = Some(via.clone())), None)
        .expect("a good approval gateway");
    let approval = sources.approval().expect("an approval");
    assert_eq!((approval.hold, approval.hold_pty), (HOLD, HOLD_PTY));
    assert_eq!(approval.nets, vec![Net::parse(TAILNET).unwrap()]);
    assert_eq!(approval.label, "podssh");
    assert_eq!(approval.via_key.as_deref().map(Vec::len), Some(64), "the via key's text, trimmed, never decoded");
    assert_eq!(approval.service.shown(), "https://gw.example.org/...");
    assert!(!format!("{approval:?}").contains("s3cret"));
    let mut said = Vec::new();
    assert!(sources.read(&mut said).expect("no key file is read").is_empty());
}

trait WithLabel {
    fn with_label(self) -> Self;
}

impl WithLabel for ServeArgs {
    fn with_label(mut self) -> Self {
        self.approve.label = Some("eph-ssh".into());
        self.net.ca.clear();
        self.approve.token = None;
        self
    }
}
