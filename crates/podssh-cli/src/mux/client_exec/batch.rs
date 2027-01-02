//! `exec --each NAMES | --all`: one command on many machines of a home from
//! one process, and a JSON line for each as it ends. Each machine goes the
//! way of `exec` alone ([`super::carry`]), with its rule: what was sent is
//! never sent again.

use futures_util::{stream::FuturesUnordered, StreamExt};
use serde_json::{json, Value};

use super::super::client::code_in_home;
use super::*;
use crate::exitmap::sysexits::EX_IOERR;
use crate::mux::home::answer::{Done, Fail, Kind as Of};
use crate::mux::home::place::Home;
use crate::mux::home::registry::{check_name, same, Registry};

/// The bytes of each output that a line holds; the rest is read and dropped,
/// so that no command waits for its reader.
const MOST: usize = 64 * 1024;
/// How long a command may wait until it is sent, with no `--wait`.
pub(in crate::mux) const WAIT: u64 = 60;

#[derive(Default)]
struct Output {
    bytes: Vec<u8>,
    cut: bool,
}

impl Output {
    fn extend(&mut self, bytes: &[u8]) {
        let keep = (MOST - self.bytes.len()).min(bytes.len());
        self.bytes.extend_from_slice(&bytes[..keep]);
        self.cut |= keep != bytes.len();
    }

    fn text(&self) -> String {
        let mut bytes = &self.bytes[..];
        // The cut is no fault of the command's text.
        if let Err(e) = std::str::from_utf8(bytes)
            && self.cut
            && e.error_len().is_none()
        {
            bytes = &bytes[..e.valid_up_to()];
        }
        String::from_utf8_lossy(bytes).into_owned()
    }
}

/// `command` on the machine `name`, sent within `seconds` or not at all. One
/// that runs has the time that it needs.
async fn one(home: Home, name: String, command: String, seconds: u64) -> Value {
    let began = std::time::Instant::now();
    let limit = Duration::from_secs(seconds);
    // What `mux stop` names, where nobody saw the end.
    let id = format!("{:016x}", rand::random::<u64>());
    let op = Op::Exec(Exec {
        command,
        shell: false,
        told: true,
        answers: true,
        pty: None,
        within: Some(seconds),
        id: Some(id.clone()),
    });
    let ask = crate::mux::binding::request(Some(&name), None, &op);
    let check = crate::mux::binding::request(Some(&name), None, &Op::Check);
    let revision = home.revision;
    let at = Found::Machine(home, name.clone());
    let (tell, mut events) = mpsc::channel(16);
    let call = async move {
        // It ends the wait here too, for a mux that stands still.
        let mut patience = Patience::for_exec(&name, Some(limit));
        let mut keys = Keys::none();
        // As `exec --wait` does: a mux that stands still is known before the
        // command goes to it.
        if revision.is_none() {
            let failed = Failed::of_home(Fail::no_machine(&name));
            return (name, End::failed(failed, false));
        }
        let end = match ask_before(&at, &name, &check, &mut patience, &mut |_| {}).await {
            Ok(_) => carry(&at, patience, &name, ask, false, &mut keys, &tell).await,
            Err(failed) => End::failed(failed, false),
        };
        (name, end)
    };
    let (mut out, mut err) = (Output::default(), Output::default());
    let read = async {
        while let Some(event) = events.recv().await {
            match event {
                Event::Stdout(bytes) => out.extend(&bytes),
                Event::Stderr(bytes) => err.extend(&bytes),
                // Lines of podssh's own, and a terminal's, which it has not.
                _ => {}
            }
        }
    };
    let ((name, mut end), ()) = tokio::join!(call, read);
    if let (Some(why), false) = (&end.ended.why, end.sent) {
        end.ended.code = code_in_home(why, end.ended.code);
    }
    let mut row = outcome::object(Some(&id), &end.ended, end.sent);
    row["name"] = json!(name);
    row["code"] = json!(end.ended.code);
    row["stdout"] = json!(out.text());
    row["stderr"] = json!(err.text());
    row["stdout_truncated"] = json!(out.cut);
    row["stderr_truncated"] = json!(err.cut);
    row["milliseconds"] = json!(u64::try_from(began.elapsed().as_millis()).unwrap_or(u64::MAX));
    row
}

/// The machines of `list`, by their own names; each of the home with none. A
/// name that no machine has stays, and gets a line that says so.
fn chosen(registry: &Registry, list: Option<&str>) -> Done<Vec<String>> {
    let Some(list) = list else { return Ok(registry.names()) };
    let mut names: Vec<String> = Vec::new();
    for name in list.split(',') {
        check_name(name)?;
        let own = registry.find(name).map_or(name, |machine| &machine.name);
        if names.iter().any(|other| same(other, own)) {
            return Err(Fail::usage(format!("--each names the machine {own:?} twice: nothing was sent")));
        }
        names.push(own.to_string());
    }
    Ok(names)
}

/// 0 where each command gave 0, else 1: the lines say which.
pub(in crate::mux) fn run(
    home: Home,
    list: Option<&str>,
    command: &str,
    seconds: u64,
    out: &mut dyn Write,
) -> Done<i32> {
    let registry = Registry::load(&home)?;
    let names = chosen(&registry, list)?;
    let (rows, got) = std::sync::mpsc::channel();
    let command = command.to_string();
    // A reader of stdout that stops holds up this thread alone: the clocks
    // and the streams of the other machines run on.
    let runs = move || {
        let Some(runtime) = runtime(&mut std::io::sink()) else { return };
        runtime.block_on(async {
            let calls = names.into_iter().map(|name| {
                let mut target = home.clone();
                target.revision = registry.find(&name).map(|machine| machine.revision);
                one(target, name, command.clone(), seconds)
            });
            let mut calls: FuturesUnordered<_> = calls.collect();
            while let Some(row) = calls.next().await {
                if rows.send(Some(row)).is_err() {
                    return;
                }
            }
            let _ = rows.send(None);
        });
        runtime.shutdown_background();
    };
    std::thread::Builder::new()
        .name("mux-each".into())
        .spawn(runs)
        .map_err(|e| Fail::internal(format!("no thread for the streams: {}", podssh_ws::text::said(&e))))?;
    let mut code = 0;
    loop {
        match got.recv() {
            Ok(Some(row)) => {
                if row["exit_code"] != 0 {
                    code = 1;
                }
                writeln!(out, "{row}").and_then(|()| out.flush()).map_err(|e| {
                    let text = format!("stdout: {}; the other commands may have run", podssh_ws::text::said(&e));
                    Fail { kind: Of::Unknown, code: "output_unwritten", text, exit: EX_IOERR }
                })?;
            }
            Ok(None) => return Ok(code),
            Err(_) => {
                let text = "the thread of the streams ended; the commands may have run";
                return Err(Fail { kind: Of::Unknown, ..Fail::internal(text) });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_name_absent_at_selection_is_final() {
        let dir = std::env::temp_dir().join(format!("podssh-batch-{:016x}", rand::random::<u64>()));
        let home = Home::open(&dir, true).unwrap();
        // The registry changed after selection. A missing name needs no second lookup.
        std::fs::write(home.registry(), b"{").unwrap();
        let row = one(home, String::from("absent"), String::new(), WAIT).await;
        std::fs::remove_dir_all(dir).unwrap();
        assert_eq!(row["reason_code"], "no_such_machine");
        assert_eq!(row["sent"], false);
    }

    /// A line has an end, and a letter that it cuts is no fault.
    #[test]
    fn an_output_is_cut_at_a_letter_and_says_so() {
        let mut all = Output::default();
        all.extend(&[b'x'; MOST - 1]);
        assert_eq!((all.text().len(), all.cut), (MOST - 1, false));
        all.extend("é".as_bytes());
        assert_eq!((all.text().len(), all.cut), (MOST - 1, true));
        let mut bad = Output::default();
        bad.extend(b"a\xff\xc3");
        assert_eq!((bad.text().as_str(), bad.cut), ("a\u{fffd}\u{fffd}", false));
    }
}
