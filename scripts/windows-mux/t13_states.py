"""What `start`, `check` and `exec` say of a mux that is refused, away, given up or standing still:
a way that was renewed is taken again, a killed `start` leaves nothing, and no old result is read."""
import json
import os
import sys
import time

import win32
from lab import NO_WINDOW, main, until


def cut(lab, mode):
    """The dial program ends, and the next ones do as `mode` says."""
    lab.mode(mode)
    for pid, born in lab.dials_alive():
        win32.kill(pid, born, sys.executable)


def empty(lab):
    return not lab.daemons() and not lab.dials_alive()


def refused(lab, report):
    lab.start()
    cut(lab, "exit77")
    state = until(lambda: (run := lab.ask("check")).rc == 77 and run, 10)
    run = lab.exec("echo no")
    report.check(bool(state) and run.rc == 77 and run.result["kind"] == "refused" and not run.result["sent"],
                 "a way that ends with 77: check and exec say 77", "check %r, exec %r" % (state, run))
    lab.mode("good")
    begun = time.time()
    back = until(lambda: lab.ask("check").rc == 0, 80, 1)
    report.check(bool(back), "a renewed way works again by itself within a minute", "after %.0f s" % (time.time() - begun))
    cut(lab, "exit77")
    until(lambda: lab.ask("check").rc == 77, 10)
    lab.mode("good")
    run = lab.start()
    after = lab.exec("echo yes")
    report.check(run.rc == 0 and run.secs < 10 and after.out == b"yes\n" and len(lab.daemons()) == 1,
                 "and at once at start", "start %s after %.1f s, exec %r" % (run.rc, run.secs, after.out))
    cut(lab, "exit1")
    time.sleep(1)
    away = lab.ask("check")
    report.check(away.rc == 75, "check of a mux that is not connected is 75", repr(away))
    lab.ask("stop")
    until(lambda: empty(lab), 10)


def given_up(lab, report):
    for mode, what in (("exit1", "the machine is away"), ("slow", "killed during the dial"), ("silent", "the dial hangs")):
        for limits in (None, win32.KILL_ON_CLOSE):
            lab.mode(mode)
            dials = len(lab.dial_pids())
            p = lab.popen(lab.start_args(lab.host()), creationflags=NO_WINDOW | win32.CREATE_SUSPENDED)
            job = win32.Job(limits) if limits else None
            if job:
                job.add(p)
            win32.resume(p)
            came = until(lambda: len(lab.dial_pids()) > dials, 10)
            time.sleep(0.7)
            p.kill()
            gone = until(lambda: empty(lab), 8)
            time.sleep(4)  # a slow dial would come up now
            report.check(bool(came) and bool(gone) and empty(lab), "a killed start leaves nothing: %s%s" % (
                what, ", started by WMI" if limits else ""), "daemons %s, dials %s" % (lab.daemons(), lab.dials_alive()))
            for pid, born in lab.daemons().items():
                win32.kill(pid, born, lab.exe)
            if job:
                job.close()
    lab.mode("exit1")
    run = lab.start(extra=("--wait", "5"))
    report.check(run.rc == 75 and 4 < run.secs < 9 and bool(until(lambda: empty(lab), 5)), "start --wait 5 ends with 75",
                 "%s after %.1f s, %r" % (run.rc, run.secs, run.err[-160:]))
    lab.mode("good")
    words = lab.start_args(lab.host())
    at = next(i for i, word in enumerate(words) if word.startswith("ProxyCommand="))
    words[at] = "ProxyCommand=exec:%s/none/dial.exe" % lab.dir
    run = lab.run(words, limit=30)
    report.check(run.rc == 78 and empty(lab), "a dial program that is not there is 78", repr(run)[:300])


def still(lab, report):
    lab.start()
    (pid, _), = lab.daemons().items()
    win32.freeze(pid, True)
    try:
        start, check = lab.start(extra=("--wait", "5")), lab.run(
            [lab.exe, "mux", "check", "--wait", "5", "--home", lab.home, lab.host()])
        run = lab.exec("echo no", extra=("--wait", "5"))
    finally:
        win32.freeze(pid, False)
    ok = [r.rc for r in (start, check, run)] == [75] * 3 and list(lab.daemons()) == [pid]
    report.check(ok and run.result and run.result["reason_code"] == "no_answer" and not run.result["sent"],
                 "a mux that stands still: 75 and no_answer at --wait, and no second one",
                 "start %r, check %r, exec %r" % (start, check, run))


def old_result(lab, report):
    file = lab.dir + "/old.json"
    with open(file, "w") as f:
        json.dump({"schema": 1, "ok": True, "exit_code": 0, "sent": True}, f)
    p = lab.popen(lab.exec_args("sleep 5", result=file))
    time.sleep(1.5)
    p.kill()
    p.communicate()
    report.check(not os.path.exists(file), "a killed exec leaves no old result")
    run = lab.run(lab.exec_args("exit 7", result=file))
    with open(file) as f:
        now = json.load(f)
    report.check(run.rc == 7 and now["exit_code"] == 7, "the next one writes its own", str(now))


def body(lab, report):
    refused(lab, report)
    given_up(lab, report)
    still(lab, report)
    old_result(lab, report)


if __name__ == "__main__":
    main("t13_states", body, 400)
