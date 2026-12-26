"""Forty machines in one process: their start, what the process weighs, a command on each at once, a
kill of the process with all of them, and one machine that stands still."""
import statistics
import time

import win32
from home import Home
from lab import main, together, until

COUNT = 40


def weight(home):
    use = [win32.usage(pid) for pid in home.daemons()]
    return "%d processes: private %.1f MiB, working set %.1f, handles %d" % (
        len(use), sum(u["private"] for u in use), sum(u["ws"] for u in use), sum(u["handles"] for u in use))


def each(home, names):
    """A command on each machine at one moment: wrong ends, and the times."""
    runs = together(len(names), lambda i: home.on(names[i], "echo %s" % names[i], limit=90))
    bad = [repr(r) for n, r in zip(names, runs) if getattr(r, "rc", 1) != 0 or r.out.decode().strip() != n]
    secs = sorted(getattr(r, "secs", 99) for r in runs)
    return bad, "p50 %.2f, slowest %.2f s" % (statistics.median(secs), secs[-1])


def body(home, report):
    names = ["m%d" % n for n in range(COUNT)]
    codes = [home.add(name)[0] for name in names]
    most = [0]

    def first_dials():
        """How many dial programs had no connection yet: the home does four dials at once."""
        state = home.state()
        most[0] = max(most[0], len(home.dials_alive()) - sum(m["connected"] for m in state.get("machines", [])))
        return state if state.get("machines") and all(m["state"] == "up" for m in state["machines"]) else None

    begun = time.time()
    rc = home.ask_json("start", "--all")[0]
    up = until(first_dials, 120, 0.05)
    report.check(set(codes) == {0} and rc == 0 and bool(up) and len(home.daemons()) == 2, "%d machines come up" % COUNT,
                 "after %.1f s, processes %d, dials with no connection at once at most about %d" % (time.time() - begun, len(home.daemons()), most[0]))
    time.sleep(10)
    report.note("at rest: " + weight(home))
    bad, times = each(home, names)
    report.check(not bad, "a command on each at one moment", times + (", wrong %s" % bad[:1] if bad else ""))
    (pid, _), = home.dials_of("m7")
    win32.freeze(pid, True)
    time.sleep(6)
    bad, times = each(home, [n for n in names if n != "m7"])
    win32.freeze(pid, False)
    report.check(not bad, "one stands still, a command on each of the others", times + (", wrong %s" % bad[:1] if bad else ""))
    until(lambda: home.all_up(), 60)
    cut = time.time()
    ended = home.end(home.pid_of_all())
    bad, times = each(home, names)
    done = time.time() - cut
    up = until(first_dials, 120, 0.1)
    report.check(ended and not bad and bool(up), "the process is killed: a command on each right after it",
                 "%s, all done %.1f s and all up %.1f s after the kill%s" % (times, done, time.time() - cut, ", wrong %s" % bad[:1] if bad else ""))
    rc, state, secs = home.ask_json("status")
    report.check(rc == 0 and secs < 1, "status of %d machines within a second" % COUNT, "%.2f s" % secs)
    time.sleep(20)
    report.note("at rest after that: " + weight(home))
    home.ask_json("stop", "--all")
    left = until(lambda: not home.daemons() and not home.dials_alive(), 20)
    report.check(bool(left), "stop --all: nothing of %d machines stays" % COUNT, "dials %d" % len(home.dials_alive()))


if __name__ == "__main__":
    main("t16_many", body, 500, Home)