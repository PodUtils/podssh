"""`--no-start` in a home of machines (T-1386): a home that was stopped or killed stays down for `exec` and for
stock ssh, and a command that waited at a process that was killed is not sent by the next one."""
import os
import time

from home import Home
from lab import main, until
from t19_begin import clients

ONLY = ("--no-start",)


def is_refused(run):
    return run.rc == 69 and run.result and run.result["sent"] is False and run.result["reason_code"] == "not_running"


def body(home, report):
    ran = home.dir + "/ran"
    home.add("m1")
    home.ask_json("start", "--all")
    up = home.all_up()
    run = home.on("m1", "echo up", extra=ONLY)
    report.check(bool(up) and run.rc == 0 and run.out.split() == [b"up"], "--no-start takes the home that runs", repr(run))

    client = next(iter(clients().values()), None)
    with open(home.dir + "/block", "wb") as f:
        f.write(home.run([home.exe, "mux", "ssh-config", "--home", home.home, "--no-start", "m1"]).out)

    def stays_down(what):
        until(lambda: not home.daemons(), 10)
        run = home.on("m1", "echo x >> %s" % ran, extra=ONLY)
        stock = home.run([client, "-F", home.dir + "/block", "m1", "echo x >> %s" % ran]) if client else None
        time.sleep(1.5)  # a process that lived on would have begun a guard by now
        report.check(is_refused(run) and (not stock or stock.rc == 255) and not home.daemons() and not os.path.exists(ran),
                     "%s: 69 and no process" % what, "%r; %r; %d" % (run, stock, len(home.daemons())))

    guards, one = home.guards(), home.pid_of_all()
    for pid in guards:
        home.end(pid)
    home.end(one)
    stays_down("after a kill")
    run = home.on("m1", "echo back")
    report.check(run.rc == 0 and run.out.split() == [b"back"], "without the flag the home begins again", repr(run))
    home.ask_json("stop", "--all")
    stays_down("after stop --all")

    home.ask_json("start", "--all")
    home.all_up()
    home.mode("silent")
    for pid, _ in home.dials_of("m1"):
        os.kill(pid, 9)
    until(lambda: home.machine("m1").get("connected") is False, 20, 0.1)
    files = ["%s/w%d.json" % (home.dir, i) for i in range(10)]
    waits = [home.popen(home.exec_args("echo %d >> %s" % (i, ran), "m1", file, ONLY if i else ()))
             for i, file in enumerate(files)]
    all_wait = until(lambda: home.machine("m1").get("sessions_waiting") == 10, 30, 0.1)
    home.end(home.pid_of_all())
    home.mode("good")
    codes = []
    for p in waits:
        p.communicate(timeout=100)
        codes.append(p.returncode)
    seen = open(ran).read().split() if os.path.exists(ran) else []
    report.check(bool(all_wait) and codes == [0] + [69] * 9 and seen == ["0"],
                 "a command that waited ends with its process, and only the one without the flag runs", "%s, ran %s" % (codes, seen))


if __name__ == "__main__":
    main("t20_ended", body, 300, Home)
