//! The limits of `podssh relay serve` that its operator can move (T-704,
//! GitHub #169): `--keepalive`, `--idle`, `--session-hours`,
//! `--max-session-mib` and `--connect`; and the caps of the listener's open
//! connections, `--max-connections-per-address` and `--max-connections`
//! (T-748). The defaults are the compiled caps
//! of the default relay (`Limits::default()`, the facts of `pod-services`).
//! A value above a default is allowed: it moves this role's cut, and a
//! client keeps its own lower budgets, as it only ever lowers them to what
//! `/relays.json` publishes; but a client that names this role takes a cap
//! of a session above the default, or `unlimited` (T-1084). The bounds are
//! for the operator's sense, not a client's safety.

use std::time::Duration;

use podssh_relay::serve::slots::Caps;
use podssh_relay::serve::Limits;

use super::ServeArgs;
use crate::relay_settings::Refusal;

/// A whole number of `unit`s from `least` to `most`, or a usage refusal
/// that names the flag and the range.
fn whole(flag: &str, text: &str, least: u64, most: u64, unit: &str) -> Result<u64, Refusal> {
    match text.trim().parse::<u64>() {
        Ok(n) if (least..=most).contains(&n) => Ok(n),
        _ => Err(Refusal::usage(format!("{flag} {text:?}: {unit}, from {least} to {most}"))),
    }
}

/// `flag`'s value, made into the limit by `make`, else `default`.
fn pick<T>(
    flag: &str,
    text: Option<&str>,
    (least, most, unit): (u64, u64, &str),
    default: T,
    make: impl Fn(u64) -> T,
) -> Result<T, Refusal> {
    match text {
        None => Ok(default),
        Some(text) => whole(flag, text, least, most, unit).map(make),
    }
}

/// `--max-session-mib`: MiB from 1 to 4096, or `unlimited`, no cap of a
/// session at all, which `/relays.json` publishes as the largest whole number
/// (T-1084); else `default`.
fn session_bytes(text: Option<&str>, default: u64) -> Result<u64, Refusal> {
    let Some(text) = text else { return Ok(default) };
    if text.trim().eq_ignore_ascii_case("unlimited") {
        return Ok(podssh_relay::relay::UNLIMITED);
    }
    let mib = whole("--max-session-mib", text, 1, 4096, "MiB");
    mib.map(|m| m << 20).map_err(|refused| Refusal::usage(format!("{}, or unlimited", refused.message)))
}

/// The limits that the flags of `s` give; each other one is the default's.
pub(super) fn of(s: &ServeArgs) -> Result<Limits, Refusal> {
    let mut d = Limits::default();
    if s.quota.is_some() {
        // A session that began under a key's budget runs to its own end: with no
        // cap of it one session could pass the budget by any amount.
        d.bytes = podssh_relay::relay::session_byte_cap();
    }
    let idle = pick("--idle", s.idle.as_deref(), (1, 86_400, "seconds"), d.idle, Duration::from_secs)?;
    Ok(Limits {
        keepalive: pick("--keepalive", s.keepalive.as_deref(), (1, 3600, "seconds"), d.keepalive, Duration::from_secs)?,
        idle,
        half_closed: idle,
        session: pick("--session-hours", s.session_hours.as_deref(), (1, 168, "hours"), d.session, |h| {
            Duration::from_secs(h * 3600)
        })?,
        bytes: session_bytes(s.max_session_mib.as_deref(), d.bytes)?,
        connect: pick("--connect", s.connect.as_deref(), (1, 120, "seconds"), d.connect, Duration::from_secs)?,
        connections: Caps {
            per_address: pick(
                "--max-connections-per-address",
                s.max_connections_per_address.as_deref(),
                (0, 1_000_000, "connections"),
                d.connections.per_address,
                |n| n as usize,
            )?,
            total: pick(
                "--max-connections",
                s.max_connections.as_deref(),
                (0, 1_000_000, "connections"),
                d.connections.total,
                |n| n as usize,
            )?,
        },
        ..d
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(f: impl FnOnce(&mut ServeArgs)) -> Result<Limits, Refusal> {
        let mut s = ServeArgs::default();
        f(&mut s);
        of(&s)
    }

    #[test]
    fn no_flag_is_the_compiled_default() {
        let d = Limits::default();
        let l = of(&ServeArgs::default()).unwrap();
        assert_eq!(
            (l.connect, l.idle, l.session, l.bytes, l.keepalive),
            (d.connect, d.idle, d.session, d.bytes, d.keepalive)
        );
    }

    /// A session has no cap of bytes; under a key's budget it has one, which the
    /// flag moves.
    #[test]
    fn a_session_has_a_cap_with_a_budget_or_a_flag_alone() {
        let bytes = |quota: bool, mib: Option<&str>| {
            let limits = with(|s| {
                s.quota = quota.then(|| "1000".into());
                s.max_session_mib = mib.map(String::from);
            });
            limits.unwrap().bytes
        };
        let none = podssh_relay::relay::UNLIMITED;
        assert_eq!((bytes(false, None), bytes(false, Some("8"))), (none, 8 << 20));
        assert_eq!((bytes(true, None), bytes(true, Some("8"))), (64 << 20, 8 << 20));
        assert_eq!(bytes(true, Some("unlimited")), none);
    }

    #[test]
    fn the_caps_of_open_connections_default_to_256_an_address_and_take_0_for_none() {
        let d = of(&ServeArgs::default()).unwrap().connections;
        assert_eq!((d.per_address, d.total), (256, 0));
        let l = with(|s| {
            s.max_connections_per_address = Some("0".into());
            s.max_connections = Some("5000".into());
        })
        .unwrap();
        assert_eq!((l.connections.per_address, l.connections.total), (0, 5000));
        let refused = with(|s| s.max_connections = Some("-1".into())).unwrap_err();
        assert!(format!("{refused:?}").contains("--max-connections"), "{refused:?}");
    }

    #[test]
    fn each_flag_takes_its_unit() {
        let l = with(|s| {
            s.keepalive = Some("7".into());
            s.idle = Some("5".into());
            s.session_hours = Some("24".into());
            s.max_session_mib = Some("512".into());
            s.connect = Some("30".into());
        })
        .unwrap();
        assert_eq!(l.keepalive, Duration::from_secs(7));
        assert_eq!(l.idle, Duration::from_secs(5));
        assert_eq!(l.session, Duration::from_secs(24 * 3600));
        assert_eq!(l.bytes, 512 << 20);
        assert_eq!(l.connect, Duration::from_secs(30));
    }

    /// A flag, how it is set, two values that it takes and two it refuses.
    type Case = (&'static str, fn(&mut ServeArgs, String), [&'static str; 2], [&'static str; 2]);

    #[test]
    fn each_flag_has_its_bounds_and_refuses_what_is_not_a_whole_number() {
        let set: [Case; 5] = [
            ("--keepalive", |s, v| s.keepalive = Some(v), ["1", "3600"], ["0", "3601"]),
            ("--idle", |s, v| s.idle = Some(v), ["1", "86400"], ["0", "86401"]),
            ("--session-hours", |s, v| s.session_hours = Some(v), ["1", "168"], ["0", "169"]),
            ("--max-session-mib", |s, v| s.max_session_mib = Some(v), ["1", "4096"], ["0", "4097"]),
            ("--connect", |s, v| s.connect = Some(v), ["1", "120"], ["0", "121"]),
        ];
        for (flag, put, good, bad) in set {
            for v in good {
                assert!(with(|s| put(s, v.into())).is_ok(), "{flag} {v}");
            }
            for v in bad.into_iter().chain(["-1", "1.5", "5s", "", "x"]) {
                let refused = with(|s| put(s, v.into())).unwrap_err();
                assert_eq!(refused.code, crate::exit_codes::EXIT_USAGE, "{flag} {v:?}");
                assert!(refused.message.starts_with(&format!("{flag} {v:?}: ")), "{refused}");
            }
        }
        let hours = with(|s| s.session_hours = Some("169".into())).unwrap_err();
        assert!(hours.message.contains("hours, from 1 to 168"), "{hours}");
        let bytes = with(|s| s.max_session_mib = Some("4097".into())).unwrap_err();
        assert!(bytes.message.ends_with("MiB, from 1 to 4096, or unlimited"), "{bytes}");
    }

    /// `unlimited`, in any case, is no cap of a session (T-1084); a number
    /// stays one of MiB.
    #[test]
    fn the_session_s_bytes_may_be_unlimited() {
        for word in ["unlimited", "UNLIMITED", " Unlimited "] {
            let l = with(|s| s.max_session_mib = Some(word.into())).unwrap();
            assert_eq!(l.bytes, podssh_relay::relay::UNLIMITED, "{word:?}");
        }
        let l = with(|s| s.max_session_mib = Some("256".into())).unwrap();
        assert_eq!(l.bytes, 256 << 20);
        for word in ["unlimit", "none", "infinite"] {
            assert!(with(|s| s.max_session_mib = Some(word.into())).is_err(), "{word:?}");
        }
    }
}
