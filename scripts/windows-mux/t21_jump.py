"""Thirty machines, each behind a jump over a dial program of its own: one process of podssh and the dial
programs, no console host and no window; what they cost, and how fast they come up.

JUMP_TEST is the absolute path of the jump_exec test executable (cargo test --no-run), the carrier that lets
anybody in. NETDELAY, if set, is scripts/bench-warm's netdelay.exe: then it is the dial program, the line has
JUMP_RTT ms (285), and it stands still for each of JUMP_STILL seconds ("20") under a command and an upload.
"""
import ctypes
import json
import os
import shutil
import socket
import statistics
import subprocess
import sys
import threading
import time
from pathlib import Path

import win32
from lab import free_port, main, until

COUNT = 30
# What podssh may take beside the dial programs, in MiB.
MOST = 60


def windows(pids):
    """The visible windows of these processes."""
    user32, found = ctypes.WinDLL("user32"), []
    call = ctypes.WINFUNCTYPE(ctypes.c_bool, ctypes.c_void_p, ctypes.c_void_p)

    def one(handle, _):
        pid = ctypes.c_ulong()
        user32.GetWindowThreadProcessId(ctypes.c_void_p(handle), ctypes.byref(pid))
        if pid.value in pids and user32.IsWindowVisible(ctypes.c_void_p(handle)):
            found.append(pid.value)
        return True

    user32.EnumWindows(call(one), None)
    return found


class Line:
    """The delaying forwarder in front of the carrier, and of the server itself for a plain login."""

    def __init__(self, lab, carrier):
        # A path with a space, as a program of a user has.
        folder = Path(lab.dir, "a way")
        folder.mkdir()
        self.exe = str(folder / "way.exe").replace("\\", "/")
        shutil.copyfile(os.environ["NETDELAY"], self.exe)
        control, self.hop, self.plain = free_port(), free_port(), free_port()
        self.proc = lab.popen([self.exe, "serve", "127.0.0.1:%d" % control,
                               "hop=127.0.0.1:%d=127.0.0.1:%d" % (self.hop, carrier),
                               "plain=127.0.0.1:%d=127.0.0.1:%d" % (self.plain, lab.port)],
                              stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        lab.job.add(self.proc)
        self.rtt = float(os.environ.get("JUMP_RTT", "285"))
        for _ in range(100):
            try:
                self.talk = socket.create_connection(("127.0.0.1", control), 5)
                break
            except OSError:
                time.sleep(0.05)
        self.lines = self.talk.makefile("r")
        for route in ("hop", "plain"):
            self.tell("set %s %f 0" % (route, self.rtt / 2))

    def tell(self, words):
        self.talk.sendall((words + "\n").encode())
        answer = json.loads(self.lines.readline())
        if "error" in answer:
            raise RuntimeError(answer["error"])


def beside(lab, report, line, mux):
    """A warm command through the jump and over a plain login on the same line, in turn."""
    lab.hosts.append("plain")
    mux("add", "plain", "--host-key", lab.dir + "/host.pub", "--", "-F", "none", "-i", lab.dir + "/key",
        "-o", 'ProxyCommand=exec:"%s" pipe 127.0.0.1:%d' % (line.exe, line.plain), lab.user + "@machine")
    mux("start", "plain", "--wait", "30")
    took = {"m0": [], "plain": []}
    for _ in range(25):
        for name, runs in took.items():
            run = lab.exec("echo ok", name)
            runs.append(1000 * run.secs if run.rc == 0 else 1e9)
    jump, plain = (statistics.median(runs[5:]) for runs in (took["m0"], took["plain"]))
    report.check(jump < plain + line.rtt / 2, "no round trip more than a plain login",
                 "%.0f ms, plain %.0f ms, the line %.0f ms" % (jump, plain, line.rtt))


def still(lab, report, line, seconds):
    """The line stands still under a command that prints, one that reads, and for new connections."""
    talks, out = lab.dir + "/talks-%d" % seconds, {}
    count = int(seconds) + 15
    python = sys.executable.replace("\\", "/")
    say = '"%s" -u -c "import time; open(r\'%s\',\'a\').write(\'x\'); [(print(i), time.sleep(1)) for i in range(%d)]"'
    eat = '"%s" -c "import sys; print(len(sys.stdin.buffer.read()))"' % python
    data = bytes(24 << 20)
    jobs = [threading.Thread(target=lambda: out.update(say=lab.exec(say % (python, talks, count), "m0", limit=seconds + 400))),
            threading.Thread(target=lambda: out.update(eat=lab.exec(eat, "m1", data, limit=seconds + 400)))]
    [job.start() for job in jobs]
    until(lambda: os.path.exists(talks), 30)
    time.sleep(2)
    line.tell("freeze hop %d all" % seconds)
    [job.join() for job in jobs]
    want = [str(i) for i in range(count)]
    got = out["say"].out.decode().split()
    report.check(out["say"].rc == 0 and got == want and Path(talks).read_text() == "x",
                 "a command goes on after %d s of a line that stands still" % seconds, "%r" % out["say"])
    report.check(out["eat"].rc == 0 and out["eat"].out.split() == [str(len(data)).encode()],
                 "so does an upload", "%r" % out["eat"])


def body(lab, report):
    lab.env["JUMP_LAB"] = lab.dir
    carrier = lab.popen([os.environ["JUMP_TEST"], "--ignored", "--exact", "lab_carrier"], stdin=subprocess.PIPE,
                        stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)

    def mux(*words, limit=90):
        return lab.run([lab.exe, "mux", "--home", lab.home, *words], limit=limit)

    try:
        ready = Path(lab.dir, "carrier")
        if not until(ready.exists, 15):
            raise RuntimeError("carrier did not start")
        port, line = int(ready.read_text()), None
        if os.environ.get("NETDELAY"):
            line = Line(lab, port)
            program = 'exec:"%s" pipe 127.0.0.1:%d' % (line.exe, line.hop)
        else:
            program = 'exec:"%s" -I -S "%s/dial.py" 127.0.0.1 %d "%s"' % (
                sys.executable.replace("\\", "/"), lab.dir, port, lab.dials)
        names = ["m%d" % n for n in range(COUNT)]
        lab.hosts += names
        for name in names:
            run = mux("add", name, "--host-key", lab.dir + "/host.pub", "--", "-F", "none", "-i", lab.dir + "/key",
                      "-J", "user@hop", "--jump-proxy", program, "--dial-env", "CODEX_HOME=" + lab.dir, "--jump-login",
                      "none", "--jump-host-key", "any", "-p", str(lab.port), lab.user + "@127.0.0.1")
            if run.rc:
                raise RuntimeError("add failed: %r" % run)
        for again in range(3):
            run = mux("start", "--all", "--processes", "solo", "--wait", "80")
            report.check(run.rc == 0, "all %d are up" % COUNT, "%.1f s" % run.secs)
            if again < 2:
                mux("stop", "--all")
                until(lambda: not lab.daemons(), 10)
        parents = set(lab.daemons())
        kids = [(pid, exe.lower()) for parent in parents for pid, exe in win32.children(parent)]
        own = os.path.basename(line.exe if line else sys.executable).lower()
        dials = {pid for pid, exe in kids if exe == own}
        extra = [exe for pid, exe in kids if pid not in dials]
        extra += [exe for dial in dials for _, exe in win32.children(dial)]
        report.check(len(parents) == 1 and len(dials) == COUNT and not extra,
                     "one process, its dial programs, and nothing else", "%d, %d, %s" % (len(parents), len(dials), extra))
        time.sleep(5)
        memory = sum(win32.usage(pid)["private"] for pid in parents)
        report.check(memory <= MOST, "the memory beside the dial programs",
                     "%.1f MiB private, the dial programs %.1f" % (memory, sum(win32.usage(pid)["private"] for pid in dials)))
        report.check(not windows(parents | dials), "no window")
        runs = [lab.exec("echo ok", names[n % 5]) for n in range(20)]
        report.check(all(run.rc == 0 for run in runs), "warm commands",
                     "median %.0f ms" % (1000 * statistics.median(run.secs for run in runs[5:])))
        if line:
            beside(lab, report, line, mux)
            for seconds in os.environ.get("JUMP_STILL", "20").split():
                still(lab, report, line, int(seconds))
    finally:
        mux("stop", "--all")
        carrier.stdin.close()
        try:
            carrier.wait(10)
        except subprocess.TimeoutExpired:
            carrier.kill()
            carrier.wait(10)


if __name__ == "__main__":
    main("t21_jump", body, 1200)
