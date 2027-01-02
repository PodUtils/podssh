//! A file client or command can speak SSH to a registered machine just as
//! stock ssh does through mux connect. Selection ends before any request.
//! Once selected, a broken local stream must never redial the name as DNS.

use podssh_ssh::{Agent, Options, StrictHostKeyChecking};

use std::io::Write;

use super::home::answer::{Done, Fail};
use super::home::{client, place::Home, registry::Machine, registry::Registry};
use crate::relay_settings::Refusal;
use crate::ssh::args::SshArgs;
use crate::ssh::consent;
use crate::ssh::resolve::{self, Env, Resolved, Transport};
use crate::ssh::transport::{NotReached, Reached};

#[derive(Debug, Clone)]
pub(crate) struct Login {
    home: Home,
    machine: Machine,
}

/// The plan of `verb` for the host of `args`, over the connection that a mux
/// holds to the machine of that name, where there is one; `bulk` goes its way
/// on a connection of its own. Else as [`consent::resolve`].
pub(crate) fn resolve(
    verb: &str,
    args: &SshArgs,
    env: &Env,
    bulk: bool,
    err: &mut dyn Write,
) -> Result<Resolved, Refusal> {
    match selected(args)? {
        Some((home, machine)) => to(home, machine, args, env, bulk),
        None => consent::resolve(verb, args, env, err),
    }
}

/// The machine of the user's home that `args` names, with nothing else said of
/// the connection.
fn selected(args: &SshArgs) -> Result<Option<(Home, Machine)>, Refusal> {
    let Some(dir) = super::MuxArgs::default().home() else { return Ok(None) };
    let Some(host) = implicit_name(args) else { return Ok(None) };
    if !dir.try_exists().map_err(|e| Refusal::config(podssh_ws::text::said(&e)))? {
        return Ok(None);
    }
    let mut home = Home::open(&dir, false).map_err(refuse)?;
    let registry = Registry::load(&home).map_err(refuse)?;
    let Some(machine) = registry.find(host).cloned() else { return Ok(None) };
    takes_work(&machine).map_err(refuse)?;
    // Another machine by this name is not the one that was chosen.
    home.revision = Some(machine.revision);
    Ok(Some((home, machine)))
}

fn implicit_name(args: &SshArgs) -> Option<&str> {
    let host = args.destination.as_deref()?;
    if host.contains('@') || host.contains("://") || crate::each::names_port(host) {
        return None;
    }
    let mut given = args.clone();
    given.no_tty = false;
    given.stdin_null = false;
    given.destination = None;
    given.command.clear();
    given.verbose = 0;
    given.quiet = 0;
    if given != SshArgs::default() || super::home::registry::check_name(host).is_err() {
        return None;
    }
    Some(host)
}

fn refuse(e: Fail) -> Refusal {
    Refusal { code: e.exit, message: e.text }
}

/// Whether new work goes to `machine`, by its lock file and its time.
fn takes_work(machine: &Machine) -> Done<()> {
    Fail::in_time(machine.settings.valid_until)?;
    machine.locked().map_or(Ok(()), |why| Err(Fail::locked(&why)))
}

fn to(home: Home, machine: Machine, args: &SshArgs, env: &Env, bulk: bool) -> Result<Resolved, Refusal> {
    // The home says how the machine is reached, so a `Host` block of that name
    // does not count, nor the program that it would start.
    let args = SshArgs { config: Some("none".into()), ..args.clone() };
    let mut plan = resolve::resolve_or_refuse(&args, env)?;
    if bulk {
        // Use the same pinned route, leaving the warm link free for commands.
        let mut own = Login { home, machine }.own().map_err(refuse)?;
        own.options.log_level = plan.options.log_level;
        return Ok(own);
    }
    let old = &plan.options;
    let mut opts = Options::new(old.destination.clone(), old.user.clone());
    opts.destination.host.clone_from(&machine.name);
    opts.destination.tls = false;
    opts.host_key_alias = Some(super::local_key::ALIAS.into());
    opts.user_known_hosts = vec![super::local_key::known_hosts(&home.file("run"))];
    opts.strict_host_key_checking = StrictHostKeyChecking::Yes;
    opts.methods.clear();
    opts.agent = Agent::Off;
    opts.set_batch_mode();
    opts.request = old.request.clone();
    opts.request_tty = old.request_tty;
    opts.stdin_null = old.stdin_null;
    opts.log_level = old.log_level;
    opts.connect_timeout = old.connect_timeout;
    plan.options = opts;
    plan.transport = Transport::Direct;
    plan.warm = Some(Login { home, machine });
    Ok(plan)
}

impl Login {
    fn current(&self) -> Done<Machine> {
        let registry = Registry::load(&self.home)?;
        let name = &self.machine.name;
        let current = registry
            .machines
            .into_iter()
            .find(|m| m.name == *name && m.revision == self.machine.revision)
            .ok_or_else(|| Fail::not_running("the machine was removed or replaced"))?;
        for mark in [self.home.stopped(), self.home.off(name)] {
            if mark.try_exists().map_err(|e| Fail::config(podssh_ws::text::said(&e)))? {
                return Err(Fail::not_running("the machine was stopped"));
            }
        }
        takes_work(&current)?;
        Ok(current)
    }

    pub(crate) fn check_route(&self) -> Done<()> {
        let machine = self.current()?;
        if machine.args != self.machine.args || machine.host_key != self.machine.host_key {
            return Err(Fail::not_running("the route of the machine changed"));
        }
        Ok(())
    }

    pub(crate) fn own(&self) -> Done<Resolved> {
        let machine = self.current()?;
        let mut plan = super::home::machines::way(&machine.args, &machine).map_err(Fail::config)?;
        plan.bulk_login = Some(Box::new(Login { home: self.home.clone(), machine }));
        Ok(plan)
    }

    pub(crate) async fn reach(&self, bound: std::time::Duration) -> Result<Reached, NotReached> {
        let fail = |e: Fail| NotReached { lines: vec![e.text], code: e.exit };
        let open = async {
            let talk = client::reach(&self.home, &self.machine.name, bound).await.map_err(fail)?;
            let taken = client::taken(talk.stream, &self.machine.name, Some(bound), bound).await.map_err(fail)?;
            let talk = taken.ok_or_else(|| NotReached { lines: vec!["mux closed before login".into()], code: 75 })?;
            Ok(Reached { stream: Box::new(talk.stream), relay: None, direct_proxy: None, direct: true, layer: None })
        };
        tokio::time::timeout(bound, open)
            .await
            .map_err(|_| NotReached { lines: vec!["mux login timed out".into()], code: 75 })?
    }
}

/// A missing exit-status after submission leaves the command's outcome unknown.
pub(crate) fn missing_status(resolved: &Resolved) -> bool {
    if resolved.warm.is_none() {
        return false;
    }
    let facts = podssh_ssh::outcome::record().facts;
    matches!(facts.end, Some("no-status" | "lost")) && facts.status.is_none() && facts.signal.is_none()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bulk_login_checks_the_current_machine() {
        let dir = std::env::temp_dir().join(format!("podssh-bulk-{:016x}", rand::random::<u64>()));
        let home = Home::open(&dir, true).unwrap();
        let machine: Machine = serde_json::from_value(serde_json::json!({
            "name": "a", "args": [], "host_key": ""
        }))
        .unwrap();
        let login = Login { home, machine };
        Registry::change(&login.home, |r| {
            r.install(login.machine.clone(), false)?;
            Ok(())
        })
        .unwrap();
        super::super::home::place::mark(&login.home.stopped()).unwrap();
        assert!(login.own().unwrap_err().text.contains("stopped"));
        std::fs::remove_file(login.home.stopped()).unwrap();
        Registry::change(&login.home, |r| {
            r.machines[0].revision += 1;
            Ok(())
        })
        .unwrap();
        assert!(login.own().unwrap_err().text.contains("replaced"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn explicit_destinations_keep_their_login() {
        for (word, implicit) in [("a", true), ("u@a", false), ("a:1234", false), ("ssh://a", false)] {
            let args = SshArgs { destination: Some(word.into()), ..Default::default() };
            assert_eq!(implicit_name(&args).is_some(), implicit, "{word}");
        }
    }
}
