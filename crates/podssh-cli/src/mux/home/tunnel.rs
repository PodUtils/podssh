//! The standing tunnels of the machines: `mux tunnel add | remove | list`.
//! A tunnel is kept in the registry before anything is done for it, so it is
//! there again after each end of the process and of the machine.

use std::time::Duration;

use podssh_ssh::local::Target;
use podssh_ssh::remote_spec::{RemoteListen, RemoteTarget};
use serde_json::{json, Map};
use tokio::time::Instant;

use super::answer::{Done, Fail, Kind, Said};
use super::client;
use super::place::Home;
use super::registry::{same, Registry, Tunnel};
use super::status::{self, TunnelStatus};
use crate::exitmap::sysexits::EX_UNAVAILABLE;
use crate::ssh::forward::parse_remote;
use crate::ssh::local_spec::{self, Listen};

/// How long `add` waits for the first result of the tunnel.
const RESULT: Duration = Duration::from_secs(4);

/// A tunnel of the command line: `R`, `L` or `D`, and its words.
pub type Asked = (&'static str, String);

fn port(port: u16) -> Option<u16> {
    (port > 0).then_some(port)
}

/// The far port and the near port of a tunnel, where it has them.
pub fn ports(kind: &str, spec: &str) -> (Option<u16>, Option<u16>) {
    let near = |listen: &Listen| match listen {
        Listen::Port { port: number, .. } => port(*number),
        Listen::Path(_) => None,
    };
    match kind {
        "R" => parse_remote(spec).map_or((None, None), |forward| {
            let far = match forward.listen {
                RemoteListen::Port { port: number, .. } => port(number),
                RemoteListen::Path(_) => None,
            };
            let near = match forward.target {
                RemoteTarget::Tcp { port: number, .. } => port(number),
                _ => None,
            };
            (far, near)
        }),
        "L" => local_spec::local(spec).map_or((None, None), |forward| {
            let far = match &forward.target {
                Target::Tcp { port: number, .. } => port(*number),
                _ => None,
            };
            (far, near(&forward.listen))
        }),
        "D" => local_spec::dynamic(spec).map_or((None, None), |forward| (None, near(&forward.listen))),
        _ => (None, None),
    }
}

fn check(kind: &str, spec: &str) -> Done<()> {
    let read = match kind {
        "R" => parse_remote(spec).map(|_| ()),
        "L" => local_spec::local(spec).map(|_| ()),
        _ => local_spec::dynamic(spec).map(|_| ()),
    };
    read.map_err(Fail::usage)?;
    // A port that the far server chooses is another one after each break.
    if kind == "R" && matches!(parse_remote(spec), Ok(f) if matches!(f.listen, RemoteListen::Port { port: 0, .. })) {
        return Err(Fail::usage("a standing tunnel needs a port of its own, not 0"));
    }
    Ok(())
}

/// The port or the place where a tunnel listens: two of one machine that
/// share it cannot both be up.
fn listens(kind: &str, spec: &str) -> String {
    match kind {
        "R" => parse_remote(spec).map_or_else(|_| spec.to_string(), |f| format!("far {:?}", f.listen)),
        "L" => local_spec::local(spec).map_or_else(|_| spec.to_string(), |f| format!("near {:?}", f.listen)),
        _ => local_spec::dynamic(spec).map_or_else(|_| spec.to_string(), |f| format!("near {:?}", f.listen)),
    }
}

/// Whether two tunnels listen at one place of one machine.
pub(super) fn same_place(a: &Tunnel, b: &Tunnel) -> bool {
    same(&a.machine, &b.machine) && listens(&a.kind, &a.spec) == listens(&b.kind, &b.spec)
}

/// Whether the words of `remove` name this tunnel: all of them, or the port
/// where it listens.
fn named(tunnel: &Tunnel, kind: &str, spec: &str) -> bool {
    let (far, near) = ports(kind, &tunnel.spec);
    let listens = if kind == "R" { far } else { near };
    tunnel.kind == kind && (tunnel.spec == spec || (listens.is_some() && spec.parse().ok() == listens))
}

/// Put a tunnel into the registry; the name of its machine. The same again is
/// no fault.
pub(super) fn install(registry: &mut Registry, name: &str, kind: &str, spec: &str) -> Done<String> {
    check(kind, spec)?;
    if kind != "R" {
        crate::pipe::listen::allowed().map_err(|refusal| Fail::config(refusal.message))?;
    }
    let at = registry.at(name)?;
    let machine = registry.machines[at].name.clone();
    if registry.tunnels.iter().any(|t| same(&t.machine, &machine) && t.kind == kind && t.spec == spec) {
        return Ok(machine);
    }
    // The near ports are of this host, so of each machine here; the far
    // ones of one machine alone.
    let place = listens(kind, spec);
    let near = kind != "R";
    let other = registry.tunnels.iter().find(|t| {
        (near || same(&t.machine, &machine)) && (t.kind != "R") == near && listens(&t.kind, &t.spec) == place
    });
    if let Some(other) = other {
        let text = format!("-{} {} of {} listens there already", other.kind, other.spec, other.machine);
        return Err(Fail { code: "port_held", ..Fail::config(text) });
    }
    let new = Tunnel { machine: machine.clone(), kind: kind.into(), spec: spec.into(), other: Map::new() };
    registry.tunnels.push(new);
    Ok(machine)
}

pub async fn add(home: &Home, name: &str, (kind, spec): &Asked, said: &mut Said<'_>) -> Done<i32> {
    let machine = Registry::change(home, |registry| {
        let at = registry.at(name)?;
        Fail::in_time(registry.machines[at].settings.valid_until)?;
        if let Some(why) = registry.machines[at].locked() {
            return Err(Fail::locked(&why));
        }
        install(registry, name, kind, spec)
    })?;
    let applied = client::tell(home, &Registry::load(home)?).await?;
    let row = if applied { first_result(home, &machine, kind, spec).await } else { None };
    let state = row.as_ref().map(|r| r.state.clone());
    let line = match &row {
        Some(row) if row.up => format!("{machine}: -{kind} {spec} is up"),
        Some(row) => {
            let why = row.last_error.clone().unwrap_or_else(|| "no result yet".into());
            format!("{machine}: -{kind} {spec} is kept and not up yet: {why}")
        }
        None => format!("{machine}: -{kind} {spec} is kept; it starts with podssh mux start"),
    };
    Ok(said.done(json!({"applied": applied, "state": state, "tunnel": row}), &line))
}

/// The tunnel as soon as it is up or refused, or as it is after a while.
async fn first_result(home: &Home, name: &str, kind: &str, spec: &str) -> Option<TunnelStatus> {
    let until = Instant::now() + RESULT;
    loop {
        let registry = Registry::load(home).ok()?;
        let (_, rows) = status::tunnels(home, &registry, Some(name)).await;
        let row = rows.into_iter().find(|r| r.kind == kind && r.spec == spec)?;
        if row.state != "waiting" || Instant::now() > until {
            return Some(row);
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

pub async fn remove(home: &Home, name: &str, (kind, spec): &Asked, said: &mut Said<'_>) -> Done<i32> {
    let (machine, gone) = Registry::change(home, |registry| {
        let at = registry.at(name)?;
        let machine = registry.machines[at].name.clone();
        let fits = |t: &Tunnel| same(&t.machine, &machine) && named(t, kind, spec);
        let gone = registry.tunnels.iter().find(|t| fits(t)).cloned();
        let gone = gone.ok_or_else(|| Fail::usage(format!("{machine} has no tunnel -{kind} {spec}")))?;
        registry.tunnels.retain(|t| !fits(t));
        Ok((machine, gone))
    })?;
    // The answer of the process comes once the port is free.
    let applied = client::tell(home, &Registry::load(home)?).await?;
    Ok(said.done(json!({"applied": applied}), &format!("{machine}: -{kind} {} is removed", gone.spec)))
}

pub async fn list(home: &Home, name: Option<&str>, said: &mut Said<'_>) -> Done<i32> {
    let registry = Registry::load(home)?;
    let only = match name {
        Some(name) => Some(registry.find(name).ok_or_else(|| Fail::no_machine(name))?.name.clone()),
        None => None,
    };
    let (running, rows) = status::tunnels(home, &registry, only.as_deref()).await;
    let lines: Vec<String> = rows
        .iter()
        .map(|r| {
            let why = r.last_error.as_ref().filter(|_| !r.up).map_or_else(String::new, |e| format!("\t{e}"));
            format!("{}\t-{} {}\t{}{why}", r.machine, r.kind, r.spec, r.state)
        })
        .collect();
    let code = said.done(json!({"running": running, "tunnels": rows}), &lines.join("\n"));
    if !said.json && !running {
        said.note("nothing runs in this home; podssh mux start --all starts it");
    }
    Ok(if running { code } else { EX_UNAVAILABLE })
}

/// The one tunnel of the flags `-R`, `-L` and `-D`.
pub fn asked(ssh: &crate::ssh::args::SshArgs) -> Done<Asked> {
    let all = [("R", &ssh.remote_forwards), ("L", &ssh.local_forwards), ("D", &ssh.dynamic_forwards)];
    let mut all = all.into_iter().flat_map(|(kind, specs)| specs.iter().map(move |spec| (kind, spec.clone())));
    match (all.next(), all.next()) {
        (Some(one), None) => Ok(one),
        _ => Err(Fail { kind: Kind::Usage, ..Fail::usage("give one tunnel: -R SPEC, -L SPEC or -D SPEC") }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tunnel_has_its_ports_and_a_name() {
        for (kind, spec, far, near) in [
            ("R", "8022:localhost:22", Some(8022), Some(22)),
            ("R", "127.0.0.1:8022:127.0.0.1:2222", Some(8022), Some(2222)),
            ("L", "8080:db:5432", Some(5432), Some(8080)),
            ("D", "1080", None, Some(1080)),
            ("X", "1080", None, None),
        ] {
            assert_eq!(ports(kind, spec), (far, near), "-{kind} {spec}");
        }
        let tunnel = |kind: &str, spec: &str| Tunnel {
            machine: "a".into(),
            kind: kind.into(),
            spec: spec.into(),
            other: Map::new(),
        };
        let r = tunnel("R", "8022:localhost:22");
        for (kind, spec, is) in
            [("R", "8022:localhost:22", true), ("R", "8022", true), ("R", "22", false), ("L", "8022", false)]
        {
            assert_eq!(named(&r, kind, spec), is, "-{kind} {spec}");
        }
        assert!(check("R", "0:localhost:22").is_err());
        assert!(check("L", "nonsense:x").is_err());
    }
}
