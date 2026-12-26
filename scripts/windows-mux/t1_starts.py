"""Many starts at one moment, and commands while the mux starts: one mux, each command once.

A slow answer is not a dead mux: also under a full load of the processors, and with a mux
that stands still for some seconds, no second one starts."""
import collections
import contextlib
import os
import subprocess
import sys
import threading
import time

import win32
from lab import NO_WINDOW, main, together, until


def rounds(lab, report, n, count, label):
    codes, muxes, logins, slowest = collections.Counter(), collections.Counter(), collections.Counter(), 0
    lines = []
    for _ in range(count):
        before = lab.logins()
        runs = together(n, lambda i: lab.start(limit=120))
        muxes[len(lab.daemons())] += 1
        logins[lab.logins() - before] += 1
        codes.update(getattr(r, "rc", repr(r)) for r in runs)
        slowest = max(slowest, max(getattr(r, "secs", 0) for r in runs))
        lines += [r.err.decode(errors="replace")[-300:] for r in runs if getattr(r, "rc", 0) != 0]
        stopped = lab.ask("stop")
        if not until(lambda: not lab.daemons(), 10):
            report.check(False, "%s: a mux stays after stop" % label, repr(stopped))
    ok = set(codes) == {0} and set(muxes) == {1} and set(logins) == {1}
    report.check(ok, "%s: %d starts at once, %d rounds" % (label, n, count),
                 "codes %s, muxes %s, logins %s, slowest %.1f s%s" % (
                     dict(codes), dict(muxes), dict(logins), slowest, ", " + repr(lines[:2]) if lines else ""))


def ran(lab, file):
    try:
        with open(lab.dir + "/" + file) as f:
            return collections.Counter(f.read().split())
    except OSError:
        return collections.Counter()


def commands(lab, report, label, each_starts):
    """20 clients at once: each starts the mux itself first, or asks until it is there."""
    asked_again = [0]
    file = "ran-%s-%s" % (label.replace(" ", "-"), each_starts)

    def one(i):
        if each_starts:
            first = lab.start(limit=120)
            if first.rc != 0:
                return first
        while True:
            run = lab.exec("echo c%d >> %s/%s; echo c%d" % (i, lab.dir, file, i), limit=120)
            if run.rc == 69 and run.result and run.result["sent"] is False and not each_starts:
                asked_again[0] += 1
                time.sleep(0.02)
                continue
            return run

    starter = threading.Thread(target=lambda: lab.start(limit=120))
    if not each_starts:
        starter.start()
    runs = together(20, one)
    if not each_starts:
        starter.join()
    seen = ran(lab, file)
    right = [getattr(r, "rc", 1) == 0 and r.out.strip() == b"c%d" % i for i, r in enumerate(runs)]
    once = seen == collections.Counter("c%d" % i for i in range(20))
    report.check(all(right) and once and len(lab.daemons()) == 1,
                 "%s: 20 clients %s" % (label, "that each start it, then exec" if each_starts else "exec while it starts"),
                 "%d right, each once %s, muxes %d, asked again %d, slowest %.1f s%s" % (
                     sum(right), once, len(lab.daemons()), asked_again[0], max(getattr(r, "secs", 0) for r in runs),
                     "" if all(right) else ", first wrong: %r" % runs[right.index(False)]))
    lab.ask("stop")
    until(lambda: not lab.daemons(), 10)


def frozen(lab, report, seconds):
    """The mux stands still while a start, a command and a check come."""
    lab.start()
    (pid, _), = lab.daemons().items()
    file = "ran-frozen-%d" % seconds
    win32.freeze(pid, True)
    threading.Timer(seconds, win32.freeze, (pid, False)).start()
    begun = time.time()
    runs = together(3, lambda i: [
        lambda: lab.start(limit=100), lambda: lab.exec("echo c0 >> %s/%s; echo c0" % (lab.dir, file), limit=100),
        lambda: lab.ask("check", limit=100)][i]())
    until(lambda: time.time() > begun + seconds + 0.5, seconds + 2)
    detail = "; ".join("%s %r" % (word, run) for word, run in zip(("start", "exec", "check"), runs))
    ok = [r.rc for r in runs] == [0, 0, 0] and list(lab.daemons()) == [pid] and ran(lab, file)["c0"] == 1
    report.check(ok, "a mux that stands still for %d s is not taken for dead" % seconds, detail)
    lab.ask("stop")
    until(lambda: not lab.daemons(), 10)


@contextlib.contextmanager
def load(lab):
    """Six busy loops, 50 s at most: each has an end of its own."""
    loop = "import time\nend = time.time() + 50\nwhile time.time() < end: pass"
    burn = [subprocess.Popen([sys.executable, "-I", "-S", "-c", loop], creationflags=NO_WINDOW) for _ in range(6)]
    try:
        for p in burn:
            lab.job.add(p)
        yield
        if all(p.poll() is not None for p in burn):
            print("NOTE t1_starts: the load ended before the test did", flush=True)
    finally:
        for p in burn:
            p.kill()


def body(lab, report):
    count = int(os.environ.get("ROUNDS", "20"))
    for n in (2, 10):
        rounds(lab, report, n, count, "idle")
    for each in (False, True):
        commands(lab, report, "idle", each)
    # The load is on two processors at idle priority, and so is all that the test starts from
    # here, so that podssh feels it and the machine's user does not.
    win32.only_on(2)
    for n in (2, 10):
        with load(lab):
            rounds(lab, report, n, max(count // 4, 1), "full load")
    for each in (False, True):
        with load(lab):
            commands(lab, report, "full load", each)
    for seconds in (3, 8):
        frozen(lab, report, seconds)


if __name__ == "__main__":
    main("t1_starts", body, 900)
