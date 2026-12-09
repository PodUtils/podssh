//! `podssh ssh --persist` (T-178): against a standard sshd, where only this
//! end runs podssh and the resumable layer cannot help, a lost link does not
//! end the work. The shell runs in tmux on the server; after a loss podssh
//! connects again and attaches the same tmux session, which kept running.
//! tmux is probed, never assumed: with none, podssh refuses rather than
//! start a shell that looks like the old one and lost its state. With `-N`
//! (T-042) no tmux runs: each new connection asks for the forwards again.

use std::sync::Arc;
use std::time::{Duration, Instant};

use podssh_ssh::io::{Input, QUEUE};
use podssh_ssh::options::Again;
use podssh_ssh::persist::{self, Attempt};
use podssh_ssh::{Log, Options, Request, RequestTty, EXIT_FAILURE};

use super::args::SshArgs;
use super::resolve::{Resolved, Transport};
use super::transport;
use crate::relay_settings::Refusal;

/// The tmux session when `--persist-name` names none.
pub const DEFAULT_NAME: &str = "podssh";
/// New connections after one loss, at most ...
pub const ATTEMPTS: u32 = 10;
/// ... within this time from the loss.
pub const WITHIN: Duration = Duration::from_secs(300);
/// A connection that lasted this long starts a new round of attempts after
/// its loss; one that fell sooner counts in the round of the loss before
/// it, so that a link that falls again and again gives up (T-042).
pub const STEADY: Duration = Duration::from_secs(30);
/// After a loss, a forward of `-R` that the server refuses is asked again
/// for this long: it may hold the port for the lost connection (T-042).
pub const FORWARDS_AGAIN: Duration = Duration::from_secs(120);
/// The longest name that `--persist-name` takes.
const NAME_MAX: usize = 32;

/// What `--persist` keeps through a lost link.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kept {
    /// The shell, in the tmux session of this name (T-178).
    Tmux(String),
    /// The forwards of `-N` (T-042).
    Forwards,
}

/// Check `--persist` against the rest of the command line, before anything
/// connects, and set its session: `tmux new-session -A -s NAME` with a pty,
/// as `-tt` asks for one; with `-N`, none.
pub fn check(args: &SshArgs, resolved: &mut Resolved) -> Result<(), Refusal> {
    if args.persist_forever && !args.persist {
        return Err("--persist-forever lifts the limit of --persist; give --persist too".into());
    }
    resolved.persist_forever = args.persist_forever;
    // Each connection again would be judged, and a mismatch on one would
    // read as a lost link (T-838).
    if args.persist && args.policy.is_some() {
        return Err(crate::refuse::apart("--policy", "--persist").into());
    }
    let name = match (args.persist, args.persist_name.as_deref()) {
        (false, None) => return keep_by_default(args, resolved),
        (false, Some(_)) => return Err("--persist-name names the tmux session of --persist; give --persist too".into()),
        (true, name) => name.unwrap_or(DEFAULT_NAME),
    };
    if args.no_persist {
        return Err(crate::refuse::apart("--no-persist", "--persist").into());
    }
    if matches!(resolved.transport, Transport::Node { .. } | Transport::Iroh { .. } | Transport::Derp { .. }) {
        return Err(
            "--persist is for a standard sshd; a node://, iroh: or derp: session survives a lost link on its own layer"
                .into(),
        );
    }
    if resolved.options.request == Request::Nothing {
        return keep_forwards(args, resolved);
    }
    let fits = !name.is_empty()
        && name.len() <= NAME_MAX
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
    if !fits {
        return Err(format!("--persist-name {name}: letters, digits, _ and -, {NAME_MAX} at most").into());
    }
    let with = if args.stdio_forward.is_some() {
        Some("-W")
    } else if args.subsystem {
        Some("-s")
    } else if !args.command.is_empty() {
        Some("a remote command")
    } else if resolved.options.request != Request::Shell {
        Some("RemoteCommand or SessionType")
    } else if resolved.options.request_tty == RequestTty::No {
        Some("-T or RequestTTY=no")
    } else {
        None
    };
    if let Some(with) = with {
        return Err(format!(
            "--persist runs tmux in the shell's place, with a pseudo-terminal; it cannot be combined with {with}"
        )
        .into());
    }
    resolved.options.request = Request::Exec(persist::command(name));
    resolved.options.request_tty = RequestTty::Force;
    resolved.persist = Some(Kept::Tmux(name.to_string()));
    Ok(())
}

/// Whether `-N` with a forward keeps its listeners through a loss with no flag (T-1167). A shell and
/// a command do not (a shell that came back as a new one would look like the old one), nor `-f`
/// (the detached run has its own `--restart`), a shared connection, `--upgrade` or `--attach`,
/// nor a road whose layer carries the session (node://, iroh:, derp:). `--no-persist` turns it off.
#[allow(clippy::too_many_arguments)]
pub fn by_default(
    no_persist: bool,
    nothing_requested: bool,
    has_forward: bool,
    detached: bool,
    shared: bool,
    other_mode: bool,
    own_layer: bool,
) -> bool {
    !no_persist && nothing_requested && has_forward && !detached && !shared && !other_mode && !own_layer
}

fn keep_by_default(args: &SshArgs, resolved: &mut Resolved) -> Result<(), Refusal> {
    let on = by_default(
        args.no_persist,
        resolved.options.request == Request::Nothing,
        !resolved.options.remote_forwards.is_empty() || !resolved.local.is_empty(),
        resolved.detach,
        resolved.control.path.is_some() || resolved.control.command.is_some(),
        args.upgrade || args.attach.is_some() || args.policy.is_some() || args.persist_name.is_some(),
        matches!(resolved.transport, Transport::Node { .. } | Transport::Iroh { .. } | Transport::Derp { .. }),
    );
    if on {
        resolved.persist = Some(Kept::Forwards);
        // No limit after a loss; a first connection that fails is still final, so that a wrong
        // host or key is an error and not a wait.
        resolved.persist_default = true;
    }
    Ok(())
}

/// `--persist` with `-N` (T-042): no tmux, and the forwards come back after
/// a loss; with none, nothing would.
fn keep_forwards(args: &SshArgs, resolved: &mut Resolved) -> Result<(), Refusal> {
    if args.persist_name.is_some() {
        return Err("--persist-name names the tmux session of --persist, and -N runs none".into());
    }
    if resolved.options.remote_forwards.is_empty() && resolved.local.is_empty() {
        return Err("--persist with -N keeps its forwards through a lost link; give -R, -L or -D".into());
    }
    resolved.persist = Some(Kept::Forwards);
    Ok(())
}

/// Run the session of `--persist` until it ends: its exit code.
pub async fn run(resolved: &Resolved, kept: &Kept, log: Arc<Log>) -> i32 {
    // Each forward is `bound` before the first link (named by the caller,
    // `result::name_forwards`), and each change of its state is a line from
    // now on (T-840).
    podssh_ssh::tally::announce(Some(log.clone()));
    let code = keep(resolved, kept, &log).await;
    podssh_ssh::tally::announce(None);
    // What each forward carried over the connections (T-041), and where it
    // stands (T-840), with -v.
    for line in podssh_ssh::tally::lines() {
        log.verbose(&line);
    }
    code
}

async fn keep(resolved: &Resolved, kept: &Kept, log: &Arc<Log>) -> i32 {
    let mut opts = resolved.options.clone();
    // A key that a passphrase opened, and a password that the server took,
    // log in again with no prompt (T-136).
    opts.remembered.get_or_insert_with(Default::default);
    let mut input = Input::new(opts.stdin_null);
    // Ctrl-C is podssh's own from the first wait on; before it, the first
    // login's prompts handle it as without --persist.
    let mut interrupt: Option<Interrupt> = None;
    let mut attached = false;
    // Since the last loss: when it came, and the connections tried since.
    let mut round = (Instant::now(), 0u32);
    loop {
        let began = Instant::now();
        // The routing table as this connection began: a change by the time it is lost cuts the wait.
        let route = super::route_watch::Watch::start().await;
        let attempt = tokio::select! {
            attempt = one(resolved, &opts, kept, !attached, &mut input, log) => attempt,
            _ = Interrupt::next(&mut interrupt) => return interrupted(log, "interrupted"),
        };
        let why = match attempt {
            Attempt::Ended(code) => return code,
            // `one` said each of them.
            Attempt::Failed | Attempt::NoTmux(_) => return EXIT_FAILURE,
            Attempt::Lost { attached: true, why } => {
                attached = true;
                if began.elapsed() >= STEADY {
                    round = (Instant::now(), 0);
                }
                why
            }
            Attempt::Lost { attached: false, why } => why,
        };
        let (since, tries) = &mut round;
        let spent = since.elapsed();
        let Some(wait) = next_wait(resolved.persist_forever || resolved.persist_default, *tries, spent) else {
            log.error(&format!("{why}; gave up after {tries} new connections in {} s", spent.as_secs()));
            return EXIT_FAILURE;
        };
        *tries = tries.saturating_add(1);
        if let Some(of) = attempt_words(resolved.persist_forever || resolved.persist_default, *tries) {
            log.info(&format!(
                "{why}; connecting again in {:.1} s (attempt {tries}{of}; Ctrl-C stops)",
                wait.as_secs_f64()
            ));
        }
        // Ctrl-C is podssh's own from here on, before the line of the wait
        // that a person, or a test, acts on (T-866).
        interrupt.get_or_insert_with(Interrupt::new);
        // Each forward waits for the link, said after the hop that broke
        // (T-840); a run that gives up says no wait.
        podssh_ssh::tally::waiting(&why);
        // The input belongs to the session from the first attach on: a
        // prompt that read the terminal would race the task that reads it.
        // No person waits at forwards (T-042): the program of SSH_ASKPASS
        // alone may ask there, with SSH_ASKPASS_REQUIRE=force. Before the
        // first login (`--persist-forever`) its prompts may still come.
        if attached && (matches!(kept, Kept::Tmux(_)) || !podssh_ssh::prompt::askpass_only()) {
            opts.set_batch_mode();
        }
        if *kept == Kept::Forwards {
            opts.forwards_again = Some(Again { within: FORWARDS_AGAIN, wait: podssh_relay::open::backoff });
        }
        tokio::select! {
            cut = super::route_watch::pause(wait, route.changed()) => {
                if cut {
                    log.info("the host's route changed; connecting again at once");
                }
            }
            _ = Interrupt::next(&mut interrupt) => return interrupted(log, "interrupted while connecting again"),
            _ = input.queue() => {}
        }
        let dropped = input.take_dropped();
        if dropped > 0 {
            log.info(&format!("{dropped} bytes typed meanwhile did not fit the queue of {} KiB", QUEUE / 1024));
        }
    }
}

/// Ctrl-C ended the run (T-866): its line, and the end `interrupted` with
/// no failure of a try before it, as Ctrl-C is the cause; 130, as a run of
/// `-N` without `--persist` exits.
fn interrupted(log: &Log, line: &str) -> i32 {
    log.error(line);
    podssh_ssh::outcome::fresh();
    podssh_ssh::outcome::ended(&podssh_ssh::io::End::Interrupted);
    podssh_ssh::terminal::interrupt::INTERRUPTED
}

/// The wait before attempt `tries + 1`, `spent` after the loss; `None`:
/// give up. With `forever`, never: the relay's backoff, 30 s at most, as a
/// node retries its relay (T-391); a server that only this tunnel reaches
/// is otherwise locked out after an outage of 5 minutes.
pub fn next_wait(forever: bool, tries: u32, spent: Duration) -> Option<Duration> {
    let next = tries.saturating_add(1);
    if forever {
        return Some(podssh_relay::open::backoff(next));
    }
    if tries >= ATTEMPTS || spent >= WITHIN {
        return None;
    }
    Some(podssh_relay::open::backoff(next).min(WITHIN - spent))
}

/// The words after the number of an attempt, or `None` for an attempt that
/// is not said: with no limit, each of the first 10 and then one in 10, so
/// that a long outage does not fill the log.
pub fn attempt_words(forever: bool, tries: u32) -> Option<String> {
    match forever {
        false => Some(format!(" of {ATTEMPTS}")),
        true if tries <= ATTEMPTS || tries.is_multiple_of(10) => Some(", with no limit".into()),
        true => None,
    }
}

/// The refusal of a server with no tmux, which ends with the command that
/// installs it where the probe found a package manager there (T-481);
/// podssh names it and runs none.
pub fn no_tmux(found: Option<&podssh_ssh::missing::Found>) -> String {
    let hint = found.and_then(crate::job::far::install_sentence).map(|s| format!("; {s}")).unwrap_or_default();
    format!("the server has no tmux on PATH; --persist needs it{hint}")
}

/// One connection: the road, then the attempt. Before the first attach, a
/// failure is final, with the lines that `podssh ssh` gives without
/// `--persist`; with `--persist-forever`, those lines, and it is a loss.
async fn one(
    resolved: &Resolved,
    opts: &Options,
    kept: &Kept,
    first: bool,
    input: &mut Input,
    log: &Arc<Log>,
) -> Attempt {
    let hop = opts.jump.first().unwrap_or(&opts.destination);
    let target = podssh_ws::dial::authority(&hop.host, hop.port);
    let reached = match transport::reach(resolved, log).await {
        Ok(reached) => reached,
        Err(failure) if first => {
            for line in &failure.lines {
                log.error(line);
            }
            if resolved.persist_forever {
                let why = failure.lines.first().cloned().unwrap_or_else(|| format!("could not connect to {target}"));
                return Attempt::Lost { attached: false, why };
            }
            return Attempt::Failed;
        }
        Err(failure) => {
            // `--direct` logged each dial already.
            let why = failure.lines.first().cloned().unwrap_or_else(|| format!("could not connect to {target}"));
            return Attempt::Lost { attached: false, why };
        }
    };
    let relay = reached.relay.clone();
    // The layer's guard of SSH's keepalives, as each try of `podssh ssh` has it (T-703).
    let mut opts = opts.clone();
    super::layer_alive::apply(reached.layer.is_some(), resolved, &mut opts.keepalive_interval, first, log);
    let opts = &opts;
    // The warning before the relay's idle cut, which here is a pause (T-583).
    let then = Some(super::idle_warn::PERSIST_THEN);
    let _idle = super::idle_warn::Watch::start(relay.as_ref(), reached.layer.is_some(), opts, log, then);
    let attempt = match kept {
        Kept::Tmux(name) => persist::attempt(reached.stream, opts, relay.as_ref(), name, first, input, log).await,
        Kept::Forwards => persist::carry(reached.stream, opts, relay.as_ref(), first, log).await,
    };
    transport::settle(reached.layer).await;
    match attempt {
        Attempt::NoTmux(found) => {
            log.error(&no_tmux(found.as_ref()));
            Attempt::Failed
        }
        Attempt::Lost { attached: false, why } if first => {
            for line in podssh_ssh::run::failure_lines(&why, relay.and_then(|r| r.get()).as_ref(), &target) {
                log.error(&line);
            }
            if resolved.persist_forever {
                return Attempt::Lost { attached: false, why };
            }
            Attempt::Failed
        }
        attempt => attempt,
    }
}

/// Ctrl-C where the terminal is not raw: during the wait, and in a session
/// with no local terminal. In raw mode it is a key for the session.
struct Interrupt {
    #[cfg(unix)]
    signal: Option<tokio::signal::unix::Signal>,
    #[cfg(windows)]
    signal: Option<tokio::signal::windows::CtrlC>,
}

impl Interrupt {
    fn new() -> Self {
        #[cfg(unix)]
        let signal = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::interrupt()).ok();
        #[cfg(windows)]
        let signal = tokio::signal::windows::ctrl_c().ok();
        Interrupt { signal }
    }

    /// The next Ctrl-C; never, with no handler.
    async fn next(interrupt: &mut Option<Interrupt>) {
        if let Some(signal) = interrupt.as_mut().and_then(|i| i.signal.as_mut()) {
            if signal.recv().await.is_some() {
                return;
            }
        }
        std::future::pending::<()>().await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One rule for the default of T-1167: each cell is (what differs from a `-N -L` run that is kept).
    #[test]
    fn the_default_keeps_only_n_with_a_forward_on_a_plain_road() {
        // (no_persist, nothing, forward, detached, shared, other_mode, own_layer) -> kept
        let table = [
            ((false, true, true, false, false, false, false), true),
            ((true, true, true, false, false, false, false), false),
            ((false, false, true, false, false, false, false), false),
            ((false, true, false, false, false, false, false), false),
            ((false, true, true, true, false, false, false), false),
            ((false, true, true, false, true, false, false), false),
            ((false, true, true, false, false, true, false), false),
            ((false, true, true, false, false, false, true), false),
        ];
        for ((a, b, c, d, e, f, g), want) in table {
            assert_eq!(by_default(a, b, c, d, e, f, g), want, "{a} {b} {c} {d} {e} {f} {g}");
        }
    }

    #[test]
    fn the_limit_gives_up_after_ten_attempts_or_five_minutes() {
        assert!(next_wait(false, 9, Duration::from_secs(10)).is_some());
        assert_eq!(next_wait(false, ATTEMPTS, Duration::from_secs(10)), None);
        assert_eq!(next_wait(false, 1, WITHIN), None);
        let last = next_wait(false, 1, WITHIN - Duration::from_millis(100)).unwrap();
        assert!(last <= Duration::from_millis(100), "the wait ends within the limit: {last:?}");
    }

    #[test]
    fn forever_outlasts_the_limit_and_waits_at_most_the_relays_backoff() {
        for tries in [ATTEMPTS, ATTEMPTS + 1, 1000, u32::MAX] {
            for spent in [WITHIN, Duration::from_secs(86_400)] {
                let wait = next_wait(true, tries, spent).expect("forever never gives up");
                assert!(wait <= Duration::from_secs(45), "{tries} {spent:?}: {wait:?}");
            }
        }
    }

    #[test]
    fn forever_says_the_first_ten_attempts_then_one_in_ten() {
        assert_eq!(attempt_words(false, 3).as_deref(), Some(" of 10"));
        let said: Vec<u32> = (1..=40).filter(|&n| attempt_words(true, n).is_some()).collect();
        assert_eq!(said, [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 20, 30, 40]);
    }
}
