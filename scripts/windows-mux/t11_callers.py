"""Callers that are killed: 40 of `sleep 45` at once, more than the server's ten sessions. The next
command works at once, and nothing of the killed ones goes on for long at the far side."""
import os
import time

from lab import main, until


def body(lab, report):
    lab.job.close()  # its server with 100 sessions; here one with the ten of a server that was not changed
    lab.sshd.wait(10)
    lab.again(max_sessions=10)
    lab.start()
    lab.exec("true")
    # A file for each, so that its time says when that command began.
    at = lab.dir + "/began"
    os.mkdir(at)
    callers = [lab.popen(lab.exec_args("echo %d > %s/%d; sleep 45" % (n, at, n))) for n in range(40)]
    until(lambda: len(os.listdir(at)) >= 7, 15)
    time.sleep(1)
    began, gone = len(os.listdir(at)), []
    for p in callers:
        p.kill()
        gone.append(time.time())
    times = []
    for _ in range(5):
        run = lab.exec("true", limit=60)
        times.append((run.rc, round(run.secs, 2)))
    report.check(all(rc == 0 for rc, _ in times) and times[0][1] < 3, "40 callers of sleep 45 killed, the next `true` at once",
                 "%d of them ran, then %s" % (began, times))
    time.sleep(3)
    now = sorted(int(n) for n in os.listdir(at))
    # One that was sent as its caller ended still begins: a second is the login shell's time on a busy host.
    late = ["%d: %.1f s" % (n, os.path.getmtime("%s/%d" % (at, n)) - gone[n]) for n in now
            if os.path.getmtime("%s/%d" % (at, n)) - gone[n] > 1]
    report.check(not late, "none that waited was run after its caller was gone",
                 "%d began before, %d now, late %s" % (began, len(now), late))
    [p.communicate() for p in callers]


if __name__ == "__main__":
    main("t11_callers", body, 200)
