//! `podssh mux connect HOST`: this process's stdin and stdout, joined to the
//! mux of HOST, for the `ProxyCommand` of stock `ssh` (#459); and `podssh mux
//! ssh-config HOST`, the block of `~/.ssh/config` that names it.
//!
//! `connect` runs once for each `ssh`, so [`at_once`] answers it before
//! `main` does anything else: it reads two words and opens a socket. A
//! command line of another shape goes through the parser, to the same end.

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

/// Run `mux connect [--home DIR] [--no-start] HOST`; None for any other command line.
pub fn at_once(args: &[OsString]) -> Option<i32> {
    let args = shape(args)?;
    Some(run(&args, &mut std::io::stderr()))
}

/// The two words of `mux connect`, where the command line is no more.
fn shape(args: &[OsString]) -> Option<MuxArgs> {
    let words: Vec<&str> = args.iter().map(|word| word.to_str()).collect::<Option<_>>()?;
    let ["mux", "connect", rest @ ..] = words.as_slice() else { return None };
    let (home, no_start, host) = match rest {
        [host] => (None, false, *host),
        ["--home", dir, host] => (Some((*dir).to_string()), false, *host),
        ["--home", dir, "--no-start", host] => (Some((*dir).to_string()), true, *host),
        _ => return None,
    };
    if host.is_empty() || host.starts_with('-') {
        return None;
    }
    let mut args = MuxArgs { home, no_start, ..MuxArgs::default() };
    args.ssh.destination = Some(host.to_string());
    args.engine().then_some(args)
}

/// Join stdin and stdout to the mux of `args`; the exit code. Nothing but
/// the stream's bytes goes to stdout.
pub(super) fn run(args: &MuxArgs, err: &mut dyn Write) -> i32 {
    let at = match client::find(args) {
        Ok(at) => at,
        Err(failed) => return failed.say(args, err),
    };
    if let Err(failed) = client::admitted(args) {
        return failed.say(args, err);
    }
    match join(&at, args.host(), args.wait.map(Duration::from_secs)) {
        Ok(Ok(_)) => 0,
        Ok(Err(e)) => {
            let _ = writeln!(err, "podssh mux: the stream to the mux broke: {}", podssh_ws::text::said(&e));
            EX_IOERR
        }
        Err(failed) => failed.say(args, err),
    }
}

/// The two ways are copied by two threads: no runtime to start, but where a
/// machine's process is not there yet.
#[cfg(unix)]
fn join(at: &Found, host: &str, within: Option<Duration>) -> Result<std::io::Result<connect::End>, Failed> {
    let stream = match at {
        Found::At(at) => super::unix_sock::connect_now(at).map_err(|e| client::unreached(at, host, &e))?,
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
fn join(at: &Found, host: &str, within: Option<Duration>) -> Result<std::io::Result<connect::End>, Failed> {
    let Some(runtime) = super::runtime(&mut std::io::stderr()) else {
        return Ok(Err(std::io::Error::other("no runtime")));
    };
    let done = runtime.block_on(async {
        let mut patience = client::Patience::new(host, within);
        loop {
            let stream = client::reach(at, host, &mut patience, &mut say).await?;
            let Found::Machine(_, name) = at else { return Ok(connect::stdio(stream).await) };
            let taken =
                super::home::client::taken(stream, name, within, client::STILL).await.map_err(Failed::of_home)?;
            if let Some(talk) = taken {
                return Ok(connect::stdio(talk.stream).await);
            }
            if !patience.lasts() {
                patience.due().map(drop)?;
            }
        }
    });
    // The thread of stdin may wait in its read still.
    runtime.shutdown_background();
    done
}

/// `ssh-config`: the block on stdout. `name` is the name that `ssh` gets;
/// else the host with no login name.
pub(super) fn ssh_config(args: &MuxArgs, name: Option<&str>, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let host = args.host();
    let name = name.unwrap_or_else(|| host.rsplit_once('@').map_or(host, |(_, host)| host));
    let site = match client::site(args) {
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
        if args.no_start {
            words.push("--no-start");
        }
        words.push(host);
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

    #[test]
    fn only_the_short_form_of_connect_skips_the_parser() {
        let read = |line: &str| {
            let words: Vec<OsString> = line.split(' ').map(OsString::from).collect();
            shape(&words).map(|args| (args.home.clone(), args.no_start, args.host().to_string()))
        };
        let with = |home: &str, no_start: bool, host: &str| Some((Some(home.to_string()), no_start, host.to_string()));
        assert_eq!(read("mux connect --home /h box1"), with("/h", false, "box1"));
        assert_eq!(read("mux connect --home /h --no-start box1"), with("/h", true, "box1"));
        for other in [
            "mux connect",
            "mux connect --help",
            "mux connect --home /h",
            "mux connect --home /h -v",
            "mux connect --home /h box1 more",
            "mux connect -q --home /h box1",
            "mux exec --home /h box1",
            "ssh box1",
            "",
        ] {
            assert_eq!(read(other), None, "{other}");
        }
    }
}
