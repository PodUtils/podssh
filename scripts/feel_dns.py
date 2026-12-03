"""The dns row of scripts/feel-matrix.py (T-1096): how long a DNS query
takes through podssh's UDP in a stream while a bulk copy runs on the same
road, p50 and p99, on each link of the lab.

The far side is a DNS server on the loopback (dnsmasq when the host has
it, else the stand-in of scripts/feel_dnsq.py), unshaped. A node of the
bench's relay role serves it (`podssh node NAME udp:127.0.0.1:PORT`), and the
queries go through `podssh pipe 'exec:...' udp:node:NAME`. The bulk copy is
`podssh ssh node://USER@PAIR` of the bench, the sshd's `head -c 64 MiB`
again and again until the queries end, so both are sessions of one relay
role and one shaped link: netem shapes the role's port, the client legs and
the nodes' legs alike. Each datagram so crosses two shaped legs, as does
each byte of the bulk copy; the idle p50 is the baseline, and the verdict
reads the queue that the bulk copy adds to it. The two are sessions of their
own, not one connection: the figure does not tell the head-of-line wait
inside one stream (a flow over `--carrier` is not measured here).

A cell: idle queries, the bulk copy started and let to fill the link's
queue, the same number of queries beside it. Its files are dns.SHAPE.json
and dns.SHAPE.err; the lines of verdicts go to dns.verdicts.txt.
"""

import json
import os
import shlex
import shutil
import socket
import subprocess
import sys
import threading
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import feel_dnsq  # noqa: E402
import feel_netem  # noqa: E402

BULK = 64 * 1048576
SETUP_LIMIT = 60
IDLE_LIMIT = feel_dnsq.PHASE_LIMIT + 90
FIRST_BYTE_LIMIT = 120
LOADED_LIMIT = feel_dnsq.PHASE_LIMIT + 60
# T-1096: the queue that the bulk copy adds to a query, over which the UDP
# flow is to have a lane of its own.
OVER_MS = 150.0
LOOKUP = "lab.test"


class Setup(Exception):
    """A part of the row that could not start, and why."""


def wait(test, limit, what):
    deadline = time.monotonic() + limit
    while not test():
        if time.monotonic() > deadline:
            raise Setup(f"{what} within {limit} s")
        time.sleep(0.1)


def answered(port):
    """True when a DNS server of this host answers a query on `port`. A
    port with nothing on it yet refuses the datagram (ECONNREFUSED on a
    connected socket): that is no answer, not a fault of the row."""
    try:
        with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as s:
            s.settimeout(1.0)
            s.connect(("127.0.0.1", port))
            return feel_dnsq.ask(feel_dnsq.Datagrams(s), 9, f"probe.{LOOKUP}", 1.0) is not None
    except OSError:
        return False


def free_udp_port():
    with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


def server(bench):
    """The DNS server, started and answering: dnsmasq, else the stand-in.
    Returns its name."""
    port = free_udp_port()
    bench.dns_port = port
    program = shutil.which("dnsmasq") or ("/usr/sbin/dnsmasq" if os.path.exists("/usr/sbin/dnsmasq") else None)
    candidates = []
    if program:
        argv = [program, "--no-daemon", "--port", str(port), "--listen-address=127.0.0.1", "--bind-interfaces",
                "--no-resolv", "--no-hosts", "--conf-file=/dev/null", "--pid-file=", "--cache-size=0",
                f"--address=/{LOOKUP}/192.0.2.1"]
        # As root dnsmasq drops to a user of its own, which cannot read the run's files.
        candidates.append(("dnsmasq", argv + (["--user=root"] if os.getuid() == 0 else [])))
    candidates.append(("stand-in", [sys.executable, "-I", str(HERE / "feel_dnsq.py"), "serve", str(port)]))
    for name, argv in candidates:
        child = bench.spawn(argv, bench.work / f"dns-server-{name}.log")
        deadline = time.monotonic() + 10
        while time.monotonic() < deadline and child.poll() is None and not answered(port):
            time.sleep(0.2)
        if child.poll() is None and answered(port):
            return name
        if child.poll() is None:
            child.terminate()
    raise Setup("no DNS server answered on the loopback")


def start(bench):
    """The DNS server and a node of the role for it, in a pair of its own
    (a node's only TARGET is its udp: one). Sets bench.dns_pair and
    bench.dns_kind."""
    bench.dns_kind = server(bench)
    bench.dns_pair = f"feeldns{os.getpid()}"
    env = relay_env(bench)
    paired = subprocess.run([bench.podssh, "relay", "pair", bench.dns_pair], stdin=subprocess.DEVNULL, env=env,
                            capture_output=True, text=True, timeout=SETUP_LIMIT, check=False)
    if paired.returncode != 0:
        raise Setup(f"relay pair for the DNS node: exit {paired.returncode}")
    log = bench.work / "dns-node.log"
    bench.spawn([bench.podssh, "node", bench.dns_pair, f"udp:127.0.0.1:{bench.dns_port}"], log, env)
    wait(lambda: "serving" in log.read_text(errors="replace"), SETUP_LIMIT, "the DNS node said no 'serving'")


def relay_env(bench):
    """The role's address, which the loopback's name resolves to."""
    return bench.env(PODSSH_RELAY=f"relay-a.test:{bench.role_port}", PODSSH_RELAY_ADDR="relay-a.test=127.0.0.1")


class Bulk:
    """The bulk copy: bytes counted as they come, and stopped at the end."""

    def __init__(self, bench, env, err):
        flags, dest, _ = bench.road("node")
        script = f"while :; do head -c {BULK} /dev/zero || exit 0; done"
        argv = [bench.podssh, "ssh"] + flags + bench.common(bench.work / "known_hosts.dns") + [dest, script]
        self.err = open(err, "ab")
        self.proc = subprocess.Popen(argv, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=self.err,
                                     env=env)
        self.total, self.first, self.began = 0, None, time.monotonic()
        self.thread = threading.Thread(target=self.read, daemon=True)
        self.thread.start()

    def read(self):
        while True:
            data = self.proc.stdout.read1(65536)
            if not data:
                return
            self.total += len(data)
            if self.first is None:
                self.first = time.monotonic()

    def stop(self):
        self.proc.terminate()
        try:
            self.proc.wait(15)
        except subprocess.TimeoutExpired:
            self.proc.kill()
            self.proc.wait()
        self.thread.join(5)
        self.err.close()


def ramp(shape):
    """Seconds for the bulk copy to fill the link's queue, 5 at least."""
    if shape == "none":
        return 5.0
    _delay, rate, queue, _loss = feel_netem.link(shape)
    return min(20.0, max(5.0, queue / rate + 2))


def measure(bench, shape):
    """The cell's document: both phases, the bulk copy's bytes, or an `error`."""
    work = bench.work / f"dns-{shape}"
    work.mkdir()
    idle_done, go, result = work / "idle-done", work / "go", work / "result.json"
    env = relay_env(bench)
    prog = " ".join(shlex.quote(p) for p in (sys.executable, "-I", str(HERE / "feel_dnsq.py"), "query", "--out",
                                             str(result), "--idle-done", str(idle_done), "--go", str(go),
                                             "--queries", str(bench.dns_queries)))
    err = bench.out / f"dns.{shape}.err"
    doc = {"schema": 1, "server": bench.dns_kind, "queries": bench.dns_queries, "bulk": f"{BULK} bytes a copy, repeated"}
    with open(err, "ab") as sink:
        pipe = subprocess.Popen([bench.podssh, "pipe", f"exec:{prog}", f"udp:node:{bench.dns_pair}"],
                                stdin=subprocess.DEVNULL, stdout=sink, stderr=sink, env=env)
    bulk = None
    try:
        wait(lambda: idle_done.exists() or pipe.poll() is not None, IDLE_LIMIT, "no end of the idle queries")
        if not idle_done.exists():
            return {**doc, **read(result), "error": f"podssh pipe exit {pipe.returncode} before the idle queries ended"}
        bulk = Bulk(bench, env, err)
        wait(lambda: bulk.first is not None or bulk.proc.poll() is not None, FIRST_BYTE_LIMIT, "no bulk byte")
        if bulk.first is None:
            return {**doc, "error": f"the bulk copy ended with no byte (exit {bulk.proc.returncode})"}
        time.sleep(ramp(shape))
        before = bulk.total
        began = time.monotonic()
        go.touch()
        wait(lambda: result.exists() or pipe.poll() is not None, LOADED_LIMIT, "no end of the loaded queries")
        seconds = time.monotonic() - began
        doc.update(read(result))
        carried = bulk.total - before
        doc["bulk_mib_s"] = round(carried / 1048576 / seconds, 2) if seconds > 0 else None
        if carried == 0:
            doc["error"] = "the bulk copy carried no byte while the queries ran"
        elif bulk.proc.poll() is not None:
            doc["error"] = f"the bulk copy ended during the queries (exit {bulk.proc.returncode})"
        return doc
    except (Setup, OSError) as e:
        return {**doc, **read(result), "error": str(e)}
    finally:
        if bulk:
            bulk.stop()
        pipe.terminate()
        try:
            pipe.wait(15)
        except subprocess.TimeoutExpired:
            pipe.kill()
            pipe.wait()


def read(path):
    try:
        with open(path, encoding="utf-8") as f:
            return json.load(f)
    except (OSError, ValueError):
        return {}


def verdicts(shape, doc):
    """The lines of one cell, `VERDICT ID TEXT` as scripts/interop-lib.sh
    writes them, with `over` for a finding past OVER_MS (a figure, not a
    broken check) and FAIL for a cell that did not measure."""
    idle, loaded = doc.get("idle") or {}, doc.get("loaded") or {}
    if doc.get("error") or "p50_ms" not in idle or "p50_ms" not in loaded:
        return [f"FAIL  dns.{shape} {doc.get('error') or 'no figures'}"]
    excess = loaded["p99_ms"] - idle["p50_ms"]
    rate = doc.get("bulk_mib_s")
    text = (f"p50 {loaded['p50_ms']:.0f} ms, p99 {loaded['p99_ms']:.0f} ms, lost {loaded['lost']} of "
            f"{loaded['sent']}; idle p50 {idle['p50_ms']:.0f} ms, p99 {idle['p99_ms']:.0f} ms, lost "
            f"{idle['lost']} of {idle['sent']}; the bulk copy {rate} MiB/s; p99 over idle p50 {excess:.0f} ms")
    verdict = "ok   " if excess <= OVER_MS and loaded["lost"] == 0 else "over "
    return [f"{verdict} dns.{shape}.loaded {text}"]


def run(bench, links, shape):
    """One cell: the loopback shaped for the role's port alone (the
    sshd's and the DNS server's own legs stay as they are), the cell, the
    ports back as the other roads want them. Returns (exit, note)."""
    links.shape(shape, [bench.role_port])
    try:
        doc = measure(bench, shape)
    finally:
        links.shape(shape, bench.ports())
    with open(bench.out / f"dns.{shape}.json", "w", encoding="utf-8") as f:
        json.dump(doc, f, indent=1)
        f.write("\n")
    lines = verdicts(shape, doc)
    with open(bench.out / "dns.verdicts.txt", "a", encoding="utf-8") as f:
        f.write("\n".join(lines) + "\n")
    for line in lines:
        print(line, flush=True)
    return (0 if not doc.get("error") else 1), lines[0][:200]
