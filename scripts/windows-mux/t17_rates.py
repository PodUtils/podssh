"""A command beside a copy on one mux, and fresh connections that carry a copy while the processors
are busy: nothing crawls. The numbers are for a comparison of two builds on one machine."""
import os
import statistics
import sys
import threading
import time

import win32
from lab import main
from t1_starts import load
from t5_bytes import TAKE

MIB = 1 << 20


def times(runs):
    secs = sorted(r.secs * 1000 for r in runs)
    return "p50 %.0f, p95 %.0f, slowest %.0f ms" % (statistics.median(secs), secs[int(0.95 * (len(secs) - 1))], secs[-1])


def body(lab, report):
    d = lab.dir
    with open(d + "/data", "wb") as f:
        block = os.urandom(MIB)
        for i in range(400):
            f.write(i.to_bytes(8, "big") + block[8:])
    with open(d + "/ten", "wb") as f:
        f.write(os.urandom(10 * MIB))
    with open(d + "/take.py", "w") as f:
        f.write(TAKE)
    with open(d + "/take.sh", "w", newline="\n") as f:
        f.write("exec '%s' -I -S %s/take.py \"$1\"\n" % (sys.executable.replace("\\", "/"), d))
    lab.start()
    [lab.exec("true") for _ in range(5)]

    def download():
        with open(d + "/down", "wb") as out:
            return lab.exec("cat %s/data" % d, stdout=out, limit=120)

    def upload():
        with open(d + "/data", "rb") as data:
            return lab.exec("sh %s/take.sh %s/up" % (d, d), stdin=data, limit=120)

    alone = [lab.exec("true") for _ in range(20)]
    report.note("`true` alone: " + times(alone))
    for name, copy in (("download", download), ("upload", upload)):
        got, beside = [], []

        def repeat():
            while not stop.is_set():
                got.append(copy())

        stop = threading.Event()
        t = threading.Thread(target=repeat)
        t.start()
        time.sleep(1)
        for _ in range(20):
            beside.append(lab.exec("true", limit=60))
            time.sleep(0.1)
        stop.set()
        t.join()
        size = os.path.getsize(d + ("/down" if name == "download" else "/up"))
        report.check(all(r.rc == 0 for r in beside + got) and size == 400 * MIB and max(r.secs for r in beside) < 2,
                     "a command beside a %s, 20 times" % name,
                     "%s; the copy %s MB/s" % (times(beside), ", ".join("%.0f" % (size / 1e6 / r.secs) for r in got)))
    lab.ask("stop")
    # Fresh connections, each with a copy at once, on two busy processors.
    win32.only_on(2)
    secs, wrong = [], []
    for _ in range(4):
        with load(lab):
            for _ in range(5):
                lab.start(limit=60)
                with open(d + "/down", "wb") as out:
                    run = lab.exec("cat %s/ten" % d, stdout=out, limit=60)
                if run.rc != 0 or os.path.getsize(d + "/down") != 10 * MIB:
                    wrong.append(repr(run))
                secs.append(run.secs)
                lab.ask("stop")
    middle = statistics.median(secs)
    report.check(not wrong and max(secs) < 4 * middle, "20 fresh connections with 10 MiB each, on two busy processors",
                 "p50 %.1f s, slowest %.1f s, %.1f to %.1f MB/s%s" % (
                     middle, max(secs), 10.5 / max(secs), 10.5 / min(secs), ", wrong %s" % wrong[:1] if wrong else ""))


if __name__ == "__main__":
    main("t17_rates", body, 420)