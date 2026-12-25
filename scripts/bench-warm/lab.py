"""The stand-in machines: one stock sshd of this user and one delayed route for each program, so that no program disturbs another."""

import json
import os
import shutil
import signal
import socket
import subprocess
import threading
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
KEEP = ("PATH", "HOME", "USER", "LOGNAME", "LANG", "TERM", "TMPDIR", "SYSTEMROOT", "TEMP", "TMP", "USERPROFILE", "APPDATA", "LOCALAPPDATA",
        "PROGRAMDATA", "COMSPEC", "PATHEXT", "WINDIR", "USERNAME", "GOPATH", "GOCACHE")


def clean_env(**more):
    """No proxy, agent or setting of the caller reaches a program under test."""
    env = {k: v for k, v in os.environ.items() if k.upper() in KEEP}
    env.update({k: str(v) for k, v in more.items()})
    return env


def free_port():
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


def proc_table():
    """pid -> (parent, words of the command line) of this user's processes. Linux only."""
    out = {}
    for d in Path("/proc").iterdir():
        if d.name.isdigit():
            try:
                stat = (d / "stat").read_text()
                rest = stat.rsplit(")", 1)[1].split()
                if rest[0] != "Z":
                    out[int(d.name)] = (int(rest[1]), (d / "cmdline").read_bytes().decode("utf-8", "replace").strip("\0").split("\0"))
            except (OSError, IndexError):
                pass
    return out


def descendants(root, table=None):
    table = table or proc_table()
    found, todo = [], [root]
    while todo:
        up = todo.pop()
        for pid, (parent, _) in table.items():
            if parent == up:
                found.append(pid)
                todo.append(pid)
    return found


def kill(pids, sig=signal.SIGKILL if os.name == "posix" else signal.SIGTERM):
    for pid in pids:
        try:
            os.kill(pid, sig)
        except OSError:
            pass


class Lab:
    def __init__(self, work, names):
        self.work = Path(work)
        self.work.mkdir(parents=True, exist_ok=True)
        os.chmod(self.work, 0o700)
        self.names, self.procs = names, []
        self.netdelay = self.work / "netdelay"
        self.delay_ms = self.rate = 0
        self.route = {}
        self.sshd = {}
        self._control, self._one = None, threading.Lock()

    # ---- set-up

    def start(self):
        subprocess.run(["go", "build", "-o", str(self.netdelay), "."], cwd=HERE, check=True,
                       env=clean_env(CGO_ENABLED=0, GOFLAGS="-buildvcs=false"))
        self.key, host = self.work / "id", self.work / "hostkey"
        for k in (self.key, host):
            if not k.exists():
                subprocess.run(["ssh-keygen", "-q", "-t", "ed25519", "-N", "", "-C", "bench", "-f", str(k)], check=True)
        shutil.copy(str(self.key) + ".pub", self.work / "authorized_keys")
        self.known = self.work / "known_hosts"
        self.known.write_text("bench " + " ".join(Path(str(host) + ".pub").read_text().split()[:2]) + "\n")
        sftp = next((p for p in ("/usr/lib/openssh/sftp-server", "/usr/libexec/openssh/sftp-server", "/usr/lib/ssh/sftp-server")
                     if os.path.exists(p)), "internal-sftp")
        specs = []
        for name in self.names:
            port, front = free_port(), free_port()
            conf = self.work / f"sshd-{name}.conf"
            conf.write_text(f"""Port {port}
ListenAddress 127.0.0.1
HostKey {host}
AuthorizedKeysFile {self.work}/authorized_keys
PidFile {self.work}/sshd-{name}.pid
PasswordAuthentication no
KbdInteractiveAuthentication no
UsePAM no
StrictModes no
MaxSessions 10
ClientAliveInterval 0
Subsystem sftp {sftp}
""")
            log = open(self.work / f"sshd-{name}.log", "ab")
            sshd = shutil.which("sshd") or "/usr/sbin/sshd"
            p = subprocess.Popen([sshd, "-D", "-e", "-f", str(conf)], stdin=subprocess.DEVNULL, stdout=log, stderr=log, env=clean_env())
            self.procs.append(p)
            self.sshd[name], self.route[name] = (p, port), front
            specs.append(f"{name}=127.0.0.1:{front}=127.0.0.1:{port}")
        control = free_port()
        self.procs.append(subprocess.Popen([str(self.netdelay), "serve", f"127.0.0.1:{control}", *specs], stdin=subprocess.DEVNULL))
        for port in [control, *self.route.values(), *(p for _, p in self.sshd.values())]:
            self.wait_port(port)
        self._control = socket.create_connection(("127.0.0.1", control))
        self._lines = self._control.makefile("r")

    def wait_port(self, port):
        for _ in range(200):
            try:
                socket.create_connection(("127.0.0.1", port), 1).close()
                return
            except OSError:
                time.sleep(0.02)
        raise RuntimeError(f"nothing listens on {port}")

    def stop(self):
        for p, _ in self.sshd.values():
            kill(descendants(p.pid))
        for p in self.procs:
            p.kill()
            p.wait()

    # ---- the network

    def tell(self, *words):
        with self._one:  # lines that measure all programs at once ask from several threads
            self._control.sendall((" ".join(map(str, words)) + "\n").encode())
            answer = json.loads(self._lines.readline())
        if "error" in answer:
            raise RuntimeError(answer["error"])
        return answer

    def set_all(self, delay_ms, rate_mbit=0):
        self.delay_ms, self.rate = delay_ms, rate_mbit
        for name in self.names:
            self.tell("set", name, delay_ms, rate_mbit)

    @property
    def rtt(self):
        return 2 * self.delay_ms

    # ---- the far machine

    def end_sessions(self, name):
        """All SSH connections of this machine end, its listener stays."""
        table = proc_table()
        pids = descendants(self.sshd[name][0].pid, table)
        kill(pids)
        return len(pids)

    def selftest(self):
        return json.loads(subprocess.run([str(self.netdelay), "selftest"], capture_output=True, check=True, timeout=60).stdout)
