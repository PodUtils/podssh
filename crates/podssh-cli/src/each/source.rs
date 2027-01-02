//! Resolve the complete inventory before opening any session.
use super::{EachArgs, Env};
use crate::mux::home::{place::Home, registry::Registry};
use std::io::Read;

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Source {
    pub file: Option<String>,
    pub all: bool,
    pub home: Option<String>,
}

pub(super) fn select(args: &mut EachArgs, env: &Env) -> Result<Option<(Home, Registry)>, String> {
    let src = &args.source;
    if src.file.is_some() && src.all {
        return Err("choose --hosts-file or --all".into());
    }
    if src.home.is_some() && !src.all {
        return Err("--home needs --all".into());
    }
    if !src.all && src.file.is_none() && args.hosts.as_deref() != Some("-") {
        return Ok(None);
    }
    // With an inventory the first positional is the command or script argument.
    if (src.all || src.file.is_some())
        && let Some(first) = args.hosts.take()
    {
        args.ssh.command.insert(0, first);
    }
    let ssh = &mut args.ssh;
    let names = if let Some(dir) = &src.home {
        if dir.is_empty() {
            return Err("--home needs a directory".into());
        }
        let allowed = crate::ssh::args::SshArgs {
            command: ssh.command.clone(),
            verbose: ssh.verbose,
            quiet: ssh.quiet,
            result_file: ssh.result_file.clone(),
            snippet: ssh.snippet.clone(),
            yes: ssh.yes,
            ..Default::default()
        };
        if *ssh != allowed {
            return Err("--home uses the connection settings of the machines".into());
        }
        ssh.config = Some("none".into());
        ssh.direct = true;
        let home = Home::open(dir.as_ref(), false).map_err(|e| e.text)?;
        let registry = Registry::load(&home).map_err(|e| e.text)?;
        if registry.machines.is_empty() {
            return Err("no hosts in the selection".into());
        }
        return Ok(Some((home, registry)));
    } else if src.all {
        crate::ssh::picker::names(ssh, env)?
    } else {
        let file = src.file.as_deref().unwrap_or("-");
        let read: Box<dyn Read> = if file == "-" {
            Box::new(std::io::stdin())
        } else {
            Box::new(std::fs::File::open(file).map_err(|e| format!("--hosts-file: {}", podssh_ws::text::said(&e)))?)
        };
        let mut data = String::new();
        const MAX: u64 = 1 << 20;
        if read.take(MAX + 1).read_to_string(&mut data).map_err(|e| podssh_ws::text::said(&e))? as u64 > MAX {
            return Err("host list exceeds 1 MiB".into());
        }
        data.lines().map(str::trim).filter(|s| !s.is_empty() && !s.starts_with('#')).map(String::from).collect()
    };
    if names.is_empty() {
        return Err("no hosts in the selection".into());
    }
    args.hosts = Some(names.join(","));
    Ok(None)
}
