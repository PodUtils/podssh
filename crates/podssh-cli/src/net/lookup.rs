//! A member's name (T-429), as MagicDNS names a host of its tailnet:
//! `node://NAME`, and `podssh ssh NAME` alone, look NAME up in the net
//! first. The net names the member's key, which the end-to-end channel then
//! checks in place of the pins, and its tickets, which race beside the pair
//! kept under NAME when the command line gives none. A name has no dot, so
//! no DNS name is a member's; a fault of the net's file names nothing, and
//! the destination is read as before. A name that an earlier document held
//! and the document held lacks is refused (T-1163, `super::gone`).

use podssh_relay::derp::Ticket;

use super::doc::{check_name, Member};
use super::store;

/// The member named `name`, of the document held.
pub fn member(name: &str) -> Option<Member> {
    if !store::on() || check_name(name).is_err() {
        return None;
    }
    store::held_or_none()?.signed.doc.member(name).cloned()
}

/// `[user@]NAME` as the user and the name, when it has the shape of a
/// member's name alone: a word with a dot, a colon, a slash or a bracket is
/// a host, never a member.
fn shaped(text: &str) -> Option<(Option<String>, &str)> {
    let (user, name) = match text.rsplit_once('@') {
        Some((user, name)) if !user.is_empty() => (Some(user.to_string()), name),
        Some(_) => return None,
        None => (None, text),
    };
    (!name.contains(['.', ':', '/', '[', ']'])).then_some((user, name))
}

/// `[user@]NAME`, where NAME is a member with the role `node`: the user and
/// the name, which the caller reads as `node://[user@]NAME`. A word with a
/// dot, a colon, a slash or a bracket is a host, never a member.
pub fn bare(text: &str) -> Option<(Option<String>, String)> {
    let (user, name) = shaped(text)?;
    member(name).filter(|m| m.has_role("node")).map(|m| (user, m.name))
}

/// The one line that refuses a member that the owner took out of the net
/// (T-1163): said before any connection, with the date, and what to do about
/// an ssh_config alias of the same name.
pub fn removed_line(name: &str, net: &str, at: i64) -> String {
    format!(
        "{name} is no longer in the net {net} (removed by its owner on {}); remove it from your ssh_config too, or \
         use node://{name} for a pair",
        crate::pairs::utc(at.saturating_mul(1000))
    )
}

/// The refusal of `[user@]NAME` when NAME was a member of the net held and
/// is not now; none for a name that no document held, which is read as
/// before (an ssh_config alias or a DNS name).
fn removed(text: &str) -> Option<String> {
    let (_, name) = shaped(text)?;
    if !store::on() || check_name(name).is_err() {
        return None;
    }
    let gone = super::gone::removed(name)?;
    Some(removed_line(name, &gone.net, gone.at))
}

/// The one clause that says a bare word is no member of the net `net` (T-1180).
pub fn unknown_line(name: &str, net: &str) -> String {
    format!("{name} is not a member of the net {net} (podssh net status lists them)")
}

/// The name of the net held, when `name` has the shape of a member's name
/// and the net holds none by it, nor held one (T-1180): the word may still
/// be an ssh_config alias or a DNS name, so this is a hint for a failure
/// that the caller says, never a refusal.
pub fn unknown(name: &str) -> Option<String> {
    if shaped(name)?.0.is_some() || !store::on() || check_name(name).is_err() {
        return None;
    }
    let held = store::held_or_none()?;
    let doc = &held.signed.doc;
    (doc.member(name).is_none() && super::gone::removed(name).is_none()).then(|| doc.name.clone())
}

/// [`bare`], its name checked as a pair's label: a member's name that no
/// pair can take, from an older owner's document, is refused (64) before
/// any road races for it (T-1123).
pub fn bare_checked(text: &str) -> Result<Option<(Option<String>, String)>, String> {
    let Some((user, name)) = bare(text) else { return removed(text).map_or(Ok(None), Err) };
    crate::pairs::check_label(&name).map_err(|refusal| {
        format!(
            "{text:?} is a member of the net, reached as node://{name}: {}; its owner names it again in lower case",
            refusal.message
        )
    })?;
    Ok(Some((user, name)))
}

/// The member's ticket of `kind`, as the owner wrote it.
pub fn ticket(name: &str, kind: &str) -> Option<String> {
    member(name)?.tickets.get(kind).cloned()
}

/// The name of the member's tunnel of Cloudflare's (T-1113), when it reads
/// as [`tunnel_name`], in lower case: a word that does not is kept in the
/// document and never dialled.
pub fn tunnel(name: &str) -> Option<String> {
    tunnel_of(&member(name)?)
}

/// [`tunnel`] of `member`, apart from the net held, for the tests.
pub fn tunnel_of(member: &Member) -> Option<String> {
    tunnel_name(member.tunnel.as_deref()?).ok()
}

/// A member's tunnel as `net add --tunnel-host` writes it and `node://NAME`
/// reads it (T-1116), one check for both: HOST alone, as `cf://HOST` takes
/// it, a DNS name and no address. A user is the operator's to name.
pub fn tunnel_name(text: &str) -> Result<String, String> {
    if text.contains(['@', ':', '/']) {
        return Err("a name alone, with no user, port, path or scheme".into());
    }
    crate::ssh::cloudflare::dns_name(text)
}

/// The text of the DERP ticket that the net has for the member.
pub fn derp_text(name: &str) -> Option<String> {
    member(name)?.tickets.get("derp").cloned()
}

/// The member's DERP ticket, when it reads as one and names the member's
/// own key: a ticket of another node is never dialled for this name.
pub fn derp_ticket(name: &str) -> Option<Ticket> {
    let member = member(name)?;
    let ticket = Ticket::parse(member.tickets.get("derp")?).ok()?;
    member.key.matches(&ticket.node).then_some(ticket)
}

/// The line that gives the owner the command that puts a node's DERP ticket
/// in the net (T-1188). A client could make the node's key on a server from
/// the member's key, but not the server that the node is at: the ticket has
/// it.
pub fn add_line(name: &str, key: &podssh_relay::identity::PublicKey, ticket: &Ticket) -> String {
    format!("for the net's owner: podssh net add {name} {key} --derp-ticket {ticket}")
}

/// [`add_line`], or none when the net held already has this very ticket for
/// `name`: the owner has nothing to do then.
pub fn add_line_unless_held(name: &str, key: &podssh_relay::identity::PublicKey, ticket: &Ticket) -> Option<String> {
    (derp_ticket(name).as_ref() != Some(ticket)).then(|| add_line(name, key, ticket))
}

/// The check of a node's key by the net: `None` when the net does not name
/// `label`; else whether `key` is the member's, and why not. A net that
/// cannot be read could name it, so no key passes then (T-1412).
pub fn check_key(label: &str, key: &podssh_relay::identity::PublicKey) -> Option<Result<(), String>> {
    if let Err(why) = store::door() {
        return Some(Err(no_word(key, &why)));
    }
    let member = member(label)?;
    Some(match member.key.matches(key) {
        true => Ok(()),
        false => Err(format!(
            "the node has the key {key}, but the net's document names {label} with the key {}; if the node's key \
             changed on purpose, its owner gives it in the net (podssh net add {label} KEY); else something on the \
             way may stand in the middle",
            member.key
        )),
    })
}

/// Why no key passes by a net that cannot be read, and what to do.
fn no_word(key: &podssh_relay::identity::PublicKey, why: &str) -> String {
    format!(
        "the net's document cannot be trusted, so the net cannot say whose key {key} is: {why}; repair it, or name \
         the node's key with --node-key KEY"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The owner's line is one line that `net add` reads back: the key and
    /// the ticket name the same node.
    #[test]
    fn the_owner_s_line_is_one_line_that_net_add_reads_back() {
        use podssh_relay::derp::{Key, Server};
        let key = podssh_relay::identity::Identity::from_seed(&[7; 32]).public();
        let ticket = Ticket {
            node: key,
            derp: Key::of_member(&key).unwrap(),
            server: Server::parse("derp.example.com").unwrap(),
        };
        let line = add_line("worker-1", &key, &ticket);
        assert!(!line.contains('\n'));
        let words: Vec<&str> = line.split(' ').collect();
        let at = words.iter().position(|w| *w == "--derp-ticket").unwrap();
        assert_eq!(&words[at - 3..at - 1], ["add", "worker-1"]);
        assert_eq!(words[at - 1], key.to_string());
        assert_eq!(Ticket::parse(words[at + 1]).unwrap(), ticket);
        // With no net held in the test, nothing is held: the line is said.
        assert_eq!(add_line_unless_held("worker-1", &key, &ticket), Some(line));
    }

    #[test]
    fn the_refusal_of_a_removed_name_is_one_line_that_names_what_to_do() {
        let line = removed_line("worker-1", "home", 1_793_577_600);
        assert_eq!(
            line,
            "worker-1 is no longer in the net home (removed by its owner on 2026-11-02T00:00:00Z); remove it from \
             your ssh_config too, or use node://worker-1 for a pair"
        );
        assert!(!line.contains('\n'));
    }

    /// A word that is a host, or has a user with no name, is no member's name.
    #[test]
    fn only_a_name_alone_has_the_shape_of_a_member() {
        let table = [
            ("lab", Some((None, "lab"))),
            ("root@lab", Some((Some("root"), "lab"))),
            ("lab.example", None),
            ("lab:22", None),
            ("a/b", None),
            ("[::1]", None),
            ("@lab", None),
            ("u@lab.example", None),
        ];
        for (text, want) in table {
            let got = shaped(text).map(|(u, n)| (u, n.to_string()));
            let want = want.map(|(u, n)| (u.map(str::to_string), n.to_string()));
            assert_eq!(got, want, "{text}");
        }
    }
}
