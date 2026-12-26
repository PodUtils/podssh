"""A new process takes the place of the one that has all machines, with work on them: no command is
lost and none runs twice; also with another program file, which on Windows means a rename."""
import os
import shutil
import threading
import time

from home import Home, Stream
from lab import free_port, main, together, until
from t10_tunnels import service, through

NAMES = ["m1", "m2", "m3"]


def changed(home, report, what, change, rounds):
    """`change()` in each round, with four streams of commands and a long one on the old process."""
    stream, wrong, times, ends = Stream(home, NAMES, 4, "ran-" + what.split()[0]), [], [], []
    for n in range(rounds):
        old = home.pid_of_all()
        long = home.popen(home.exec_args("i=0; while [ $i -lt 30 ]; do echo $i; i=$((i+1)); sleep 0.1; done", NAMES[n % 3]))
        time.sleep(0.6)
        rc, value, secs = change()
        times.append(secs)
        new = home.pid_of_all()
        lines = len(long.communicate(timeout=40)[0].split())
        begun = time.perf_counter()
        until(lambda: old not in home.daemons(), 30)
        ends.append(time.perf_counter() - begun)
        if rc != 0 or new == old or lines != 30 or ends[-1] > 2:
            wrong.append("round %d: rc %s, old %s new %s, long %d of 30, old ended after %.1f s, %s" % (
                n, rc, old, new, lines, ends[-1], str(value)[:300]))
    many, lost, twice, bad, slowest = stream.stop()
    report.check(not wrong and not lost and not twice and not bad and slowest < 5 and bool(until(lambda: len(home.daemons()) == 2, 20)),
                 "%s, %d times under load" % (what, rounds),
                 "%d commands, lost %d, twice %s, the slowest %.2f s, a change at most %.1f s, the old process ended at most "
                 "%.1f s after its last command, processes %d%s" % (
                     many, lost, twice, slowest, max(times), max(ends), len(home.daemons()),
                     "; wrong %s %s" % (wrong[:2], bad[:2]) if wrong or bad else ""))


def body(home, report):
    for name in NAMES:
        home.add(name)
    near, far = service(b"tunnel\n"), free_port()
    home.ask_json("tunnel", "add", "m1", "-R", "127.0.0.1:%d:127.0.0.1:%d" % (far, near))
    home.ask_json("start", "--all")
    home.all_up()
    up = until(lambda: through(far, b"tunnel\n"), 15)
    changed(home, report, "restart", lambda: home.ask_json("restart", limit=90),
            int(os.environ.get("ROUNDS", "10")))
    report.check(bool(up) and bool(until(lambda: through(far, b"tunnel\n"), 15)), "a tunnel goes over to the new process")

    home.all_up()
    calls = together(2, lambda i: home.ask_json("restart", limit=90))
    until(lambda: len(home.daemons()) == 2, 20)
    report.check([c[0] for c in calls] == [0, 0] and len(home.daemons()) == 2 and bool(home.all_up()), "two restarts at once",
                 "codes %s, processes %d" % ([c[0] for c in calls], len(home.daemons())))

    old = home.exe + ".old.exe"

    def another():
        # As the documents say it: the program that runs is renamed, the new one put in its place.
        os.replace(home.exe, old)
        shutil.copyfile(old, home.exe)
        os.utime(home.exe)
        return home.ask_json("restart", limit=90)

    # daemons() knows the processes by the file that they run, so the old ones leave its list with the rename.
    changed(home, report, "another program file", another, 1)

    def removed():
        try:
            os.remove(old)
        except OSError:
            pass
        return not os.path.exists(old)

    report.check(bool(until(removed, 20, 0.2)), "the old program file can be removed: neither the guard nor the machines run it",
                 str(sorted(home.daemons())))
    run = home.on("m2", "echo on")
    report.check(run.out == b"on\n" and bool(home.all_up()), "and the home goes on", repr(run)[:200])
    log = home.log_text()
    report.check("a fault of the program" not in log, "no fault of the program in the log",
                 "" if "a fault of" not in log else log[log.index("a fault of") - 200:][:500])


if __name__ == "__main__":
    main("t15_change", body, 400, Home)