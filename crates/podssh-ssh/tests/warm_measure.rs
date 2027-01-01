//! What the endpoint of a warm connection costs (#459), with stock OpenSSH on
//! both sides: a command with no delay to the far side, step by step, and a
//! copy over a long path. Measurements, so they run when they are asked for,
//! on an optimized build:
//! `cargo test --release --test warm_measure -- --ignored --nocapture`.

#![cfg(unix)]

#[path = "warm_kit/far.rs"]
mod far;
#[path = "warm_kit/lab.rs"]
mod lab;
mod warm_kit;

use std::process::Stdio;
use std::sync::Arc;
use std::time::{Duration, Instant};

use lab::{pattern, Lab, Near};
use podssh_ssh::warm::over::{Over, Ports};
use podssh_ssh::warm::upstream::Upstream;

/// Not a test: the `ProxyCommand` of the others.
#[test]
fn connect_child() {
    lab::connect_child();
}

/// `true` 60 times by each way, in turns, with no delay to the far side.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a measurement"]
async fn measure_the_cost_of_a_command_through_the_endpoint() {
    let Some(lab) = Lab::new("measure", 9, None).await else { return };
    let me = std::env::current_exe().unwrap().display().to_string();
    let port = lab.sshd.port.to_string();
    let id = lab.sshd.dir.0.join("id").display().to_string();
    let known = format!("UserKnownHostsFile={}", lab.path("other hosts").display().to_string().replace(' ', "\\ "));
    let login =
        ["-F", "none", "-p", &port, "-i", &id, "-o", "StrictHostKeyChecking=no", "-o", &known, "127.0.0.1", "true"];
    let ways =
        ["a warm channel", "ssh through the endpoint", "ssh with a login of its own", "ssh -V", "the copy's start"];
    let mut times = vec![Vec::new(); ways.len()];
    for _ in 0..60 {
        for (way, times) in times.iter_mut().enumerate() {
            let began = Instant::now();
            match way {
                0 => {
                    let lease = lab.warm.over.session(Arc::new(|_| {})).await.unwrap();
                    let (mut channel, _place) = lease.take().unwrap();
                    channel.exec(true, "true").await.unwrap();
                    while channel.wait().await.is_some() {}
                }
                1 => drop(lab.ok("ssh", &["box1", "true"]).await),
                2 => {
                    let mut ssh = tokio::process::Command::new("ssh");
                    ssh.args(login);
                    assert!(lab::finished(ssh, "a login").await.status.success());
                }
                3 => {
                    let mut ssh = tokio::process::Command::new("ssh");
                    ssh.arg("-V");
                    lab::finished(ssh, "ssh -V").await;
                }
                _ => {
                    let mut start = tokio::process::Command::new(&me);
                    start.args(["--exact", "connect_child", "--nocapture", "-q"]);
                    lab::finished(start, "the copy").await;
                }
            }
            times.push(began.elapsed());
        }
    }
    for (way, times) in ways.iter().zip(&mut times) {
        times.sort();
        eprintln!("{way:30} p50 {:>10.2?}  p95 {:>10.2?}", times[30], times[57]);
    }
    // 256 MB one way at a time, by the same two ways.
    std::fs::write(lab.path("in"), pattern(256 << 20)).unwrap();
    let own = &login[..login.len() - 1];
    for (what, far) in [("down", "head -c 268435456 /dev/zero"), ("up", "cat >/dev/null")] {
        let mut rates = Vec::new();
        for endpoint in [true, false] {
            let mut ssh = match endpoint {
                true => lab.command("ssh", &["box1", far]),
                false => {
                    let mut ssh = tokio::process::Command::new("ssh");
                    ssh.args(own).arg(far);
                    ssh
                }
            };
            ssh.stdin(std::fs::File::open(lab.path("in")).unwrap()).stdout(Stdio::null());
            let began = Instant::now();
            assert!(ssh.status().await.unwrap().success());
            rates.push(256.0 / began.elapsed().as_secs_f64());
        }
        eprintln!("{what:5} {:>6.0} MB/s through the endpoint, {:>6.0} with a login of its own", rates[0], rates[1]);
    }
    // Where the time goes: the middle time of each line of ssh's own trace.
    let mut steps: Vec<(String, Vec<Duration>)> = Vec::new();
    for _ in 0..30 {
        use tokio::io::{AsyncBufReadExt, BufReader};
        let began = Instant::now();
        let mut ssh = lab.command("ssh", &["-vvv", "box1", "true"]).stderr(Stdio::piped()).spawn().unwrap();
        let mut lines = BufReader::new(ssh.stderr.take().unwrap()).lines();
        let mut at = 0;
        while let Ok(Some(line)) = lines.next_line().await {
            let words: String = line.chars().take(70).collect();
            match steps[at..].iter().position(|(seen, _)| *seen == words) {
                Some(more) => at += more,
                None if steps.len() == at => steps.push((words, Vec::new())),
                None => continue,
            }
            steps[at].1.push(began.elapsed());
            at += 1;
        }
        ssh.wait().await.unwrap();
    }
    let mut before = Duration::ZERO;
    for (line, times) in &mut steps {
        let now = warm_kit::middle(times);
        // A line that not each run said alike has no middle to compare.
        if times.len() < 25 {
            continue;
        }
        if now > before + Duration::from_micros(300) {
            eprintln!("{:>9.2?} +{:>8.2?}  {line}", now, now - before);
        }
        before = now;
    }
}

/// 48 MB each way at 145 ms each way and 100 Mbit/s: through the endpoint on
/// podssh's own client with the window of the direct road, as the mux's engine
/// has it, and by stock OpenSSH with a login of its own on the same path.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "a measurement"]
async fn measure_a_copy_over_a_long_path() {
    let Some(far) = warm_kit::Sshd::start("long-far", "") else { return };
    let link = warm_kit::Link { delay: Duration::from_millis(145), rate: Some(12_500_000) };
    let conn = far.connect_over(link).await;
    let upstream: Arc<dyn Upstream> = Arc::new(Over::new(Arc::new(conn), Arc::new(Ports::default()), 9, "box1"));
    let lab = Near::new("long", upstream);
    // The same path in front of the server, for stock ssh.
    let front = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let (port, to) = (front.local_addr().unwrap().port(), far.port);
    tokio::spawn(async move {
        while let Ok((mut near, _)) = front.accept().await {
            let server = tokio::net::TcpStream::connect(("127.0.0.1", to)).await.unwrap();
            tokio::spawn(async move { tokio::io::copy_bidirectional(&mut near, &mut link.carry(server)).await });
        }
    });
    let own = format!(
        "Host own\n HostName 127.0.0.1\n Port {port}\n User {}\n IdentityFile {}\n StrictHostKeyChecking no\n \
         UserKnownHostsFile /dev/null\n LogLevel ERROR\n",
        far.user,
        far.dir.0.join("id").display()
    );
    std::fs::write(lab.path("own"), own).unwrap();
    std::fs::write(lab.path("in"), pattern(48 << 20)).unwrap();
    let at = |name: &str| lab.path(name).display().to_string();
    let (own, near, back) = (at("own"), at("in"), at("back"));
    for host in ["box1", "own"] {
        let there = format!("{host}:{}", at("there"));
        let quoted = there.replace(' ', "\\ ");
        let config: &[&str] = if host == "own" { &["-F", &own] } else { &[] };
        let cat = format!("cat '{}'", at("in"));
        for (what, program, words) in [
            ("scp up", "scp", vec![&*near, &*there]),
            ("scp down", "scp", vec![&*there, &*back]),
            // By default scp has 64 requests of 32 KiB on their way at most.
            ("scp -X down", "scp", vec!["-X", "nrequests=512", &*there, &*back]),
            ("scp -X up", "scp", vec!["-X", "nrequests=512", &*near, &*there]),
            ("scp -O up", "scp", vec!["-O", &*near, &*quoted]),
            ("scp -O down", "scp", vec!["-O", &*quoted, &*back]),
            ("ssh cat", "ssh", vec![host, &*cat]),
        ] {
            let mut command = match host {
                "own" => tokio::process::Command::new(program),
                _ => lab.command(program, &[]),
            };
            command.args(config).args(&words).stdin(Stdio::null());
            let began = Instant::now();
            let out = lab::finished(command, what).await;
            eprintln!("{host:5} {what:12} {:>5.1} s", began.elapsed().as_secs_f64());
            assert!(out.status.success(), "{what}: {}", lab::text(&out.stderr));
        }
        assert!(std::fs::read(lab.path("in")).unwrap() == std::fs::read(lab.path("back")).unwrap());
    }
}
