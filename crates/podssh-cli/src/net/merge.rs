//! `net add NAME KEY` of a member that the net has (T-1116): each field
//! that the command names changes, and each other one stays: an owner who
//! gives a node a new role must not lose its tunnel or its tickets. An
//! empty value (`--tunnel-host ''`) takes its field away. A field kept whose role the
//! new `--roles` takes away goes with the role; a ticket kept that names
//! another key than a new KEY goes with the old key. The line says each
//! change, and what stayed.

use podssh_relay::identity::KeyName;

use super::doc::{self, Member};
use super::edit;
use super::NetArgs;
use crate::relay_settings::Refusal;

/// What a change did to the member, for its one line.
#[derive(Default)]
struct Said {
    changed: Vec<String>,
    kept: Vec<String>,
}

/// The member `name` with the key `key` and the fields of `args`, over
/// `was`, the member of that name in the net; and the line of the change.
pub(super) fn member(
    was: Option<&Member>,
    name: &str,
    key: KeyName,
    args: &NetArgs,
) -> Result<(Member, String), Refusal> {
    let mut said = Said::default();
    let roles = match (args.roles.as_deref(), was) {
        (Some(text), _) => doc::parse_roles(text).map_err(Refusal::usage)?,
        (None, Some(was)) => was.roles.clone(),
        (None, None) => vec!["node".to_string()],
    };
    let new_key = was.is_some_and(|was| was.key.fingerprint() != key.fingerprint());
    if let Some(was) = was {
        if new_key {
            said.changed.push(format!("the key {key}"));
        }
        if was.roles != roles {
            said.changed.push(format!("roles {}", roles.join(",")));
        }
    }
    let routes = pick(
        Field { word: "routes", role: "exit", text: args.routes.as_deref() },
        was.map(|m| m.routes.clone()),
        &roles,
        |text| edit::routes(Some(text), &roles),
        |list| list.join(","),
        &mut said,
    )?;
    let relay = pick(
        Field { word: "relay host", role: "relay", text: args.relay_host.as_deref() },
        was.map(|m| m.relay.clone()),
        &roles,
        |text| edit::relay_host(Some(text), &roles),
        |host| host.clone().unwrap_or_default(),
        &mut said,
    )?;
    let shares = pick(
        Field { word: "shares", role: "share", text: args.shares.as_deref() },
        was.map(|m| m.shares.clone()),
        &roles,
        |text| edit::shares(Some(text), &roles),
        |list| list.join(","),
        &mut said,
    )?;
    let tunnel = pick(
        Field { word: "tunnel", role: "node", text: args.tunnel_host.as_deref() },
        was.map(|m| m.tunnel.clone()),
        &roles,
        |text| edit::tunnel_host(Some(text), &roles),
        |host| host.clone().unwrap_or_default(),
        &mut said,
    )?;
    let mut tickets = was.map(|m| m.tickets.clone()).unwrap_or_default();
    for (kind, text) in [("iroh", args.iroh_ticket.as_deref()), ("derp", args.derp_ticket.as_deref())] {
        match text {
            Some("") => {
                if tickets.remove(kind).is_some() {
                    said.changed.push(format!("the {kind} ticket removed"));
                }
            }
            Some(text) => {
                let ticket = edit::ticket(kind, text, &key)?;
                if tickets.get(kind) != Some(&ticket) {
                    said.changed.push(format!("the {kind} ticket"));
                }
                tickets.insert(kind.to_string(), ticket);
            }
            None => match tickets.get(kind) {
                // A ticket kept past a new key must name that key; one
                // that the old key had is of another node.
                Some(old) if new_key && edit::ticket(kind, old, &key).is_err() => {
                    tickets.remove(kind);
                    said.changed.push(format!("the {kind} ticket dropped, as it does not name the new key"));
                }
                Some(_) => said.kept.push(format!("{kind} ticket")),
                None => {}
            },
        }
    }
    let line = match (was, said.changed.is_empty()) {
        (None, _) => format!("added the member {name}"),
        (Some(_), true) => format!("the member {name} unchanged"),
        (Some(_), false) => format!("changed the member {name}: {}", said.changed.join("; ")),
    };
    let line = match (was.is_some(), said.kept.is_empty()) {
        (true, false) => format!("{line} (kept: {})", said.kept.join(", ")),
        _ => line,
    };
    let member = Member { name: name.to_string(), key, roles, tickets, routes, relay, shares, tunnel };
    Ok((member, line))
}

/// One field of a member, as the command names it.
struct Field<'a> {
    /// Its name in the line.
    word: &'static str,
    /// The role that it goes with.
    role: &'static str,
    /// The flag's value: `None` when the command does not name it, empty to
    /// take it away.
    text: Option<&'a str>,
}

/// The value of `field`: the flag's, checked by `check`; none for an empty
/// one; else `was`, the member's, while its role stays.
fn pick<T: Default + PartialEq>(
    field: Field<'_>,
    was: Option<T>,
    roles: &[String],
    check: impl Fn(&str) -> Result<T, Refusal>,
    show: impl Fn(&T) -> String,
    said: &mut Said,
) -> Result<T, Refusal> {
    let was = was.filter(|value| *value != T::default());
    let Field { word, role, text } = field;
    match (text, was) {
        (Some(""), was) => {
            if was.is_some() {
                said.changed.push(format!("{word} removed"));
            }
            Ok(T::default())
        }
        (Some(text), was) => {
            let value = check(text)?;
            if was.as_ref() != Some(&value) {
                said.changed.push(format!("{word} {}", show(&value)));
            }
            Ok(value)
        }
        (None, Some(was)) if roles.iter().any(|r| r == role) => {
            said.kept.push(word.to_string());
            Ok(was)
        }
        (None, Some(_)) => {
            said.changed.push(format!("{word} dropped with the role {role}"));
            Ok(T::default())
        }
        (None, None) => Ok(T::default()),
    }
}

#[cfg(test)]
mod tests {
    use podssh_relay::identity::Identity;

    use super::*;

    /// The key of one byte, as `net add` takes it.
    fn key(seed: u8) -> KeyName {
        KeyName::parse(&Identity::from_seed(&[seed; 32]).public().hex()).unwrap()
    }

    /// An iroh ticket of that key, which each build reads.
    fn ticket(seed: u8) -> String {
        super::super::iroh_ticket::ticket_of(&Identity::from_seed(&[seed; 32]).public())
    }

    /// n1 with a tunnel and an iroh ticket (T-1116), then
    /// one `add` of n1 for each row; each field that it does not name stays,
    /// and the line says each change and what stayed.
    #[test]
    fn add_of_a_member_that_the_net_has_changes_what_it_names_and_keeps_the_rest() {
        let was = Member {
            name: "n1".into(),
            key: key(1),
            roles: vec!["node".into()],
            tickets: [("iroh".to_string(), ticket(1))].into(),
            routes: Vec::new(),
            relay: None,
            shares: Vec::new(),
            tunnel: Some("t1.example.org".into()),
        };
        let none = NetArgs::default();
        let set = |field: fn(&mut NetArgs, String), value: &str| {
            let mut args = NetArgs::default();
            field(&mut args, value.to_string());
            args
        };
        let roles = |args: &mut NetArgs, v: String| args.roles = Some(v);
        let tunnel = |args: &mut NetArgs, v: String| args.tunnel_host = Some(v);
        let iroh = |args: &mut NetArgs, v: String| args.iroh_ticket = Some(v);
        let mut exit = set(roles, "node,exit");
        exit.routes = Some("10.0.0.0/8".into());
        let kept_both = "changed the member n1: roles node,exit; routes 10.0.0.0/8 (kept: tunnel, iroh ticket)";
        // The seed of KEY, the flags, the tunnel after, whether the ticket
        // stays, and a part of the line.
        #[rustfmt::skip]
        let rows = [
            (1, none.clone(), Some("t1.example.org"), true, "the member n1 unchanged (kept: tunnel, iroh ticket)"),
            (1, exit, Some("t1.example.org"), true, kept_both),
            (1, set(tunnel, "T2.example.org."), Some("t2.example.org"), true, "the member n1: tunnel t2.example.org"),
            (1, set(tunnel, ""), None, true, "changed the member n1: tunnel removed (kept: iroh ticket)"),
            (1, set(iroh, ""), Some("t1.example.org"), false, "the iroh ticket removed (kept: tunnel)"),
            (1, set(roles, "exit"), None, true, "roles exit; tunnel dropped with the role node (kept: iroh ticket)"),
            (2, none.clone(), Some("t1.example.org"), false, "the iroh ticket dropped, as it does not name the new key"),
        ];
        for (seed, args, after, kept, line) in rows {
            let (got, said) = member(Some(&was), "n1", key(seed), &args).unwrap();
            assert!(said.contains(line), "{args:?}: {said}");
            assert_eq!(got.tunnel.as_deref(), after, "{args:?}");
            assert_eq!(got.tickets.contains_key("iroh"), kept, "{args:?}");
        }
        let (fresh, said) = member(None, "n1", key(1), &none).unwrap();
        assert_eq!(said, "added the member n1");
        assert!(fresh.roles == ["node"] && fresh.tunnel.is_none() && fresh.tickets.is_empty(), "{fresh:?}");
        // A word that is no ticket, a ticket of another node, an address.
        for (args, says) in [
            (set(iroh, "bogus-ticket"), "not an iroh ticket"),
            (set(iroh, &ticket(2)), "--iroh-ticket names the node"),
            (set(tunnel, "127.0.0.1"), "an address, not a name"),
        ] {
            let refusal = member(Some(&was), "n1", key(1), &args).unwrap_err();
            assert!(refusal.code == 64 && refusal.message.contains(says), "{args:?}: {refusal}");
        }
    }
}
