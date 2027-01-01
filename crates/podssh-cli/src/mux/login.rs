//! A file client or command can speak SSH to a registered machine just as
//! stock ssh does through mux connect. Selection ends before any request.
//! Once selected, a broken local stream must never redial the name as DNS.

use podssh_ssh::{Agent, Options, StrictHostKeyChecking};

use super::home::{client, place::Home, registry::Registry};
use crate::relay_settings::Refusal;
use crate::ssh::args::SshArgs;
use crate::ssh::resolve::{self, Env, Resolved, Transport};
use crate::ssh::transport::{NotReached, Reached};

#[derive(Debug, Clone)]
pub(crate) struct Login {
    home: Home,
    machine: super::home::registry::Machine,
}

pub(crate) fn resolve(args: &SshArgs, env: &Env, bulk: bool) -> Result<Resolved, Refusal> {
    let mut plan = resolve::resolve_or_refuse(args, env)?;
    let Some(dir) = super::MuxArgs::default().home() else { return Ok(plan) };
    let Some(host) = args.destination.as_deref() else { return Ok(plan) };
    let mut given = args.clone();
    given.no_tty = false;
    given.stdin_null = false;
    given.destination = None;
    given.command.clear();
    given.verbose = 0;
    given.quiet = 0;
    if given != SshArgs::default() || super::home::registry::check_name(host).is_err() {
        return Ok(plan);
    }
    let refuse = |e: super::home::answer::Fail| Refusal { code: e.exit, message: e.text };
    if !dir.try_exists().map_err(|e| Refusal::config(e.to_string()))? {
        return Ok(plan);
    }
    let home = Home::open(&dir, false).map_err(refuse)?;
    let registry = Registry::load(&home).map_err(refuse)?;
    let Some(machine) = registry.find(host) else { return Ok(plan) };
    if let Some(why) = machine.locked() {
        return Err(Refusal::config(why));
    }
    if bulk {
        // Use the same pinned route, leaving the warm link free for commands.
        let mut own = super::home::machines::way(&machine.args, machine).map_err(Refusal::config)?;
        own.options.log_level = plan.options.log_level;
        return Ok(own);
    }
    let old = &plan.options;
    let mut opts = Options::new(old.destination.clone(), old.user.clone());
    opts.destination.host = host.to_owned();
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
    plan.warm = Some(Login { home, machine: machine.clone() });
    Ok(plan)
}

impl Login {
    pub(crate) fn own(&self) -> Result<Resolved, String> {
        if let Some(why) = self.machine.locked() {
            return Err(why);
        }
        super::home::machines::way(&self.machine.args, &self.machine)
    }

    pub(crate) async fn reach(&self, bound: std::time::Duration) -> Result<Reached, NotReached> {
        let fail = |e: super::home::answer::Fail| NotReached { lines: vec![e.text], code: e.exit };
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
