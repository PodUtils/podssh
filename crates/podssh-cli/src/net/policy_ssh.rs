//! A rule `ssh` of the net's policy (T-1228, the owner's ruling on T-1220):
//! a member that a rule lets reach a node may log in there with no key, as
//! one of the rule's login users, as Tailscale SSH's rules do. The words of
//! `ssh`: `*`, each account but root; `root`, root alone, never by `*`; or
//! an account's name. A word of another form takes nothing, so that a later
//! podssh's word lets nobody in here.
//!
//! `podssh serve` runs each session as the one account that runs it, and
//! the login name selects nothing (as a certificate's principal, T-1078):
//! so the rule is asked for that account, root by its uid. With no policy,
//! or no rule with `ssh`, no login comes by the net.

use super::doc::{Doc, Member};
use super::policy::Want;

/// The forms of a word of `ssh`, as a refusal names them.
pub const FORMS: &str = "* (each user but root), root, or a user's name";

/// The account that a login would take.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Account {
    /// Its name in the user database; none where it has none.
    pub name: Option<String>,
    /// uid 0: only the word `root` takes it, whatever its name.
    pub root: bool,
}

impl Account {
    /// The account of a user's name, as `net policy check` asks for it.
    pub fn named(user: &str) -> Account {
        Account { name: Some(user.to_string()), root: user == "root" }
    }

    /// The account that runs this process: its effective uid's entry.
    pub fn running() -> Account {
        let uid = crate::ssh::resolve::effective_uid();
        Account { name: crate::ssh::resolve::account_name(), root: uid == Some(0) }
    }

    fn shown(&self) -> String {
        match (&self.name, self.root) {
            (Some(name), _) => name.clone(),
            (None, true) => "root".to_string(),
            (None, false) => "an account with no name".to_string(),
        }
    }
}

/// What a member that no rule lets in at `node` as `account` may be told
/// (T-1279): the rule that would, which the net's owner sets, in one line.
/// It holds no serial, no number or word of another rule, and not whether
/// the policy holds a rule that names another account.
pub fn told(net: &str, member: &str, node: &str, account: &Account) -> String {
    let word = match (account.root, &account.name) {
        (true, _) => "root".to_string(),
        (false, Some(name)) => name.clone(),
        (false, None) => "*".to_string(),
    };
    format!(
        "the net {net} has no rule ssh that lets {member} log in to {node} with no key; the owner adds a rule \
         {{\"from\": [\"{member}\"], \"to\": [\"{node}\"], \"ssh\": [\"{word}\"]}} with podssh net policy set FILE"
    )
}

/// Whether a word of `ssh` is a user's name: 1 to 32 of letters, digits,
/// `.`, `_` and `-`, not first a `-`, with a last `$` allowed.
pub fn check_user(word: &str) -> Result<(), String> {
    let body = word.strip_suffix('$').unwrap_or(word);
    let ok = !body.is_empty()
        && word.len() <= 32
        && !body.starts_with('-')
        && body.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'));
    if ok {
        Ok(())
    } else {
        Err(format!("{word:?} is not a login user: {FORMS}"))
    }
}

/// Whether the word of a rule's `ssh` takes `account`.
pub fn takes(word: &str, account: &Account) -> bool {
    match word {
        "root" => account.root,
        // Root only by its own word: `*` and a name never reach uid 0.
        _ if account.root => false,
        "*" => true,
        name => check_user(name).is_ok() && account.name.as_deref() == Some(name),
    }
}

/// Which rule lets `from` log in with no key at the node `node` as
/// `account`: `Ok` names it, `Err` says why none, with what the owner adds.
pub fn login(doc: &Doc, from: &Member, node: &str, account: &Account) -> Result<String, String> {
    let (net, serial, name, user) = (&doc.name, doc.serial, &from.name, account.shown());
    let reach = Want::Node { node, route: None };
    let add = format!(
        "the owner adds a rule {{\"from\": [\"{name}\"], \"to\": [\"{node}\"], \"ssh\": [\"{}\"]}} with podssh net \
         policy set FILE",
        if account.root { "root" } else { user.as_str() }
    );
    let Some(policy) = &doc.policy else {
        return Err(format!("the net {net} has no policy, so no rule ssh lets {name} log in to {node}: {add}"));
    };
    let mut near = None;
    for (at, rule) in policy.rules.iter().enumerate() {
        if rule.ssh.is_empty() || !rule.lets(policy, name, reach) {
            continue;
        }
        if rule.ssh.iter().any(|word| takes(word, account)) {
            return Ok(format!("rule {} of the net {net}'s policy (serial {serial}): {rule}", at + 1));
        }
        if near.is_none() {
            near = Some((at + 1, rule.ssh.join(", ")));
        }
    }
    Err(match near {
        Some((n, users)) => format!(
            "rule {n} of the net {net}'s policy (serial {serial}) lets {name} log in to {node} as {users}, not as \
             {user}{}; {add}",
            if account.root { " (root is taken only by the word root)" } else { "" }
        ),
        None => format!("no rule ssh of the net {net}'s policy (serial {serial}) lets {name} log in to {node}: {add}"),
    })
}

/// What a node's line of its net adds (T-1228): how many rules `ssh` reach
/// it, so that a login with no key is no surprise; nothing for none.
pub fn logins_here(policy: &super::policy::Policy, node: &str) -> String {
    use super::policy_words::Dest;
    let reach = Want::Node { node, route: None };
    let reaches = |rule: &&super::policy::Rule| rule.to.iter().any(|word| Dest::parse(word).reaches(policy, reach));
    let n = policy.rules.iter().filter(|rule| rule.unread.is_empty() && !rule.ssh.is_empty()).filter(reaches).count();
    match n {
        0 => String::new(),
        n => format!("; {n} of them (ssh) let members log in here with no key"),
    }
}

/// The strict check of a rule's `ssh` that the owner sets: each word of a
/// form that this podssh reads, and one word or more; what to say of a
/// rule whose `to` names no node, where its `ssh` takes nothing, of a word
/// given twice, and of `Root`, an account that is not uid 0 (T-1281).
pub fn checked(n: usize, rule: &super::policy::Rule) -> Result<Vec<String>, String> {
    // No `ssh`, or `[]`, is a rule of reach alone.
    if rule.ssh.is_empty() {
        return Ok(Vec::new());
    }
    let mut said = Vec::new();
    for (at, word) in rule.ssh.iter().enumerate() {
        if word != "*" && word != "root" {
            check_user(word).map_err(|why| format!("rule {n}: the \"ssh\" word {why}"))?;
        }
        if rule.ssh[..at].contains(word) {
            said.push(format!("rule {n}: the \"ssh\" word {word:?} is given twice"));
        }
        if word != "root" && word.eq_ignore_ascii_case("root") {
            let why =
                "account names are case-sensitive, so it is an account of that name and not uid 0; root is the word";
            said.push(format!("rule {n}: the \"ssh\" word {word:?}: {why}"));
        }
    }
    let nodes = rule.to.iter().any(|word| {
        use super::policy_words::Dest;
        matches!(Dest::parse(word), Dest::All | Dest::Node(_) | Dest::Tag(_))
    });
    if !nodes {
        said.push(format!("rule {n}: its \"ssh\" takes nothing, as its \"to\" names no node, tag or *"));
    }
    Ok(said)
}
