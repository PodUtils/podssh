"""One small adapter for each program. A line of the scoreboard knows only these methods; `None` or `no` means that the program has no such
function. Machines are named m1, m2, ... and all of one program lead to its own route."""

import json
import os
import shutil
import signal
import subprocess
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from lab import clean_env, kill, proc_table


def run(argv, env=None, limit=60, stdin=subprocess.DEVNULL, out=subprocess.PIPE):
    """(seconds, exit code or None at the limit, stdout, stderr). stderr is a file: a program that stays may keep it open."""
    import tempfile
    with tempfile.TemporaryFile() as err:
        t = time.perf_counter()
        p = subprocess.Popen(argv, stdin=stdin, stdout=out, stderr=err, env=env, close_fds=os.name == "nt")
        try:
            text, _ = p.communicate(timeout=limit)
            code = p.returncode
        except subprocess.TimeoutExpired:
            p.kill()
            text, _ = p.communicate()
            code = None
        took = time.perf_counter() - t
        err.seek(0)
        return took, code, text or b"", err.read().decode("utf-8", "replace").strip()


def spread(do, items):
    """Eight at a time: sshd drops logins at random from ten that are not done (MaxStartups)."""
    with ThreadPoolExecutor(8) as pool:
        return list(pool.map(do, items))


class Adapter:
    label = ""
    first_note = ""
    stock_note = "stock ssh cannot use it"
    tunnel_note = "no standing tunnel"
    restart_note = "no change of version while it runs"
    has_tty = True

    def __init__(self, lab, binary, name):
        self.lab, self.binary, self.name = lab, str(binary), name
        self.home = lab.work / name
        self.env = clean_env()
        self.children = []

    @property
    def port(self):
        return self.lab.route[self.name]

    def machines(self, n):
        return [f"m{i}" for i in range(1, n + 1)]

    def write_config(self, extra=""):
        self.home.mkdir(mode=0o700, exist_ok=True)
        self.config = self.home / "client_config"
        self.config.write_text(f"""Host m*
  HostName 127.0.0.1
  Port {self.port}
  User {os.environ.get('USER') or os.environ.get('LOGNAME') or __import__('getpass').getuser()}
  IdentityFile {self.lab.key}
  IdentitiesOnly yes
  UserKnownHostsFile {self.lab.known}
  HostKeyAlias bench
{extra}""")

    def ok(self, machine="m1", limit=30):
        return run(self.warm(machine, "true"), self.env, limit)[1] == 0

    def ready(self, machine="m1", limit=40):
        """Up, and at rest again: a line starts from the same state for each program."""
        end = time.time() + limit
        while time.time() < end:
            if self.ok(machine):
                time.sleep(0.7 + 3 * self.lab.rtt / 1000)
                return
            self.start(1)
        raise RuntimeError(f"{self.label} does not come up")

    # To be given by each program:
    def start(self, n): raise NotImplementedError          # n machines, connected
    def stop(self): raise NotImplementedError              # everything of this program ends
    def warm(self, machine, command, tty=False): raise NotImplementedError
    def stock(self, machine, command): return None         # stock ssh through the program
    def add_first(self, machine): return None              # with the program running: the call that makes a new machine known
    def cold(self, machine): return [self.warm(machine, "true")]  # with nothing running: the calls until the first answer
    def tunnel(self, far, near): return False              # a standing reverse tunnel
    def tunnel_off(self, far): pass
    def kill_program(self): kill(self.pids())
    def pids(self): return []
    def all_pids(self): return self.pids()                 # with a guard, if there is one
    def way_pids(self): return []                          # helpers that are the way to the machine, not the program
    def restart(self, binary): return None                 # change to another build; its exit code


class FastSSH(Adapter):
    label = "fastssh"

    def __init__(self, lab, binary, name="fastssh"):
        super().__init__(lab, binary, name)
        self.home.mkdir(mode=0o700, exist_ok=True)
        self.bin = lab.work / "fastssh-bin"
        self.bin.mkdir(exist_ok=True)
        self.exe = self.bin / "fastssh"
        self.install(binary)
        self.own = [str(self.exe), "--fastssh", "--home", str(self.home)]

    def install(self, binary):
        new = self.bin / "new"
        shutil.copy(binary, new)
        os.replace(new, self.exe)

    def add_words(self, machine):
        return [*self.own, "add", "--json", machine, "--user", os.environ.get("USER") or __import__("getpass").getuser(), "--identity",
                str(self.lab.key), "--known-hosts", str(self.lab.known), "--key-alias", "bench", "--command", str(self.lab.netdelay), "pipe",
                f"127.0.0.1:{self.port}"]

    def start(self, n):
        have = {h["name"] for h in json.loads((self.home / "hosts.json").read_text())["hosts"]} if (self.home / "hosts.json").exists() else set()
        for m in self.machines(n):
            if m not in have:
                run(self.add_words(m), self.env)
        for m in have - set(self.machines(max(n, 1))):
            run([*self.own, "remove", "--json", m], self.env)
        run([*self.own, "start", "--json"], self.env, out=subprocess.DEVNULL)
        end = time.time() + 60
        while time.time() < end:
            state = json.loads(run([*self.own, "status", "--json"], self.env)[2] or b"{}")
            if sum(m["connected"] for m in state.get("machines") or []) >= n:
                return
            time.sleep(0.05)

    def stop(self):
        run([*self.own, "stop", "--json"], self.env, 10)
        while left := self.pids(guard=True):  # the guard may start one more in between
            kill(left)
            time.sleep(0.05)

    def warm(self, machine, command, tty=False):
        return [*self.own, "ssh", *(["-tt"] if tty else []), machine, command]

    def stock(self, machine, command):
        return ["ssh", "-F", str(self.home / "ssh_config"), machine, command]

    def add_first(self, machine):
        return self.add_words(machine)

    def forget(self, machine):
        run([*self.own, "remove", "--json", machine], self.env)

    def tunnel(self, far, near):
        return run([*self.own, "tunnel", "add", "m1", str(far), str(near)], self.env)[1] == 0

    def tunnel_off(self, far):
        run([*self.own, "tunnel", "remove", "m1", str(far)], self.env)

    def pids(self, guard=False):
        return [pid for pid, (_, words) in proc_table().items()
                if str(self.home) in words and ("daemon" in words or guard and "guard" in words)]

    def all_pids(self):
        return self.pids(guard=True)

    def way_pids(self):
        return [pid for pid, (_, words) in proc_table().items() if words[1:] == ["pipe", f"127.0.0.1:{self.port}"]]

    def restart(self, binary):
        self.install(binary)
        return run([*self.own, "restart"], self.env, 120, out=subprocess.DEVNULL)[1]


class PodsshMain(Adapter):
    """`podssh mux` as it is on main: one master for each machine, and `podssh ssh -N -R` as the tunnel that lasts."""
    label = "podssh main"
    first_note = "each machine is a program of its own, so nothing runs before the first connection"

    def __init__(self, lab, binary, name="podssh"):
        super().__init__(lab, binary, name)
        self.write_config()
        self.env = clean_env(PODSSH_CACHE_DIR=self.home / "cache", XDG_CONFIG_HOME=self.home / "config")

    def begin(self, machine):
        return [self.binary, "mux", "start", "--direct", "-F", str(self.config), machine]

    def start(self, n):
        for _, code, _, err in spread(lambda m: run(self.begin(m), self.env, out=subprocess.DEVNULL), self.machines(n)):
            if code != 0:
                raise RuntimeError(f"podssh mux start: {code}: {err}")

    def stop(self):
        for p in self.children:
            p.kill()
            p.wait()
        self.children = []
        kill(self.pids())
        shutil.rmtree(self.home / "cache", ignore_errors=True)

    def warm(self, machine, command, tty=False):
        return [self.binary, "mux", "exec", *(["-t"] if tty else ["-n"] if command == "true" else []), machine, command]

    def stock(self, machine, command):
        text = run([self.binary, "mux", "check", machine], self.env)[2].decode().split("\t")
        return ["ssh", "-F", str(self.config), "-S", text[2].strip() if len(text) > 2 else "/nowhere", machine, command]

    def cold(self, machine):
        return [self.begin(machine), self.warm(machine, "true")]

    def tunnel(self, far, near):
        log = open(self.home / "tunnel.log", "ab")
        self.children.append(subprocess.Popen(
            [self.binary, "ssh", "--direct", "-F", str(self.config), "-N", "-R", f"127.0.0.1:{far}:127.0.0.1:{near}", "m1"],
            stdin=subprocess.DEVNULL, stdout=log, stderr=log, env=self.env))
        return True

    def tunnel_off(self, far):
        for p in self.children:
            p.send_signal(signal.SIGTERM)
            p.wait()
        self.children = []

    def kill_program(self):
        for p in self.children:
            p.kill()
            p.wait()
        self.children = []

    def pids(self):
        out = []
        for pid in proc_table():
            try:
                if os.readlink(f"/proc/{pid}/exe").split(" ")[0] == self.binary and str(self.home).encode() in Path(f"/proc/{pid}/environ").read_bytes():
                    out.append(pid)
            except OSError:
                pass
        return out


class ControlMaster(Adapter):
    """Stock OpenSSH with ControlMaster auto and ControlPersist yes: what everybody has."""
    label = "ControlMaster"
    first_note = "each machine is a process of its own"
    tunnel_note = "ssh -R ends with its connection"

    def __init__(self, lab, binary="ssh", name="master"):
        super().__init__(lab, binary, name)
        self.write_config(f"  ControlMaster auto\n  ControlPersist yes\n  ControlPath {self.home}/%n.sock\n")

    def start(self, n):
        spread(lambda m: run([self.binary, "-F", str(self.config), m, "true"], self.env), self.machines(n))

    def stop(self):
        kill(self.pids())
        for s in self.home.glob("*.sock"):
            s.unlink()

    def warm(self, machine, command, tty=False):
        return [self.binary, "-F", str(self.config), *(["-tt"] if tty else []), machine, command]

    def stock(self, machine, command):
        return self.warm(machine, command)

    def pids(self):
        return [pid for pid, (_, words) in proc_table().items() if words[0].startswith(f"ssh: {self.home}")]


class PodsshEngine(PodsshMain):
    """`podssh mux start|exec|check|stop --home DIR HOST` with no saved machines: one process for each host."""
    label = "podssh new"
    stock_note = "this build has no endpoint for stock ssh"
    tunnel_note = "this build has no standing tunnel on the engine"
    has_tty = False  # exec -t is refused with a home

    def __init__(self, lab, binary, name="engine"):
        super().__init__(lab, binary, name)
        self.state = self.home / "h"

    def mux(self, verb, *words):
        return [self.binary, "mux", *verb.split(), "--home", str(self.state), *words]

    def begin(self, machine):
        return self.mux("start", "--direct", "-F", str(self.config), machine)

    def warm(self, machine, command, tty=False):
        return self.mux("exec", *(["-t"] if tty else ["-n"] if command == "true" else []), machine, command)

    def stock(self, machine, command):
        return None

    def tunnel(self, far, near):
        return False

    def stop(self):
        kill(self.pids())
        shutil.rmtree(self.state, ignore_errors=True)


class PodsshHome(PodsshEngine):
    """A home of machines: add, guard, tunnels, restart, and one process for all of them."""
    first_note = ""

    def __init__(self, lab, binary, name="home"):
        super().__init__(lab, binary, name)
        self.source, self.binary = self.binary, str(self.home / "podssh")
        self.install(self.source)

    def install(self, binary):
        shutil.copy(binary, self.binary + ".new")
        os.replace(self.binary + ".new", self.binary)

    def add_first(self, machine):
        key = " ".join(self.lab.known.read_text().split()[1:3])
        return self.mux("add", machine, "--json", "--host-key", key, "--alias", "bench", "--", "--direct", "-F", str(self.config), machine)

    def status(self):
        return json.loads(run(self.mux("status", "--json"), self.env)[2] or b"{}").get("machines") or []

    def start(self, n):
        have = {m["name"] for m in self.status()}
        for m in self.machines(n):
            if m not in have:
                run(self.add_first(m), self.env)
        run(self.mux("start", "--all", "--json"), self.env)
        end = time.time() + 60
        while time.time() < end and sum(bool(m["connected"]) for m in self.status()) < n:
            time.sleep(0.05)

    def stop(self):
        run(self.mux("stop", "--all", "--json"), self.env, 20)
        while left := self.pids():
            kill(left)
            time.sleep(0.05)

    def forget(self, machine):
        run(self.mux("remove", machine, "--json"), self.env)

    def cold(self, machine):
        return [self.mux("start", "--all", "--json"), self.warm(machine, "true")]

    def stock(self, machine, command):
        block = self.home / f"stock-{machine}"
        if not block.exists():
            block.write_bytes(run(self.mux("ssh-config", machine), self.env)[2])
        return ["ssh", "-F", str(block), machine, command]

    def tunnel(self, far, near):
        return run(self.mux("tunnel add", "m1", "-R", f"127.0.0.1:{far}:127.0.0.1:{near}"), self.env)[1] == 0

    def tunnel_off(self, far):
        run(self.mux("tunnel remove", "m1", "-R", str(far)), self.env)

    def kill_program(self):
        """The machine's process, not the guard: as for fastssh."""
        kill(pid for pid in self.pids() if "guard" not in proc_table().get(pid, (0, []))[1])

    def restart(self, binary):
        self.install(binary)
        return run(self.mux("restart", "--json"), self.env, 120)[1]


class Given(Adapter):
    """A program that runs already, on a machine that is real. It is only called: never started, stopped, killed or changed."""
    stock_note = "no --given-stock was given for it"

    def __init__(self, label, words, stock_words=None):
        self.label = self.name = label
        self.words, self.stock_words, self.env = words, stock_words, None

    def ready(self, machine="m1", limit=40):
        if not self.ok():
            raise RuntimeError(f"{self.label} gave no answer to `true`; it is not started from here")

    def start(self, n): pass
    def stop(self): pass
    def warm(self, machine, command, tty=False): return [*self.words, command]
    def stock(self, machine, command): return [*self.stock_words, command] if self.stock_words else None
    def kill_program(self): raise RuntimeError("not on a program that runs for somebody")
