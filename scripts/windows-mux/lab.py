"""One lab for a test: a folder with a copy of the .exe under a name of its own (so each
process of it is known by its path), throwaway keys, a private stock sshd on a loopback
port, and the calls of `podssh mux`. Nothing outside the folder is touched."""
import json
import os
import shutil
import socket
import subprocess
import sys
import tempfile
import threading
import time

import win32

HERE = os.path.dirname(os.path.abspath(__file__))
NO_WINDOW = win32.CREATE_NO_WINDOW


def find_sshd():
    """A stock sshd with its sshd-session: any user may run it for logins of itself."""
    given = os.environ.get("PODSSH_TEST_SSHD")
    base = os.environ.get("ProgramFiles", r"C:\Program Files")
    found = [given] if given else sorted(
        (os.path.join(base, d, "sshd.exe") for d in os.listdir(base) if d.lower().startswith("openssh")), reverse=True)
    found.append(os.path.join(os.environ["SystemRoot"], "System32", "OpenSSH", "sshd.exe"))
    for path in found:
        if os.path.exists(path):
            return path
    raise SystemExit("no sshd.exe here: name one with PODSSH_TEST_SSHD")


def free_port():
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


class Run:
    """A finished run: its code, its bytes, its time, and its --result where one was asked."""

    def __init__(self, rc, out, err, secs, result=None):
        self.rc, self.out, self.err, self.secs, self.result = rc, out, err, secs, result

    def __repr__(self):
        return "rc=%s %.2fs out=%r err=%r result=%s" % (self.rc, self.secs, self.out[-200:], self.err[-500:], self.result)


class Lab:
    def __init__(self, exe, name="t"):
        self.dir = tempfile.mkdtemp(prefix="podssh-lab-%s-" % name, dir=os.environ.get("PODSSH_TEST_DIR")).replace("\\", "/")
        free, least = shutil.disk_usage(self.dir).free / 1e9, float(os.environ.get("PODSSH_TEST_FREE_GB", "10"))
        if free < least:  # a full disk gives short files and strange ends
            os.rmdir(self.dir)
            raise SystemExit("only %.0f GB are free, less than %.0f (PODSSH_TEST_FREE_GB)" % (free, least))
        self.exe = "%s/podssh-%s.exe" % (self.dir, os.path.basename(self.dir)[-8:])
        shutil.copyfile(exe, self.exe)
        shutil.copyfile(HERE + "/dial.py", self.dir + "/dial.py")
        self.home = self.dir + "/home"
        self.dials, self.mode_file = self.dir + "/dials.log", self.dir + "/mode"
        self.user = os.environ.get("USERNAME", "agent")
        self.env = dict(os.environ, PODSSH_CACHE_DIR=self.dir + "/cache")
        self.born = win32.look(os.getpid())[1]
        self.job = win32.Job(win32.KILL_ON_CLOSE | win32.BREAKAWAY_OK)
        self.sshd = None
        self.hosts = []
        self.counter = 0
        self.lock = threading.Lock()
        self.mode("good")
        far = os.environ.get("PODSSH_TEST_FAR")  # the folder of another lab, whose sshd serves this one too
        if far:
            for name in ("key", "pins", "user", "port"):
                shutil.copyfile("%s/%s" % (far, name), "%s/%s" % (self.dir, name))
            with open(self.dir + "/user") as user, open(self.dir + "/port") as port:
                self.user, self.port = user.read(), int(port.read())
            return
        self.sshd_exe, self.port = find_sshd(), free_port()
        for name, value in (("user", self.user), ("port", self.port)):
            with open("%s/%s" % (self.dir, name), "w") as f:
                f.write(str(value))
        self._keys()
        self.serve()

    def _keys(self):
        keygen = os.path.join(os.path.dirname(self.sshd_exe), "ssh-keygen.exe")
        for name in ("host", "key"):
            subprocess.run([keygen, "-q", "-t", "ed25519", "-N", "", "-C", "test", "-f", "%s/%s" % (self.dir, name)],
                           check=True, timeout=20, creationflags=NO_WINDOW, stdin=subprocess.DEVNULL)
        with open(self.dir + "/host.pub") as f:
            pub = " ".join(f.read().split()[:2])
        with open(self.dir + "/pins", "w", newline="\n") as f:
            f.write("lab %s\n" % pub)
        shutil.copyfile(self.dir + "/key.pub", self.dir + "/auth")

    def serve(self, max_sessions=100):
        """The far side: a stock sshd, in a job that ends with this program."""
        d = self.dir
        with open(d + "/sshd.conf", "w", newline="\n") as f:
            f.write("Port %d\nListenAddress 127.0.0.1\nHostKey %s/host\nAuthorizedKeysFile %s/auth\nPidFile %s/sshd.pid\n"
                    "StrictModes no\nPasswordAuthentication no\nMaxSessions %d\nMaxStartups 100\nLogLevel INFO\n"
                    "UseDNS no\nPerSourcePenalties no\nSubsystem sftp internal-sftp\n" % (self.port, d, d, d, max_sessions))
        # Its log goes nowhere: one that nobody reads in time makes this sshd stand still, and one of -E is closed to us.
        self.sshd = subprocess.Popen([self.sshd_exe, "-D", "-e", "-f", d + "/sshd.conf"],
                                     stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
                                     creationflags=NO_WINDOW, cwd=d)
        self.job.add(self.sshd)
        until = time.time() + 20
        while time.time() < until:
            try:
                # Read its greeting: a stock sshd that is left before it stands still for the next one.
                with socket.create_connection(("127.0.0.1", self.port), 1) as s:
                    s.settimeout(5)
                    if s.recv(4) == b"SSH-":
                        return
            except OSError:
                time.sleep(0.05)
        raise SystemExit("the test's sshd did not start in %s" % d)

    def again(self, max_sessions):
        """Another server in the place of the one whose job was closed."""
        self.job = win32.Job(win32.KILL_ON_CLOSE | win32.BREAKAWAY_OK)
        self.serve(max_sessions)

    def mode(self, word):
        with open(self.mode_file, "w") as f:
            f.write(word)

    def host(self, n=0):
        return "%s@m%d" % (self.user, n)

    def start_args(self, host, extra=()):
        proxy = 'ProxyCommand=exec:"%s" -I -S "%s/dial.py" 127.0.0.1 %d "%s" "%s"' % (
            sys.executable.replace("\\", "/"), self.dir, self.port, self.dials, self.mode_file)
        return [self.exe, "mux", "start", "--home", self.home, "-F", "none", "-i", self.dir + "/key",
                "-o", "BatchMode=yes", "-o", proxy, "-o", "StrictHostKeyChecking=yes", "-o", "GlobalKnownHostsFile=none",
                "-o", 'UserKnownHostsFile="%s/pins"' % self.dir, "-o", "HostKeyAlias=lab", *extra, host]

    def popen(self, args, **more):
        more.setdefault("stdin", subprocess.DEVNULL)
        more.setdefault("stdout", subprocess.PIPE)
        more.setdefault("stderr", subprocess.PIPE)
        more.setdefault("creationflags", NO_WINDOW)
        return subprocess.Popen(args, env=self.env, cwd=self.dir, **more)

    def run(self, args, data=None, limit=60, **more):
        t = time.perf_counter()
        if data is not None:
            more["stdin"] = subprocess.PIPE
        p = self.popen(args, **more)
        try:
            out, err = p.communicate(data, timeout=limit)
        except subprocess.TimeoutExpired:
            p.kill()
            try:
                out, err = p.communicate(timeout=3)
            except subprocess.TimeoutExpired:  # what it started holds the pipes
                out, err = b"", b"?"
            return Run("timeout", out or b"", err or b"", time.perf_counter() - t)
        return Run(p.returncode, out or b"", err or b"", time.perf_counter() - t)

    def start(self, host=None, extra=(), limit=60):
        host = host or self.host()
        if host not in self.hosts:
            self.hosts.append(host)
        return self.run(self.start_args(host, extra), limit=limit)

    def exec_args(self, command, host=None, result=None, extra=()):
        more = ["--result", result] if result else []
        return [self.exe, "mux", "exec", "--home", self.home, *more, *extra, host or self.host(), command]

    def exec(self, command, host=None, data=None, limit=60, extra=(), **more):
        with self.lock:
            self.counter += 1
            file = "%s/r%d.json" % (self.dir, self.counter)
        run = self.run(self.exec_args(command, host, file, extra), data, limit, **more)
        try:
            with open(file, encoding="utf-8") as f:
                run.result = json.load(f)
            os.remove(file)
        except OSError:
            pass
        return run

    def ask(self, word, host=None, limit=70):
        return self.run([self.exe, "mux", word, "--home", self.home, host or self.host()], limit=limit)

    def pid(self, host=None):
        run = self.ask("check", host)
        parts = run.out.split()
        return int(parts[1]) if run.rc == 0 and len(parts) > 1 else None

    def daemons(self):
        """{pid: start time} of each process of this lab's own .exe."""
        return win32.of_image(self.exe)

    def dial_pids(self):
        try:
            with open(self.dials) as f:
                return [int(line) for line in f.read().split()]
        except OSError:
            return []

    def dials_alive(self, pids=None):
        """(pid, start) of each dial program of this lab, or of `pids`, that still runs."""
        found = []
        for pid in set(self.dial_pids()) if pids is None else pids:
            seen = win32.look(pid)
            if seen and seen[0].lower() == sys.executable.lower() and seen[1] >= self.born:
                found.append((pid, seen[1]))
        return found

    def logins(self):
        """How many dials there were: one for each login."""
        return len(self.dial_pids())

    def close(self, keep=False):
        for host in self.hosts:
            self.ask("stop", host, limit=20)
        until(lambda: not self.daemons(), 5)
        for pid, start in self.daemons().items():
            win32.kill(pid, start, self.exe)
        for pid, start in self.dials_alive():
            win32.kill(pid, start, sys.executable)
        self.job.close()
        if self.sshd:
            self.sshd.wait(10)
        if not keep:
            for _ in range(20):
                shutil.rmtree(self.dir, ignore_errors=True)
                if not os.path.exists(self.dir):
                    break
                time.sleep(0.2)


def until(true, limit, step=0.02):
    """Wait until `true()`; its last value."""
    end = time.time() + limit
    while True:
        value = true()
        if value or time.time() > end:
            return value
        time.sleep(step)


def together(n, work):
    """`work(i)` in n threads that begin at one moment; their results in order."""
    gate, out = threading.Barrier(n), [None] * n

    def one(i):
        gate.wait()
        try:
            out[i] = work(i)
        except Exception as e:  # a fault of one is shown, not lost
            out[i] = e

    threads = [threading.Thread(target=one, args=(i,), daemon=True) for i in range(n)]
    [t.start() for t in threads]
    [t.join() for t in threads]
    return out


class Report:
    """One line for each check; the exit code of the test."""

    def __init__(self, name):
        self.name, self.failed, self.said = name, 0, False

    def check(self, ok, what, detail=""):
        self.failed += not ok
        line = "%s %s: %s%s" % ("PASS" if ok else "FAIL", self.name, what, " (%s)" % detail if detail else "")
        print(line.encode("ascii", "replace").decode(), flush=True)
        return ok

    def note(self, what):
        print(("NOTE %s: %s" % (self.name, what)).encode("ascii", "replace").decode(), flush=True)


def main(name, body, limit, kind=None):
    """Run `body(lab, report)` within `limit` seconds: `python NAME.py PODSSH.EXE [--keep]`."""
    if len(sys.argv) < 2:
        raise SystemExit("usage: python %s.py PODSSH.EXE [--keep] [--out FILE]" % name)
    if "--out" in sys.argv:  # pythonw has no output
        sys.stdout = sys.stderr = open(sys.argv[sys.argv.index("--out") + 1], "w")
    report = Report(name)
    lab = (kind or Lab)(sys.argv[1], name)

    def over():
        print("FAIL %s: not done within %d s; its folder stays: %s" % (name, limit, lab.dir), flush=True)
        try:
            lab.close(keep=True)
        finally:
            os._exit(3)

    timer = threading.Timer(limit, over)
    timer.daemon = True
    timer.start()
    try:
        body(lab, report)
    finally:
        keep = "--keep" in sys.argv or report.failed > 0
        lab.close(keep)
        if keep:
            report.note("its folder stays: %s" % lab.dir)
    raise SystemExit(1 if report.failed else 0)
