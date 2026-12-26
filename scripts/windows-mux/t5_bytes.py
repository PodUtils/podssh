"""Bytes both ways with checksums over a fresh and an old connection, through three muxes at
once; then 1000 short commands: no error 10035 anywhere, and no growth of the mux.

The far side takes the bytes with Python and gives them with `cat`: the `cat` of Git for Windows
reads the pipe of a Windows sshd wrong (it takes the first block again and again), also for the
stock ssh.exe, and Python cannot write to it."""
import hashlib
import os
import sys
import time

import win32
from lab import main, together

MIB = 1024 * 1024
BLOCK = os.urandom(MIB)


def make(path, size):
    """A file of `size` MiB in which no two blocks are equal; its sha256."""
    digest = hashlib.sha256()
    with open(path, "wb") as f:
        for i in range(size):
            data = i.to_bytes(8, "big") + BLOCK[8:]
            digest.update(data)
            f.write(data)
    return digest.hexdigest()


def sum_of(path):
    digest = hashlib.sha256()
    with open(path, "rb") as f:
        while data := f.read(MIB):
            digest.update(data)
    return digest.hexdigest()


TAKE = """import shutil, sys
with open(sys.argv[1], "wb") as f:
    shutil.copyfileobj(sys.stdin.buffer, f)
"""


def transfer(lab, host, source, want, tag):
    """There and back, by the streams of the client: (error or None, up MB/s, down MB/s)."""
    far, back = "%s/far-%s" % (lab.dir, tag), "%s/back-%s" % (lab.dir, tag)
    size = os.path.getsize(source) / 1e6
    with open(source, "rb") as f:
        up = lab.exec("sh %s/take.sh %s" % (lab.dir, far), host, stdin=f, limit=240)
    if up.rc != 0 or sum_of(far) != want:
        return "up: %r, equal %s" % (up, os.path.exists(far) and sum_of(far) == want), 0, 0
    with open(back, "wb") as f:
        down = lab.exec("cat %s" % far, host, stdout=f, limit=240)
    same = sum_of(back) == want
    os.remove(far)
    os.remove(back)
    if down.rc != 0 or not same:
        return "down: %r, equal %s" % (down, same), 0, 0
    bad = [run.err for run in (up, down) if b"10035" in run.err or run.err]
    return ("stderr %r" % bad if bad else None), size / up.secs, size / down.secs


def body(lab, report):
    if os.environ.get("PROCESSORS"):  # on a machine that others use
        win32.only_on(int(os.environ["PROCESSORS"]))
    hosts = [lab.host(i) for i in range(3)]
    sizes = [int(word) for word in os.environ.get("SIZES", "13,100,500").split(",")]
    sums = {size: make("%s/in-%d" % (lab.dir, size), size) for size in sizes}
    pids, first = {}, {}
    with open(lab.dir + "/take.py", "w") as f:
        f.write(TAKE)
    # A file for the words: the shell of a Windows sshd gets a command that begins with a quote broken.
    with open(lab.dir + "/take.sh", "w", newline="\n") as f:
        f.write("exec '%s' -I -S %s/take.py \"$1\"\n" % (sys.executable.replace("\\", "/"), lab.dir))

    def rounds(i, size, tag, fresh):
        host = hosts[i]
        if fresh:
            lab.ask("stop", host)
            run = lab.start(host)
            if run.rc != 0:
                return "start: %r" % run, 0, 0
        return transfer(lab, host, "%s/in-%d" % (lab.dir, size), sums[size], "%s-%d-%d" % (tag, size, i))

    for host in hosts:
        lab.start(host)
    for size in sizes:
        for tag, fresh in (("fresh", True), ("old", False)):
            got = together(3, lambda i: rounds(i, size, tag, fresh))
            errors = [g if isinstance(g, Exception) else g[0] for g in got if isinstance(g, Exception) or g[0]]
            report.check(not errors, "%d MiB both ways, %s connection, three muxes at once" % (size, tag),
                         str(errors[:2]) if errors else "each up %.0f to %.0f, down %.0f to %.0f MB/s" % (
                             min(g[1] for g in got), max(g[1] for g in got), min(g[2] for g in got), max(g[2] for g in got)))
    for host in hosts:
        pids[host] = lab.pid(host)
        first[host] = win32.usage(pids[host])
    report.note("after the copies: %s" % first)

    host, count = hosts[0], int(os.environ.get("COMMANDS", "1000"))
    [lab.exec("true", host) for _ in range(20)]
    before, wrong, t = win32.usage(pids[host]), [], time.time()

    def many(i):
        for n in range(count // 4):
            run = lab.exec("echo %d-%d" % (i, n), host)
            if run.rc != 0 or run.out != b"%d-%d\n" % (i, n) or run.err:
                wrong.append(repr(run))

    together(4, many)
    took = time.time() - t
    time.sleep(3)
    after = win32.usage(pids[host])
    grown = after["private"] - before["private"] < 3 and after["handles"] - before["handles"] <= 40
    report.check(not wrong and grown, "%d short commands, four at a time: right, and the mux does not grow" % count,
                 "%.0f s, wrong %s, before %s, after %s" % (took, wrong[:2], before, after))
    log = ""
    for root, _, files in os.walk(lab.dir):
        for file in [name for name in files if name.endswith(".log")]:
            with open(os.path.join(root, file), errors="replace") as f:
                log += f.read()
    report.check("10035" not in log and "would block" not in log.lower(), "no error 10035 in the logs of the muxes",
                 "%d bytes of logs" % len(log))


if __name__ == "__main__":
    main("t5_bytes", body, 1200)
