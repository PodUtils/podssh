"""The dial program is killed while a command runs: that command ends with 255 and lost, the next
one works by itself, and no command runs twice (each writes its number at the far side)."""
import collections
import os
import sys
import threading
import time

import win32
from lab import main, until


def body(lab, report):
    count = int(os.environ.get("ROUNDS", "20"))
    lab.start()
    file = lab.dir + "/ran"
    wrong, ends, back = [], [], []
    for n in range(count):
        (pid, born), = until(lab.dials_alive, 10)
        got = []
        t = threading.Thread(target=lambda: got.append(lab.exec("echo a%d >> %s; sleep 8" % (n, file), limit=40)))
        t.start()
        until(lambda: os.path.exists(file) and ("a%d\n" % n) in open(file).read(), 10)
        cut = time.perf_counter()
        killed = win32.kill(pid, born, sys.executable)
        t.join()
        ends.append(time.perf_counter() - cut)
        run = got[0]
        if not (killed and run.rc == 255 and run.result and run.result["lost"] and run.result["sent"]):
            wrong.append("cut: killed %s, %r" % (killed, run))
        after = lab.exec("echo b%d >> %s; echo b%d" % (n, file, n), limit=60)
        back.append(time.perf_counter() - cut)
        if after.rc != 0 or after.out != b"b%d\n" % n:
            wrong.append("next: %r" % after)
    with open(file) as f:
        ran = collections.Counter(f.read().split())
    want = {"%s%d" % (word, n): 1 for word in "ab" for n in range(count)}
    report.check(not wrong and ran == want, "%d breaks during a command" % count,
                 "the end after at most %.1f s, the next command done after at most %.1f s, each once %s, muxes %d%s" % (
                     max(ends), max(back), ran == want, len(lab.daemons()), ", wrong: %s" % wrong[:2] if wrong else ""))
    # Commands that go out in the moment of the break: each runs once or not at all, and says which.
    file2, said, stop = lab.dir + "/ran2", {}, threading.Event()

    def stream(i):
        n = 0
        while not stop.is_set():
            word = "s%d-%d" % (i, n)
            said[word] = lab.exec("echo %s >> %s" % (word, file2), limit=60)
            n += 1

    threads = [threading.Thread(target=stream, args=(i,)) for i in range(4)]
    [t.start() for t in threads]
    for _ in range(max(count // 2, 3)):
        time.sleep(1.0)
        for pid, born in lab.dials_alive():
            win32.kill(pid, born, sys.executable)
        until(lab.dials_alive, 10)
    time.sleep(1)
    stop.set()
    [t.join() for t in threads]
    with open(file2) as f:
        ran = collections.Counter(f.read().split())
    twice = [w for w, c in ran.items() if c > 1]
    lied = [w for w, r in said.items() if (r.rc == 0) != (ran[w] == 1) and not (r.result and r.result["lost"])]
    odd = [repr(r) for r in said.values() if r.rc != 0 and not (r.rc == 255 and r.result and r.result["lost"])]
    report.check(not twice and not lied and not odd, "four streams of commands across the breaks",
                 "%d commands, %d lost, twice %s, untrue %s, other ends %s" % (
                     len(said), sum(r.rc == 255 for r in said.values()), twice, lied, odd[:2]))


if __name__ == "__main__":
    main("t6_breaks", body, 600)
