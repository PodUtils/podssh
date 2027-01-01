"""A lab whose home holds many machines (`podssh mux --home DIR add NAME ...`), all of them on the
one sshd of the lab. One process has the machines, a guard starts it again."""
import json
import sys
import threading
import time

import win32
from lab import Lab, until


class Home(Lab):
    def key(self):
        with open(self.dir + "/pins") as f:
            return " ".join(f.read().split()[1:3])

    def words(self):
        """The words of `podssh ssh` for a machine: the way is the dial program of the tests."""
        way = 'ProxyCommand=exec:"%s" -I -S "%s/dial.py" 127.0.0.1 %d "%s" "%s"' % (
            sys.executable.replace("\\", "/"), self.dir, self.port, self.dials, self.mode_file)
        return ["-F", "none", "-i", self.dir + "/key", "-o", "BatchMode=yes", "-o", way, "%s@lab" % self.user]

    def ask_json(self, *words, limit=60, exe=None, **more):
        """(exit code, document) of `mux WORDS --json`, and the time it took."""
        run = self.run([exe or self.exe, "mux", "--json", "--home", self.home, *words], limit=limit, **more)
        try:
            value = json.loads(run.out)
        except ValueError:
            value = {"no document": repr(run)}
        return run.rc, value, run.secs

    def add(self, name, *flags):
        return self.ask_json("add", name, "--host-key", self.key(), *flags, "--", *self.words())

    def state(self, name=None):
        return self.ask_json("status", *([name] if name else []))[1]

    def machine(self, name):
        found = [m for m in self.state(name).get("machines", []) if m["name"] == name]
        return found[0] if found else {}

    def all_up(self, limit=40):
        """The state once each machine is up, else None."""
        def up():
            state = self.state()
            machines = state.get("machines", [])
            return state if machines and all(m["state"] == "up" for m in machines) else None
        return until(up, limit, 0.1)

    def pid_of_all(self):
        """The one process of the machines; the pid at the top of the status is the guard's."""
        pids = {m["pid"] for m in self.state().get("machines", []) if m["pid"]}
        return pids.pop() if len(pids) == 1 else None

    def guards(self):
        """{pid: start} of this home's other processes: the guard, where each caller has ended."""
        one = self.pid_of_all()
        return {pid: born for pid, born in self.daemons().items() if pid != one}

    def on(self, name, command, **more):
        return self.exec(command, name, **more)

    def dials_of(self, name):
        """(pid, start) of each dial program of one machine that still runs."""
        try:
            with open(self.dials + "-" + name) as f:
                pids = {int(line) for line in f.read().split()}
        except OSError:
            return []
        # Not by the file of all: forty programs write it at once, and a line can be lost.
        return self.dials_alive(pids)

    def end(self, pid):
        """TerminateProcess on a process of this home."""
        born = self.daemons().get(pid)
        return bool(born) and win32.kill(pid, born, self.exe)

    def log_text(self):
        try:
            with open(self.home + "/mux.log", encoding="utf-8", errors="replace") as f:
                return f.read()
        except OSError:
            return ""

    def close(self, keep=False):
        self.ask_json("stop", "--all", limit=30)
        super().close(keep)


class Stream:
    """Short commands one after another on some machines, each with a number that the far side
    writes down, until `stop`; then what went wrong."""

    def __init__(self, home, names, threads, file):
        self.home, self.file, self.runs, self.on = home, home.dir + "/" + file, {}, True

        def work(i):
            n = 0
            while self.on:
                word = "s%d-%d" % (i, n)
                try:
                    self.runs[word] = home.on(names[(i + n) % len(names)], "echo %s >> %s; echo %s" % (word, self.file, word))
                except OSError:  # the program file is being changed: this client never began
                    time.sleep(0.05)
                n += 1

        self.threads = [threading.Thread(target=work, args=(i,), daemon=True) for i in range(threads)]
        [t.start() for t in self.threads]

    def stop(self):
        """(how many, lost and said so, ran twice, untrue or other ends, the slowest in s)."""
        self.on = False
        [t.join() for t in self.threads]
        with open(self.file) as f:
            seen = f.read().split()
        twice = sorted({word for word in seen if seen.count(word) > 1}) if len(seen) != len(set(seen)) else []
        lost = [w for w, r in self.runs.items() if r.rc == 255 and r.result and r.result["lost"]]
        bad = ["%s %r" % (w, r) for w, r in self.runs.items()
               if w not in lost and (r.rc != 0 or r.out.decode().strip() != w or w not in seen)]
        return len(self.runs), len(lost), twice, bad, max(r.secs for r in self.runs.values())