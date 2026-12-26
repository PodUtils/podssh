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
    file = lab.dir + "/began"
    callers = [lab.popen(lab.exec_args("echo %d >> %s; sleep 45; echo %d >> %s.end" % (n, file, n, file)))
               for n in range(40)]
    until(lambda: os.path.exists(file) and len(open(file).read().split()) >= 7, 15)
    time.sleep(1)
    began = len(open(file).read().split())
    for p in callers:
        p.kill()
    times = []
    for _ in range(5):
        run = lab.exec("true", limit=60)
        times.append((run.rc, round(run.secs, 2)))
    report.check(all(rc == 0 for rc, _ in times) and times[0][1] < 3, "40 callers of sleep 45 killed, the next `true` at once",
                 "%d of them ran, then %s" % (began, times))
    time.sleep(3)
    now = len(open(file).read().split())
    report.check(now == began, "none that waited was run after its caller was gone", "%d began before, %d now" % (began, now))
    [p.communicate() for p in callers]


if __name__ == "__main__":
    main("t11_callers", body, 200)
