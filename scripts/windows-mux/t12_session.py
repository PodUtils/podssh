"""`podssh session start`: the session outlives a job that lets no process leave, and a program that
reads the output of the shell around it gets its end."""
import os
import subprocess
import time

import win32
from lab import NO_WINDOW, main, until


def body(lab, report):
    words = [lab.exe, "session"]
    flags = ["--direct", "-F", "none", "-p", str(lab.port), "-i", lab.dir + "/key", "-o", "BatchMode=yes",
             "-o", "StrictHostKeyChecking=yes", "-o", 'UserKnownHostsFile="%s/pins"' % lab.dir,
             "-o", "GlobalKnownHostsFile=none", "-o", "HostKeyAlias=lab", "%s@127.0.0.1" % lab.user, "cat"]

    def start(name):
        return [*words, "start", name, *flags]

    def lives(name):
        return lab.run([*words, "capture", name], limit=20).rc == 0

    def stop(name):
        run = lab.run([*words, "stop", name], limit=20)
        until(lambda: not lab.daemons(), 10)
        return run

    for limits, what in ((win32.KILL_ON_CLOSE | win32.BREAKAWAY_OK, "lets processes leave"),
                         (win32.KILL_ON_CLOSE, "lets no process leave")):
        alive, codes, last = 0, set(), b""
        for n in range(5):
            job = win32.Job(limits)
            p = lab.popen(start("j%d" % n), creationflags=NO_WINDOW | win32.CREATE_SUSPENDED)
            job.add(p)
            win32.resume(p)
            try:
                _, last = p.communicate(timeout=40)
            except subprocess.TimeoutExpired:
                p.kill()
            codes.add(p.returncode)
            job.close()
            time.sleep(0.5)
            alive += lives("j%d" % n)
            stop("j%d" % n)
        report.check(alive == 5 and codes == {0}, "a job that %s" % what,
                     "%d of 5 alive after the job closed, codes %s, last said %r" % (alive, codes, last[-300:]))
    with open(lab.dir + "/start.cmd", "w", newline="") as f:
        f.write("@%s >nul 2>&1\r\n" % " ".join('"%s"' % word.replace('"', '\\"') for word in start("s")))
    run = lab.run([os.path.join(os.environ["SystemRoot"], "System32", "cmd.exe"), "/d", "/c", "start.cmd"], limit=20)
    report.check(run.rc == 0 and lives("s"), "the output of cmd ends, the session lives", "%s after %.1f s" % (run.rc, run.secs))
    end = stop("s")
    report.check(end.rc == 0 and not lab.daemons(), "stop ends it", repr(end))
    bad = lab.run(start("b")[:-2] + ["nobody@127.0.0.1", "cat"], limit=40)
    report.check(bad.rc == 255 and bad.err and not lab.daemons(), "a login that fails gives its code and its reason",
                 repr(bad)[:300])


if __name__ == "__main__":
    main("t12_session", body, 240)
