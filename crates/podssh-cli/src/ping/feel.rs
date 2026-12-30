//! The measures of what a user feels (T-660), as `podssh ping` is asked for
//! them: `--under-load` and `--connect-runs N`, checked before anything
//! connects, and the first hop of each connection that they open.

use std::sync::Arc;

use podssh_ssh::Log;

use super::{cold, keys, PingArgs};
use crate::ssh::iroh::Lane;
use crate::ssh::resolve::Resolved;
use crate::ssh::transport::{NotReached, Reached};

/// What a run measures beside, or in place of, the plain measures.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Plan {
    pub under_load: bool,
    pub connect_runs: Option<usize>,
    /// `--load-apart`: the download on a second SSH connection (T-666).
    pub load_apart: bool,
}

impl Plan {
    /// The plan of `args`, or why it is refused before anything connects (64).
    pub fn read(args: &PingArgs) -> Result<Plan, String> {
        let connect_runs = match args.connect_runs.as_deref() {
            None => None,
            Some(text) => match text.parse::<usize>() {
                Ok(n) if (1..=cold::MAX_RUNS).contains(&n) => Some(n),
                _ => return Err(format!("--connect-runs {text}: from 1 to {}", cold::MAX_RUNS)),
            },
        };
        let flag = if args.under_load { Some("--under-load") } else { connect_runs.map(|_| "--connect-runs") };
        if let (Some(flag), None) = (flag, &args.ssh.destination) {
            return Err(format!("{flag} measures through a host: name one, as for the echo and the throughput"));
        }
        if args.load_apart && !args.under_load {
            return Err("--load-apart puts the download of --under-load on a second connection: give both".into());
        }
        // The plain measures beside the download would pass the relay's
        // 64 MiB for one session, and their figures would be of another run.
        if args.under_load {
            for (given, other) in [(&args.size, "--size"), (&args.count, "--count")] {
                if given.is_some() {
                    let (n, gap) = (keys::KEYS, keys::GAP.as_millis());
                    return Err(format!(
                        "{other} is for the plain echo and throughput, which --under-load replaces: {n} keys {gap} ms \
                         apart, idle and beside a download"
                    ));
                }
            }
        }
        Ok(Plan { under_load: args.under_load, connect_runs, load_apart: args.load_apart })
    }

    /// The lane of the run's first connection to a node: a terminal's when
    /// the download goes on a connection of its own beside it, so that its
    /// keys go first on an iroh connection that both share (T-666); else a
    /// copy's, as `podssh cp` reaches a node.
    pub fn lane(&self) -> Lane {
        if self.load_apart {
            Lane::Interactive
        } else {
            Lane::Bulk
        }
    }
}

/// The first hop of a connection to the destination: a node over the roads
/// that `podssh ssh` races to it, or over its carrier, as `podssh cp`
/// reaches one; any other as `ssh` reaches it.
pub async fn reach(resolved: &Resolved, log: &Arc<Log>) -> Result<Reached, NotReached> {
    crate::ssh::node_roads::reach_any(resolved, log).await
}

/// [`reach`], with a node's streams in `lane` on an iroh connection that
/// the run's connections share (T-666).
pub async fn reach_as(resolved: &Resolved, lane: Lane, log: &Arc<Log>) -> Result<Reached, NotReached> {
    crate::ssh::node_roads::reach_any_in(resolved, lane, log).await
}

/// The SSH options for the road that `reached` opened: its window cap from
/// `crate::ssh::window`, as `podssh ssh`, `cp`, `pipe` and `each` set it, so
/// `ping` measures each road with that road's own cap instead of the 512 KiB
/// default (T-670).
pub fn options(resolved: &Resolved, reached: &Reached) -> podssh_ssh::Options {
    crate::ssh::window::on(&resolved.options, crate::ssh::window::road(&resolved.transport, reached))
}

#[cfg(test)]
mod tests {
    use podssh_ssh::pace::Road;
    use podssh_ssh::RelayStatus;

    use super::*;
    use crate::ssh::args::SshArgs;
    use crate::ssh::resolve::{self, Env};

    fn args(destination: Option<&str>, flags: &[(&str, &str)]) -> PingArgs {
        let ssh = SshArgs { destination: destination.map(String::from), ..SshArgs::default() };
        let mut args = PingArgs { ssh, ..PingArgs::default() };
        for (flag, value) in flags {
            match *flag {
                "--under-load" => args.under_load = true,
                "--connect-runs" => args.connect_runs = Some(value.to_string()),
                "--count" => args.count = Some(value.to_string()),
                "--size" => args.size = Some(value.to_string()),
                "--load-apart" => args.load_apart = true,
                other => panic!("{other}"),
            }
        }
        args
    }

    #[test]
    fn the_runs_are_counted_from_1_to_20() {
        for bad in ["0", "21", "five", "-1", ""] {
            let why = Plan::read(&args(Some("host"), &[("--connect-runs", bad)])).unwrap_err();
            assert!(why.contains("from 1 to 20"), "{bad:?}: {why}");
        }
        let plan = Plan::read(&args(Some("host"), &[("--connect-runs", "5")])).unwrap();
        assert_eq!(plan, Plan { under_load: false, connect_runs: Some(5), load_apart: false });
        assert_eq!(Plan::read(&args(None, &[])), Ok(Plan::default()));
    }

    #[test]
    fn each_measure_of_feel_needs_a_host() {
        for flags in [&[("--under-load", "")][..], &[("--connect-runs", "3")][..]] {
            let why = Plan::read(&args(None, flags)).unwrap_err();
            assert!(why.contains("measures through a host"), "{flags:?}: {why}");
        }
    }

    #[test]
    fn under_load_refuses_the_flags_of_the_plain_measures() {
        for (flag, value) in [("--count", "5"), ("--size", "1M")] {
            let why = Plan::read(&args(Some("host"), &[("--under-load", ""), (flag, value)])).unwrap_err();
            assert!(why.starts_with(&format!("{flag} is for the plain echo and throughput")), "{why}");
            assert!(why.contains("40 keys 150 ms apart"), "{why}");
        }
        let plan = Plan::read(&args(Some("host"), &[("--under-load", ""), ("--connect-runs", "2")])).unwrap();
        assert_eq!(plan, Plan { under_load: true, connect_runs: Some(2), load_apart: false });
    }

    /// `--load-apart` moves the download of `--under-load`, and has no
    /// meaning alone; with it, the keys' connection takes a terminal's lane.
    #[test]
    fn load_apart_needs_under_load_and_gives_the_keys_a_terminal_s_lane() {
        let why = Plan::read(&args(Some("host"), &[("--load-apart", "")])).unwrap_err();
        assert!(why.starts_with("--load-apart puts the download of --under-load"), "{why}");
        let plan = Plan::read(&args(Some("node://lab"), &[("--under-load", ""), ("--load-apart", "")])).unwrap();
        assert_eq!(plan, Plan { under_load: true, connect_runs: None, load_apart: true });
        assert_eq!(plan.lane(), Lane::Interactive);
        let one = Plan::read(&args(Some("node://lab"), &[("--under-load", "")])).unwrap();
        assert_eq!(one.lane(), Lane::Bulk, "one connection reaches a node as a copy does");
    }

    #[test]
    fn options_give_each_road_its_window_cap() {
        let env = Env { user: Some("user".into()), ..Default::default() };
        let cases = [
            ("direct", "example.org", true, false, false, Road::Direct),
            ("role", "example.org", false, false, true, Road::Role),
            ("relay", "example.org", false, true, false, Road::Relay),
            ("relay-direct-fallback", "example.org", false, false, false, Road::Direct),
            ("node", "node://lab", false, false, true, Road::Pair),
            ("cloudflare", "cf://box.example", false, false, true, Road::Other),
        ];
        for (name, dest, direct, has_relay, has_layer, want) in cases {
            let ssh = SshArgs { destination: Some(dest.into()), direct, ..SshArgs::default() };
            let resolved = resolve::resolve(&ssh, &env).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!(resolved.options.window_cap, Road::Other.cap(), "{name}: unresolved default is 512 KiB");
            let (stream, _peer) = tokio::io::duplex(64);
            let (_tx, rx) = tokio::sync::oneshot::channel();
            let reached = Reached {
                stream: Box::new(stream),
                relay: has_relay.then(RelayStatus::default),
                direct_proxy: None,
                direct: false,
                layer: has_layer.then(|| rx.into()),
            };
            assert_eq!(options(&resolved, &reached).window_cap, want.cap(), "{name}: {want:?}");
        }
    }
}
