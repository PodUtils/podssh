//! A mux of a home whose machine is a node: the pair's road goes under its
//! commands, for longer than a silent connection is kept beside one that
//! answers, while another way carries the new work. Each command is there with
//! each line when the road is back, and ran once. Processes on the loopback,
//! with podssh's own relay role and a stock sshd; where a host cannot run them
//! the test says so and passes.
#![cfg(target_os = "linux")]
// The kit of a home and that of a session have the same sshd.
#![allow(clippy::duplicate_mod)]

mod live_harness;
#[path = "mux_home_kit/mod.rs"]
mod mux_home_kit;
mod ssh_harness;
mod throughput_harness;

use std::io::{BufRead, BufReader, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use mux_home_kit::Lab;
use throughput_harness::{lines_of, wait_for, without_proxy, Cell, Session};

/// How long the road is away: the silence is seen after 5 s, the other way is
/// up a few seconds later, and 30 s after that a connection with no session
/// that resumes is given up.
const AWAY: Duration = Duration::from_secs(55);

/// More commands than one connection of a stock sshd takes (MaxSessions 10):
/// the others go over connections inside it.
const MANY: usize = 13;

/// The proxy of the mux, and with it its road to the relay.
struct Road {
    port: u16,
    gone: Arc<AtomicBool>,
    tunnels: Arc<Mutex<Vec<[TcpStream; 2]>>>,
}

impl Road {
    fn to(relay: u16) -> Road {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let (gone, tunnels) = (Arc::new(AtomicBool::new(false)), Arc::<Mutex<Vec<[TcpStream; 2]>>>::default());
        let (is_gone, all) = (gone.clone(), tunnels.clone());
        std::thread::spawn(move || {
            for client in listener.incoming().map_while(Result::ok) {
                let (gone, all) = (is_gone.clone(), all.clone());
                std::thread::spawn(move || tunnel(client, relay, &gone, &all));
            }
        });
        Road { port, gone, tunnels }
    }

    /// No byte goes any more, and no end is told; a new tunnel is refused.
    fn goes(&self) {
        self.gone.store(true, Ordering::SeqCst);
    }

    /// New tunnels go again; the old ones are over, as after a cut.
    fn is_back(&self) {
        for ends in self.tunnels.lock().unwrap().drain(..) {
            ends.iter().for_each(|end| drop(end.shutdown(Shutdown::Both)));
        }
        self.gone.store(false, Ordering::SeqCst);
    }
}

fn tunnel(client: TcpStream, relay: u16, gone: &Arc<AtomicBool>, all: &Mutex<Vec<[TcpStream; 2]>>) {
    let mut answer = client.try_clone().unwrap();
    let mut head = BufReader::new(client.try_clone().unwrap());
    let mut line = String::new();
    while head.read_line(&mut line).is_ok_and(|n| n > 2) {
        line.clear();
    }
    if gone.load(Ordering::SeqCst) {
        let _ = answer.write_all(b"HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\n\r\n");
        return;
    }
    let Ok(far) = TcpStream::connect(("127.0.0.1", relay)) else { return };
    all.lock().unwrap().push([client.try_clone().unwrap(), far.try_clone().unwrap()]);
    if answer.write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n").is_err() {
        return;
    }
    let (back, back_to, up_gone) = (far.try_clone().unwrap(), client, gone.clone());
    std::thread::spawn(move || copy(head, far, &up_gone));
    copy(back, back_to, gone);
}

fn copy(mut from: impl std::io::Read, mut to: TcpStream, gone: &AtomicBool) {
    let mut buf = [0u8; 16 * 1024];
    while let Ok(n @ 1..) = from.read(&mut buf) {
        while gone.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(20));
        }
        if to.write_all(&buf[..n]).is_err() {
            return;
        }
    }
    let _ = to.shutdown(Shutdown::Both);
}

/// The value of `flag` among the words of `cell`.
fn value(cell: &Cell, flag: &str) -> String {
    let at = cell.args.iter().position(|word| word == flag).unwrap();
    cell.args[at + 1].clone()
}

#[test]
fn commands_outlive_the_loss_of_their_road_beside_a_connection_that_answers() {
    let Some(mut lab) = Lab::new(1) else { return };
    let s = Session::start("mux-road");
    let cell = match Cell::podssh_relay(&s, "podssh's relay role", &["--allow-private"]) {
        Ok(cell) => cell,
        Err((_, why)) => return eprintln!("did not run: {why}"),
    };
    let (relay, ca) = (value(&cell, "--relay-host"), value(&cell, "--ca-file"));
    let podssh = |words: &[&str]| {
        let words: Vec<String> = words.iter().map(|word| word.to_string()).collect();
        let mut cmd = without_proxy(s.command(&words));
        cmd.env("SSL_CERT_FILE", &ca).env("PODSSH_RELAY_ADDR", "relay-a.test=127.0.0.1");
        cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        cmd
    };
    let pair = podssh(&["relay", "pair", "lab", "--relay-host", &relay]).output().unwrap();
    assert!(pair.status.success(), "{}", String::from_utf8_lossy(&pair.stderr));
    let target = format!("127.0.0.1:{}", lab.port());
    let mut node = podssh(&["node", "lab", &target]).stdout(Stdio::null()).spawn().unwrap();
    let lines = lines_of(&mut node);
    s.keep(node);
    wait_for(&lines, "online").expect("the node is online");
    std::thread::spawn(move || lines.iter().for_each(drop));

    // The mux has the node's road through the proxy, and sshd itself beside it.
    let road = Road::to(relay.rsplit_once(':').unwrap().1.parse().unwrap());
    let set = podssh(&[]);
    let set = set.get_envs().filter_map(|(k, v)| Some((k.to_str()?.to_string(), v?.to_str()?.to_string())));
    // The relay's name goes to the proxy: one that is pinned to the loopback
    // is reached with none, as the other way is.
    lab.env = set.filter(|(name, _)| name != "PODSSH_RELAY_ADDR").collect();
    // Each name, as a host with a proxy of its own gives the small one.
    for name in ["https_proxy", "HTTPS_PROXY"] {
        lab.env.push((name.into(), format!("http://127.0.0.1:{}", road.port)));
    }
    for name in ["no_proxy", "NO_PROXY"] {
        lab.env.push((name.into(), String::new()));
    }
    let direct = lab.words(lab.port());
    let id = lab.dir.join("id").display().to_string();
    let user = direct.last().unwrap().split('@').next().unwrap();
    let node = ["-F", "none", "-i", &id, &format!("node://{user}@lab")].map(String::from);
    let key = lab.key(&lab.dir);
    lab.put(&["add", "far", "--host-key", &key, "--fallback", &direct.join(" ")], &node);
    lab.start();
    assert_eq!(lab.machine("far")["way"], "first", "{}", lab.log());

    let starts = lab.dir.join("starts");
    let command = format!(
        "echo start >>{}; i=0; while [ $i -lt 90 ]; do i=$((i+1)); echo line $i; sleep 1; done; exit 7",
        starts.display()
    );
    // As a user types it: its output is the command's.
    let words = lab.command(&["exec", "far", &command]);
    let begin = || {
        let mut old = std::process::Command::new(words.get_program());
        old.args(words.get_args().filter(|word| *word != "--json"));
        old.envs(words.get_envs().filter_map(|(name, value)| Some((name, value?))));
        old.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap()
    };
    let mut all: Vec<_> = (0..MANY).map(|_| begin()).collect();
    let begun = all.iter_mut().map(|old| {
        let mut out = BufReader::new(old.stdout.take().unwrap()).lines().map_while(Result::ok);
        assert_eq!(out.next().as_deref(), Some("line 1"));
        (out, lines_of(old))
    });
    let begun: Vec<_> = begun.collect();

    road.goes();
    let went = Instant::now();
    // New work goes on over the other way. One that is sent before the silence
    // is seen would wait with the first.
    let other = || (lab.machine("far")["way"] == "fallback").then_some(());
    mux_home_kit::wait("the other way is up", Duration::from_secs(30), other);
    let new = lab.typed(&["exec", "far", "echo new"], b"");
    assert_eq!(String::from_utf8_lossy(&new.stdout), "new\n", "{}", lab.log());
    std::thread::sleep(AWAY.saturating_sub(went.elapsed()));
    let row = lab.machine("far");
    assert_eq!((&row["state"], &row["way"]), (&"up".into(), &"fallback".into()), "{row}\n{}", lab.log());
    let waits = &row["waits_for_road"][0];
    assert_eq!((&waits["connection"], &waits["commands"]), (&1.into(), &MANY.into()), "{row}\n{}", lab.log());
    assert!(waits["since"].is_string() && waits["until"].as_str() > waits["since"].as_str(), "{row}");
    let line = String::from_utf8_lossy(&lab.typed(&["status", "far"], b"").stdout).into_owned();
    assert!(line.contains("connection 1 waits for its road since "), "{line}");

    road.is_back();
    let want: Vec<String> = (2..=90).map(|n| format!("line {n}")).collect();
    for ((out, said), mut old) in begun.into_iter().zip(all) {
        let rest: Vec<String> = out.collect();
        let said: Vec<String> = said.try_iter().collect();
        assert_eq!(rest, want, "{}\n{said:#?}", lab.log());
        assert_eq!(old.wait().unwrap().code(), Some(7));
        assert!(said.iter().any(|line| line.contains("its session waits for a new one, ")), "{said:#?}");
    }
    assert_eq!(std::fs::read_to_string(&starts).unwrap(), "start\n".repeat(MANY), "each ran once");
    let log = lab.log();
    for words in ["connection 1 waits for its road since ", "connection 1 has its road again, with 13 commands"] {
        assert!(log.contains(words), "{words}: {log}");
    }
}
