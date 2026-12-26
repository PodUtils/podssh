"""One process for all machines of a home: what the commands answer, what a change or a fault of one
machine costs the others, and what comes back after a kill of the process, of the guard, of both."""
import os
import subprocess
import time

import win32
from home import Home, Stream
from lab import NO_WINDOW, main, together, until


def commands(home, report):
    good = [home.add(name, *flags)[0] for name, flags in (("m1", ()), ("m2", ("--alias", "two")), ("m3", ()))]
    rows = [(("add", "M1", "--host-key", home.key(), "--", "u@other"), 78, "config_bad"),
            (("add", "x", "--", "u@h"), 78, "host_key_missing"),
            (("change", "nobody", "--ahead", "1"), 78, "no_such_machine"),
            (("remove", "nobody"), 78, "no_such_machine"), (("start",), 64, "usage")]
    got = [(home.ask_json(*words), code, reason) for words, code, reason in rows]
    bad = [(rc, value) for (rc, value, _), code, reason in got if rc != code or value.get("reason_code") != reason]
    rc, state, _ = home.ask_json("status")
    report.check(good == [0, 0, 0] and not bad and rc == 69 and state["running"] is False and not home.daemons(),
                 "add, and what is refused; a question starts nothing", "add %s, wrong %s, status %s" % (good, bad, rc))
    rc, value, secs = home.ask_json("start", "--all")
    state = home.all_up()
    pids = {m["pid"] for m in state["machines"]} if state else None
    report.check(rc == 0 and state and len(pids) == 1 and len(home.daemons()) == 2, "start --all: one process and a guard",
                 "%s after %.1f s, processes %d, %s" % (rc, secs, len(home.daemons()), "" if state else home.state()))
    runs = [home.on("m1", "exit 7"), home.on("two", "echo by its alias"), home.on("nobody", "true")]
    report.check([r.rc for r in runs[:2]] == [7, 0] and runs[2].rc not in (0, 255) and runs[2].result["sent"] is False,
                 "exec by name and by alias; a name that is not there", repr(runs[2])[:300])


def changes(home, report):
    def others():
        return [(m["name"], m["pid"], m["since"], m["drops"]) for m in home.state()["machines"] if m["name"] in ("m1", "m3")]

    before = others()
    long = home.popen(home.exec_args("sleep 4; echo whole", "m1"))
    since = home.machine("m2")["since"]
    set_only = home.ask_json("change", "m2", "--silent-limit", "2m")[0]
    same = home.machine("m2")
    other_key = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIJdD7y3aLq454yWBdwLWbieU1ebz9/cu7/QEXn9OIeZJ"
    home.ask_json("change", "m2", "--host-key", other_key)
    refused = until(lambda: (m := home.machine("m2"))["state"] == "refused" and m, 20, 0.1)
    run = home.on("m2", "echo no")
    back = home.ask_json("change", "m2", "--host-key", home.key())[0]
    again = until(lambda: home.on("m2", "echo yes").out == b"yes\n", 20, 0.2)
    report.check(set_only == 0 and same["since"] == since and same["silent_limit_s"] == 120 and bool(refused)
                 and run.rc == 77 and back == 0 and bool(again), "a setting keeps the connection, another key ends it, the right one works again",
                 "refused %s, exec %s" % (refused and refused["reason_code"], run.rc))
    added = home.add("m4")[0]
    up = until(lambda: home.machine("m4").get("state") == "up", 20, 0.1)
    dial = home.dials_of("m4")
    gone = home.ask_json("remove", "m4")[0]
    left = until(lambda: not home.dials_of("m4"), 5)
    out = long.communicate(timeout=30)[0]
    report.check(added == 0 and up and dial and gone == 0 and left and out == b"whole\n" and others() == before,
                 "a machine is added and removed while others work: not touched", "before %s, after %s, long %r" % (before, others(), out))


def kills(home, report):
    """TerminateProcess of the process of the machines, of the guard, of both."""
    def calm():
        return home.all_up() and until(lambda: len(home.daemons()) == 2, 20)

    wrong, slowest = [], 0
    for n in range(5):
        calm()
        one, guard = home.pid_of_all(), list(home.guards())
        file = home.dir + "/kill%d" % n
        running = [home.popen(home.exec_args("echo %s >> %s; sleep 20" % (m, file), m, "%s/k-%s.json" % (home.dir, m))) for m in ("m1", "m2", "m3")]
        until(lambda: os.path.exists(file) and len(open(file).read().split()) == 3, 10)
        ended, cut = home.end(one), time.perf_counter()
        codes = [p.wait(20) for p in running]
        after = [home.on(m, "echo back") for m in ("m1", "m2", "m3")]
        slowest = max(slowest, time.perf_counter() - cut)
        ran = open(file).read().split()
        if not (ended and codes == [255] * 3 and all(r.out == b"back\n" for r in after) and len(ran) == 3
                and list(home.guards()) == guard and home.pid_of_all() != one):
            wrong.append("ended %s, codes %s, after %r, ran %s, guard %s then %s" % (ended, codes, after, ran, guard, home.guards()))
    report.check(not wrong, "the process of the machines is killed, 5 times, under a command on each",
                 "each 255, all work again after at most %.1f s" % slowest if not wrong else str(wrong[:1]))
    calm()
    one, (guard, *_) = home.pid_of_all(), home.guards()
    long = home.popen(home.exec_args("sleep 4; echo whole", "m1"))
    time.sleep(0.5)
    home.end(guard)
    new = until(lambda: [pid for pid in home.guards() if pid != guard], 15, 0.1)
    out = long.communicate(timeout=30)[0]
    report.check(bool(new) and out == b"whole\n" and home.pid_of_all() == one, "the guard is killed: the machines go on, a new one comes",
                 "new %s, a command across it %r" % (new, out))
    calm()
    for pid in list(home.daemons()):
        home.end(pid)
    nothing = not home.daemons()
    dials = until(lambda: not home.dials_alive(), 5)
    run = home.on("m1", "echo back", limit=40)
    report.check(nothing and dials and run.out == b"back\n" and bool(calm()), "all is killed: the next call brings it back", repr(run)[:300])


def hangs(home, report):
    home.all_up()
    one = home.pid_of_all()
    win32.freeze(one, True)
    rc, state, secs = home.ask_json("status")
    begun = home.popen(home.exec_args("echo late", "m2"))
    start = home.popen([home.exe, "mux", "start", "--all", "--home", home.home])
    time.sleep(3)
    win32.freeze(one, False)
    out, code = begun.communicate(timeout=60)[0], start.wait(60)
    states = {m["state"] for m in state.get("machines", [])}
    report.check(secs < 1.2 and states == {"no_answer"} and out == b"late\n" and code == 0 and home.pid_of_all() == one,
                 "the process stands still: status says so within a second, and nobody takes its place",
                 "status %s in %.2f s %s, exec %r, start %s, same process %s" % (rc, secs, states, out, code, home.pid_of_all() == one))
    # The way of one machine stands still: its dial program is stopped, not ended.
    (pid, _), = home.dials_of("m3")
    win32.freeze(pid, True)
    try:
        stream = Stream(home, ["m1", "m2"], 4, "beside")
        time.sleep(12)
        many, lost, twice, bad, slowest = stream.stop()
        state = home.machine("m3")["state"]
    finally:
        win32.freeze(pid, False)
    report.check(not lost and not twice and not bad and slowest < 2, "one machine stands still: the others feel nothing",
                 "%d commands on the others, the slowest %.2f s, that one %s, wrong %s" % (many, slowest, state, bad[:1]))


def starts(home, report):
    wrong = []
    for _ in range(5):
        home.ask_json("stop", "--all")
        until(lambda: not home.daemons(), 10)
        codes = together(10, lambda i: home.ask_json("start", "--all", limit=90)[0])
        up = home.all_up()
        until(lambda: len(home.daemons()) == 2, 10)
        if codes != [0] * 10 or not up or len(home.daemons()) != 2:
            wrong.append((codes, len(home.daemons())))
    report.check(not wrong, "ten starts of the home at once, 5 times: one guard, one process", str(wrong) if wrong else "")
    # A job that lets nothing leave ends with all that is in it; and a reader of the starter's output.
    alive, times = 0, 10
    hidden = dict(creationflags=0x10 | win32.CREATE_SUSPENDED, startupinfo=subprocess.STARTUPINFO(dwFlags=1, wShowWindow=0))
    for n in range(times):
        home.ask_json("stop", "--all")
        until(lambda: not home.daemons(), 10)
        job = win32.Job(win32.KILL_ON_CLOSE)
        p = home.popen([home.exe, "mux", "start", "--all", "--home", home.home],
                       **(hidden if n % 2 else dict(creationflags=NO_WINDOW | win32.CREATE_SUSPENDED)))
        job.add(p)
        win32.resume(p)
        try:
            p.communicate(timeout=30)
        except subprocess.TimeoutExpired:
            p.kill()
            continue
        home.all_up()
        before = home.pid_of_all()
        job.close()
        time.sleep(1)
        alive += bool(before) and home.pid_of_all() == before and home.on("m1", "echo alive").out == b"alive\n"
    report.check(alive == times, "the home outlives a job that lets no process leave, and holds no output of its starter",
                 "%d of %d" % (alive, times))


def body(home, report):
    commands(home, report)
    changes(home, report)
    kills(home, report)
    hangs(home, report)
    starts(home, report)
    before = home.dials_alive()
    rc = home.ask_json("stop", "--all")[0]
    left = until(lambda: not home.daemons() and not home.dials_alive(), 10)
    report.check(rc == 0 and before and bool(left), "stop --all: nothing stays",
                 "%d dial programs before, processes %s, dials %s" % (len(before), home.daemons(), home.dials_alive()))
    report.check("a fault of the program" not in home.log_text(), "no fault of the program in the log", home.log_text()[-300:] if "a fault of" in home.log_text() else "")


if __name__ == "__main__":
    main("t14_home", body, 500, Home)