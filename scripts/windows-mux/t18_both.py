"""A command that reads and writes much at the same time (#455): 3 and 64 MiB through a mirror, and one that
writes 5 MB before it reads its input. Neither side of the pipe waits for the other.

A stock sshd of Windows can stand still, with its whole connection, when the end of a command's input comes
while the command still writes: Git's ssh with no podssh stalled in 3 of 8 such copies of 64 MiB, and in none
of 11 where that end came last. So the large copy here ends its input once its output is whole.

The last row is the strict form, the end of the input at once: how many copies of 64 MiB stalled through a mux
and through Git's own ssh, in turns on one sshd, each with a connection of its own. A copy stalled when it had
not ended after 8 s with bytes still to come. It is a number and never a pass or a fail, because the ssh with
no podssh stalls too (T-1346). The place in sshd's code where it stands is not known. The strict form is a test
against the sshd of Linux: `the_end_of_the_input_does_not_stop_the_output` in `mux_engine.rs`."""
import os
import re
import subprocess
import sys
import threading
import time

from lab import main

# The `cat` of Git for Windows reads the pipe of a Windows sshd wrong, so the mirror is Python's.
MIRROR = "import shutil,sys\nshutil.copyfileobj(sys.stdin.buffer,sys.stdout.buffer,65536)\nsys.stdout.buffer.flush()\n"
FIRST = ("import sys\nsys.stdout.buffer.write(b'x'*5000000)\nsys.stdout.buffer.flush()\n"
         "n=len(sys.stdin.buffer.read())\nsys.stdout.buffer.write(b'%d'%n)\n")
COPIES, CUT = 10, 8
# No copy of the last row begins later than this after the start, so that the whole test ends in its limit.
LATEST, LIMIT = 160, 200


def far(lab, name, text):
    """The command that runs `text` as Python at the far side."""
    with open("%s/%s.py" % (lab.dir, name), "w") as f:
        f.write(text)
    with open("%s/%s.sh" % (lab.dir, name), "w", newline="\n") as f:
        f.write("exec '%s' -I -S %s/%s.py\n" % (sys.executable.replace("\\", "/"), lab.dir, name))
    return "sh %s/%s.sh" % (lab.dir, name)


def held(lab, command, data, limit):
    """`data` through `command`, whose input ends once as much came back: (code, output, seconds)."""
    began, out, whole = time.perf_counter(), bytearray(), threading.Event()
    p = lab.popen(lab.exec_args(command), stdin=subprocess.PIPE, stderr=subprocess.DEVNULL)

    def read():
        while piece := os.read(p.stdout.fileno(), 1 << 16):
            out.extend(piece)
            if len(out) >= len(data):
                whole.set()
        whole.set()

    def write():
        try:
            p.stdin.write(data)
            p.stdin.flush()
            whole.wait(limit)
            p.stdin.close()
        except OSError:  # it ended: its code says why
            pass

    threads = [threading.Thread(target=work, daemon=True) for work in (read, write)]
    [t.start() for t in threads]
    try:
        code = p.wait(limit)
    except subprocess.TimeoutExpired:
        p.kill()
        code = "no end within %d s" % limit
    threads[0].join(5)
    return code, bytes(out), time.perf_counter() - began


def sshd_version(lab):
    """What the far side says of itself; an sshd with no -V says it above its usage."""
    path = getattr(lab, "sshd_exe", None)
    if not path:
        return "the sshd of another lab"
    run = lab.run([path, "-V"], limit=10)
    said = re.search(rb"OpenSSH_[^\s,]+", run.err + run.out)
    return said.group().decode() if said else "an sshd that gives no version"


def strict(lab, report, command, data, began):
    """The row of the strict form: `data` both ways, and the end of the input right behind its last byte."""
    git = os.path.join(os.environ.get("ProgramFiles", r"C:\Program Files"), "Git", "usr", "bin", "ssh.exe")
    stock = [git, "-F", "none", "-i", lab.dir + "/key", "-p", str(lab.port), "-o", "BatchMode=yes",
             "-o", "StrictHostKeyChecking=yes", "-o", "GlobalKnownHostsFile=none", "-o", "HostKeyAlias=lab",
             "-o", "UserKnownHostsFile=pins", "%s@127.0.0.1" % lab.user, command]  # it runs in the lab's folder
    ways = {"the mux": [], "Git's ssh": []} if os.path.exists(git) else {"the mux": []}
    for n in range(1, COPIES + 1):
        for way, ends in ways.items():
            if time.perf_counter() - began > LATEST:
                break
            if way == "the mux":  # a mux of its own: one that stands still holds each later command of its host
                host = lab.host(n)
                start = lab.start(host, limit=10)
                run = lab.run(lab.exec_args(command, host), data, CUT) if start.rc == 0 else start
                lab.ask("stop", host, limit=5)
            else:
                run = lab.run(stock, data, CUT)
            short = len(data) - len(run.out)
            if run.rc == 0 and run.out == data:
                ends.append(None)
            elif run.rc == "timeout" and short > 0:
                ends.append(short)
            else:
                ends.append("rc %s, %d bytes short, %r" % (run.rc, short, run.err[-120:]))
    said = []
    for way, ends in ways.items():
        stalls = [e for e in ends if isinstance(e, int)]
        others = [e for e in ends if isinstance(e, str)]
        far_off = " (short by %d to %d KiB)" % (min(stalls) >> 10, max(stalls) >> 10) if stalls else ""
        said.append("%s stalled %d of %d%s%s" % (
            way, len(stalls), len(ends), far_off,
            ", and %d ended wrong: %s" % (len(others), "; ".join(sorted(set(others)))) if others else ""))
    if len(ways) == 1:
        said.append("not measured with Git's ssh, which is not at %s" % git)
    report.note("measured, no check: 64 MiB both ways, the end of the input at once, cut at %d s, %s: %s"
                % (CUT, sshd_version(lab), "; ".join(said)))


def body(lab, report):
    began = time.perf_counter()
    lab.start()
    mirror, first = far(lab, "mirror", MIRROR), far(lab, "first", FIRST)
    data = os.urandom(3 << 20)
    run = lab.exec(mirror, data=data, limit=60)
    report.check(run.rc == 0 and run.out == data, "3 MiB both ways at once", "rc %s, %.1f s" % (run.rc, run.secs))
    data = os.urandom(64 << 20)
    for n in range(5):
        code, out, secs = held(lab, mirror, data, 30)
        report.check(code == 0 and out == data, "64 MiB both ways at once, copy %d" % (n + 1),
                     "rc %s, %.1f s, %d bytes short" % (code, secs, len(data) - len(out)))
    run = lab.exec(first, data=b"y" * 5000000, limit=60)
    report.check(run.rc == 0 and run.out == b"x" * 5000000 + b"5000000", "5 MB written before 5 MB are read",
                 "rc %s, %d bytes" % (run.rc, len(run.out)))
    strict(lab, report, mirror, data, began)


if __name__ == "__main__":
    main("t18_both", body, LIMIT)