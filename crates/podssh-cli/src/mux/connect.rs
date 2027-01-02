//! `podssh mux connect HOST`: this process's stdin and stdout, joined to the
//! mux of HOST, for the `ProxyCommand` of stock `ssh` (#459); and `podssh mux
//! ssh-config HOST`, the block of `~/.ssh/config` that names it.
//!
//! `connect` runs once for each `ssh`, so [`at_once`] answers it before
//! `main` does anything else: it reads two words and opens a socket. A
//! command line of another shape goes through the parser, to the same end; so
//! does one with `--start` where no mux runs, which it starts ([`begin`]).

mod begin;
mod carried;

use std::ffi::OsString;
use std::io::Write;
use std::path::PathBuf;
use std::time::Duration;

use podssh_ssh::warm::connect;
use podssh_ssh::warm::host_block::{host_block, Block, System};

use super::client::{self, Failed, Found};
use super::local::Site;
use super::{local_key, MuxArgs};
use crate::exitmap::sysexits::{EX_IOERR, EX_UNAVAILABLE};
use crate::relay_settings::Refusal;

/// Run `mux connect [--home DIR] [--wait SECONDS] [--no-start | --start
/// [FLAGS]] HOST`; None for any other command line, and where a mux must start first.
pub fn at_once(args: &[OsString]) -> Option<i32> {
    let args = shape(args)?;
    if super::diagnostic::requested() {
        return None;
    }
    match through(&args, false) {
        Err(No::Mux(_)) if args.start => None,
        done => Some(finish(&args, done, &mut std::io::stderr())),
    }
}

/// The few words of `mux connect`, where the command line is no more. The
/// flags of a start are not read here: a mux that runs needs none.
fn shape(args: &[OsString]) -> Option<MuxArgs> {
    let words: Vec<&str> = args.iter().map(|word| word.to_str()).collect::<Option<_>>()?;
    let ["mux", "connect", rest @ .., host] = words.as_slice() else { return None };
    let mut args = MuxArgs::default();
    let mut rest = rest.iter();
    while let Some(word) = rest.next() {
        match *word {
            "--home" if args.home.is_none() => args.home = Some((*rest.next()?).to_string()),
            "--wait" if args.wait.is_none() => {
                args.wait = Some(rest.next()?.parse().ok().filter(|n| (1..=86_400).contains(n))?);
            }
            "--no-start" if !args.no_start => args.no_start = true,
            "--start" if !args.no_start => {
                args.start = true;
                break;
            }
            _ => return None,
        }
    }
    let flags = rest.as_slice();
    // A flag that says which mux it is, or that ends the run by itself.
    let other = |word: &&str| {
        ["--mux", "--home", "--wait", "--json", "--help", "-h", "-v"].iter().any(|flag| word.starts_with(flag))
    };
    if flags.first().is_some_and(|word| !word.starts_with('-')) || flags.iter().any(other) {
        return None;
    }
    if host.is_empty() || host.starts_with('-') {
        return None;
    }
    args.ssh.destination = Some((*host).to_string());
    args.engine().then_some(args)
}

/// Why there is no stream to a mux.
enum No {
    /// None serves this host, or its start goes on: `--start` helps.
    Mux(Failed),
    Failed(Failed),
}

/// How often a mux that ended again at once is started.
const STARTS: usize = 2;

/// Join stdin and stdout to the mux of `args`; the exit code. Nothing but
/// the stream's bytes goes to stdout.
pub(super) fn run(args: &MuxArgs, err: &mut dyn Write) -> i32 {
    let mut done = through(args, false);
    for _ in 0..STARTS {
        if !args.start || !matches!(done, Err(No::Mux(_))) {
            break;
        }
        done = match begin::begin(args, err) {
            Ok(()) => through(args, true),
            Err(failed) => Err(No::Failed(failed)),
        };
    }
    finish(args, done, err)
}

fn finish(args: &MuxArgs, done: Result<std::io::Result<connect::End>, No>, err: &mut dyn Write) -> i32 {
    match done {
        Ok(Ok(connect::End::Client)) => 0,
        // ssh ends its side first: an end that comes from here is none of its.
        Ok(Ok(connect::End::Stream)) => broke(EX_UNAVAILABLE, "the mux ended the stream".into(), err),
        Ok(Ok(connect::End::Unwritten(why))) => broke(EX_IOERR, format!("stdout could not be written: {why}"), err),
        Ok(Err(e)) => broke(EX_UNAVAILABLE, format!("the stream to the mux broke: {}", podssh_ws::text::said(&e)), err),
        Err(No::Mux(failed) | No::Failed(failed)) => failed.say(args, err),
    }
}

/// The end of a stream that was joined to stdin and stdout.
fn broke(code: i32, line: String, err: &mut dyn Write) -> i32 {
    if connect::moved() {
        crate::moved::joined();
    }
    let (code, line) = crate::moved::judged(code, line);
    let _ = writeln!(err, "podssh mux: {line}");
    code
}

/// The streams joined, until one of them ends. `seen`: this process saw that
/// the mux is ready; the lock of a start says nothing then, as each of the
/// others takes it for the same look.
fn through(args: &MuxArgs, seen: bool) -> Result<std::io::Result<connect::End>, No> {
    let mut one_host = true;
    let done = client::find(args).and_then(|at| {
        one_host = matches!(at, Found::At(_));
        client::admitted(args)?;
        join(&at, args, seen)
    });
    done.map_err(|failed| match one_host && failed.why.code == "not_running" {
        true => No::Mux(failed),
        false => No::Failed(failed),
    })
}

/// After the stream of a mux of one host opened: where its start goes on, it
/// may end with no login yet, and a client of stock ssh would hear no reason.
fn is_ready(args: &MuxArgs, seen: bool) -> Result<(), Failed> {
    match args.start && !seen && begin::goes_on(args) {
        true => Err(Failed::none(args.host(), "its start goes on")),
        false => Ok(()),
    }
}

/// The two ways are copied by two threads: no runtime to start, but where a
/// machine's process is not there yet.
#[cfg(unix)]
fn join(at: &Found, args: &MuxArgs, seen: bool) -> Result<std::io::Result<connect::End>, Failed> {
    let (host, within) = (args.host(), args.wait.map(Duration::from_secs));
    if within.is_some() {
        return join_async(at, args, seen);
    }
    let stream = match at {
        Found::At(at) => {
            let stream = super::unix_sock::connect_now(at).map_err(|e| client::unreached(at, host, &e))?;
            is_ready(args, seen)?;
            stream
        }
        Found::Machine(home, name) => {
            let mut patience = client::Patience::new(host, within);
            loop {
                match super::home::client::stream_now(home, name, within, client::STILL).map_err(Failed::of_home)? {
                    Some(stream) => break stream,
                    None if !patience.lasts() => patience.due().map(drop)?,
                    None => {}
                }
                let runtime = super::runtime(&mut std::io::stderr());
                let runtime = runtime.ok_or_else(|| Failed::of("no runtime".into(), super::NO_RUNTIME))?;
                runtime.block_on(client::reach(at, host, &mut patience, &mut say))?;
            }
        }
    };
    Ok(connect::threads(stream))
}

/// A line for the person at the other end of ssh.
fn say(line: String) {
    podssh_ssh::err_line!("podssh mux: {line}");
}

#[cfg(windows)]
use join_async as join;

fn join_async(at: &Found, args: &MuxArgs, seen: bool) -> Result<std::io::Result<connect::End>, Failed> {
    let (host, within) = (args.host(), args.wait.map(Duration::from_secs));
    let Some(runtime) = super::runtime(&mut std::io::stderr()) else {
        return Ok(Err(std::io::Error::other("no runtime")));
    };
    let done = runtime.block_on(async {
        let bound = within.unwrap_or(client::STILL);
        let setup = async {
            let mut patience = client::Patience::new(host, within);
            loop {
                let stream = client::reach(at, host, &mut patience, &mut say).await?;
                let Found::Machine(_, name) = at else {
                    is_ready(args, seen)?;
                    return Ok(stream);
                };
                if let Some(talk) =
                    super::home::client::taken(stream, name, within, bound).await.map_err(Failed::of_home)?
                {
                    return Ok(talk.stream);
                }
                patience.due()?.into_iter().for_each(say);
            }
        };
        let stream = setup_within(bound, setup).await?;
        Ok(connect::stdio(stream).await)
    });
    // The thread of stdin may wait in its read still.
    runtime.shutdown_background();
    done
}

async fn setup_within<T>(
    bound: Duration,
    setup: impl std::future::Future<Output = Result<T, Failed>>,
) -> Result<T, Failed> {
    tokio::time::timeout(bound, setup).await.map_err(|_| {
        Failed::of(format!("no mux stream within {} s", bound.as_secs()), crate::exitmap::sysexits::EX_TEMPFAIL)
    })?
}

/// `ssh-config`: the block on stdout. `name` is the name that `ssh` gets;
/// else the host with no login name.
pub(super) fn ssh_config(args: &MuxArgs, name: Option<&str>, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let host = args.host();
    let name = name.unwrap_or_else(|| host.rsplit_once('@').map_or(host, |(_, host)| host));
    let start = match carried::start(args) {
        Ok(start) => start,
        Err(refusal) => return refusal.report("mux", err),
    };
    // The first ssh makes what a start needs, so the block may come first.
    let site = match if start.is_some() { begin::site(args) } else { client::site(args) } {
        Ok(site) => site,
        Err(failed) => return failed.say(args, err),
    };
    let home = match &site {
        Site::Home(home) => Some(home.dir().to_path_buf()),
        Site::Own => None,
    };
    let made = local_key::directory(&site, host).and_then(|dir| {
        local_key::keep(&dir)?;
        let program =
            std::env::current_exe().map_err(|e| format!("this program's path: {}", podssh_ws::text::said(&e)))?;
        let word = |path: PathBuf| {
            path.into_os_string().into_string().map_err(|path| format!("{}: not UTF-8", PathBuf::from(path).display()))
        };
        let (program, known) = (word(program)?, word(local_key::known_hosts(&dir))?);
        let home = home.map(word).transpose()?;
        let mut words = vec![&*program, "mux", "connect"];
        if let Some(home) = &home {
            words.extend(["--home", home]);
        }
        let wait = args.wait.map(|wait| wait.to_string());
        if let Some(wait) = &wait {
            words.extend(["--wait", wait]);
        }
        match &start {
            Some(start) => {
                words.push("--start");
                words.extend(start.iter().map(String::as_str));
            }
            None => {
                words.extend(args.no_start.then_some("--no-start"));
                words.push(host);
            }
        }
        let block = Block { host: name, connect: &words, alias: local_key::ALIAS, known_hosts: &known };
        host_block(&block, System::HERE)
    });
    match made {
        Ok(block) => match out.write_all(block.as_bytes()) {
            Ok(()) => 0,
            Err(_) => EX_IOERR,
        },
        Err(why) => match why.contains("ssh's configuration") {
            true => Refusal::usage(why).report("mux", err),
            false => {
                let _ = writeln!(err, "podssh mux: {why}");
                EX_UNAVAILABLE
            }
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(start_paused = true)]
    async fn ipc_setup_obeys_one_deadline() {
        let wait = Duration::from_secs(2);
        let began = tokio::time::Instant::now();
        let reply = setup_within(wait, async {
            tokio::time::sleep(wait * 2).await;
            Ok(())
        })
        .await;
        assert!(reply.is_err());
        assert_eq!(began.elapsed(), wait);
    }

    #[test]
    fn only_the_short_form_of_connect_skips_the_parser() {
        let read = |line: &str| {
            let words: Vec<OsString> = line.split(' ').map(OsString::from).collect();
            let read = shape(&words)?;
            Some((read.home.clone(), read.wait, (read.start, read.no_start), read.host().to_string()))
        };
        for (line, wait, start) in [
            ("mux connect --home /h box1", None, (false, false)),
            ("mux connect --home /h --wait 5 box1", Some(5), (false, false)),
            ("mux connect --home /h --start box1", None, (true, false)),
            ("mux connect --home /h --wait 5 --start -F none -i /k -o A=b box1", Some(5), (true, false)),
            ("mux connect --home /h --wait 5 --no-start box1", Some(5), (false, true)),
        ] {
            assert_eq!(read(line), Some((Some("/h".into()), wait, start, "box1".into())), "{line}");
        }
        for other in [
            "mux connect",
            "mux connect --help",
            "mux connect --home /h",
            "mux connect --home /h -v",
            "mux connect --home /h box1 more",
            "mux connect -q --home /h box1",
            "mux connect --home /h --wait 0 box1",
            "mux connect --home /h --wait x box1",
            "mux connect --home /h --start box1 more",
            "mux connect --home /h --start --mux-key k box1",
            "mux connect --home /h --start --wait 5 box1",
            "mux connect --home /h -F none box1",
            "mux connect --home /h --no-start --start box1",
            "mux exec --home /h box1",
            "ssh box1",
            "",
        ] {
            assert_eq!(read(other), None, "{other}");
        }
    }
}
