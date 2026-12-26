//! The options' words and defaults.

use super::*;

#[test]
fn option_values_parse_as_openssh_spells_them() {
    assert_eq!(StrictHostKeyChecking::parse("accept-new"), Some(StrictHostKeyChecking::AcceptNew));
    assert_eq!(StrictHostKeyChecking::parse("off"), Some(StrictHostKeyChecking::No));
    assert_eq!(StrictHostKeyChecking::parse("maybe"), None);
    assert_eq!(RequestTty::parse("force"), Some(RequestTty::Force));
    assert_eq!(Method::parse("keyboard-interactive"), Some(Method::KeyboardInteractive));
    assert_eq!(LogLevel::parse("debug"), Some(LogLevel::Debug1));
    assert_eq!(LogLevel::from_flags(0, 0), LogLevel::Info);
    assert_eq!(LogLevel::from_flags(3, 0), LogLevel::Debug3);
    assert_eq!(LogLevel::from_flags(2, 1), LogLevel::Quiet);
}

#[test]
fn keepalives_are_on_by_default_and_below_the_relay_idle_cut() {
    let o = Options::new(Hop { user: None, host: "h".into(), port: 22, tls: false }, "u".into());
    let every = o.keepalive_interval.expect("keepalives on by default");
    assert!(every.as_secs() < 180, "the relay cuts idle connections at 180 s");
}
