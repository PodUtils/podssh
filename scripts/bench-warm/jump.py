"""Linux, from the checkout: jump.py PODSSH JUMP_TEST [COUNT [ROUNDS]].
JUMP_TEST is the jump_exec executable from cargo test --no-run.
"""
import getpass
import json
import socket
import statistics
import subprocess
import sys
import tempfile
import time
from pathlib import Path

from lab import Lab, clean_env, descendants, free_port, proc_table


def measure(lab, front, exe, mode):
    root = lab.work / mode
    env = clean_env(HOME=lab.work, PODSSH_CACHE_DIR=lab.work / "cache")

    def mux(*words):
        run = subprocess.run([exe, "mux", "--home", root, *words], env=env, capture_output=True,
                             stdin=subprocess.DEVNULL, timeout=180)
        if run.returncode:
            raise RuntimeError(f"{mode} {words[0]} exit {run.returncode}")
        return run.stdout

    dial = f"{lab.netdelay} pipe 127.0.0.1:{front}"
    conf = lab.work / "config"
    conf.write_text(f"Host bench\n User user\n ProxyCommand {dial}\n UserKnownHostsFile {lab.known}\n"
                    " StrictHostKeyChecking yes\n BatchMode yes\n")
    try:
        for name, (_, port) in lab.sshd.items():
            if mode == "old":
                route = ["-o", f"ProxyCommand=exec:ssh -F {conf} -W 127.0.0.1:{port} bench"]
            else:
                route = ["-J", "user@bench", "--jump-login", "none", "--jump-host-key", "any",
                         "--jump-proxy", "exec:" + dial]
                if mode == "shared":
                    route.append("--share-carrier")
            mux("add", name, "--host-key", lab.work / "hostkey.pub", "--", "-F", "none", "-i", lab.key,
                *route, "-p", str(port), getpass.getuser() + "@127.0.0.1")
        start = time.monotonic()
        mux("start", "--all", "--wait", "150", "--processes", "one" if mode == "old" else "solo")
        elapsed = time.monotonic() - start
        status = json.loads(mux("status", "--json"))
        assert all(m["connected"] for m in status["machines"])
        # Prime the same five targets used for the timed commands.
        for name in (lab.names * 5)[:5]:
            mux("exec", name, "true")
        warm = []
        for name in (lab.names * 5)[:5]:
            before = time.monotonic()
            mux("exec", name, "true")
            warm.append(round((time.monotonic() - before) * 1000))
        table = proc_table()
        pids = [status["pid"], *descendants(status["pid"], table)]
        private = sum(int(line.split()[1]) for pid in pids for line in
                      Path(f"/proc/{pid}/smaps_rollup").read_text().splitlines()
                      if line.startswith(("Private_Clean:", "Private_Dirty:")))
        expected = {"old": 2 + 2 * len(lab.names), "jump": 1 + len(lab.names),
                    "shared": 1 + (len(lab.names) + 31) // 32}
        assert len(pids) == expected[mode], (mode, len(pids))
        assert statistics.median(warm) < 2 * 285, warm
        print(mode, "start s", round(elapsed, 2), "warm ms", warm, "median", statistics.median(warm),
              "processes", len(pids), "private MiB", round(private / 1024, 1), flush=True)
    finally:
        mux("stop", "--all")


def bench(work, exe, test, count="30", rounds="1"):
    lab = Lab(work, ["m%d" % n for n in range(int(count))])
    try:
        lab.start()
        (lab.work / "host").symlink_to(lab.work / "hostkey")
        carrier = subprocess.Popen([test, "--ignored", "--exact", "lab_carrier"], env=clean_env(JUMP_LAB=work),
                                   stdin=subprocess.PIPE, stdout=subprocess.DEVNULL)
        lab.procs.append(carrier)
        ready = lab.work / "carrier"
        until = time.monotonic() + 10
        while not ready.exists():
            if time.monotonic() > until or carrier.poll() is not None:
                raise RuntimeError("carrier did not start")
        control, front = free_port(), free_port()
        route = f"hop=127.0.0.1:{front}=127.0.0.1:{int(ready.read_text())}"
        lab.procs.append(subprocess.Popen([lab.netdelay, "serve", f"127.0.0.1:{control}", route]))
        lab.wait_port(control)
        with socket.create_connection(("127.0.0.1", control), 5) as conn:
            conn.sendall(b"set hop 142.5 0\n")
            assert "error" not in json.loads(conn.makefile().readline())
            modes = ["jump", "shared", "old"]
            for _ in range(int(rounds)):
                for mode in modes:
                    measure(lab, front, exe, mode)
                modes.append(modes.pop(0))
    finally:
        lab.stop()


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as directory:
        bench(directory, *sys.argv[1:])
