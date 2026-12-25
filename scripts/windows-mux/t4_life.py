"""How long the mux and its dial program live: past the starter, its ssh session and its job;
and nothing of them stays after stop, after the mux was killed, and after a dial that failed.

With --jobs only the jobs are tested: it needs no sshd of its own (PODSSH_TEST_FAR, see
t3_windows.py), so that it can run on a desktop too. WMI lets a user without administrator rights
in where he is logged on at the desktop, not over the network (an ssh session with a key)."""
import ctypes
import ctypes.wintypes
import os
import subprocess
import sys
import time

import win32
from lab import NO_WINDOW, main, until

SUSPENDED = win32.CREATE_SUSPENDED


def in_job(lab, limits, times):
    """`mux start` from inside a job that ends all its members when it is closed."""
    alive, codes, notes, slowest = 0, [], set(), 0
    for _ in range(times):
        job, begun = win32.Job(limits), time.perf_counter()
        # As an agent's tool does it: made suspended, put into the job, then let go.
        p = lab.popen(lab.start_args(lab.host()), creationflags=NO_WINDOW | SUSPENDED)
        job.add(p)
        win32.resume(p)
        try:
            _, err = p.communicate(timeout=60)
        except subprocess.TimeoutExpired:
            p.kill()
            err = b"no end within 60 s"
        slowest = max(slowest, time.perf_counter() - begun)
        codes.append(p.returncode)
        notes.update(line for line in err.decode(errors="replace").splitlines() if "job" in line)
        job.close()
        time.sleep(0.5)
        run = lab.exec("echo alive", limit=20)
        alive += run.rc == 0 and run.out.strip() == b"alive"
        lab.ask("stop")
        until(lambda: not lab.daemons(), 10)
    return alive == times and set(codes) == {0}, "%d of %d alive after the job closed, codes %s, slowest start %.1f s%s" % (
        alive, times, sorted(set(codes)), slowest, ", said %s" % sorted(notes) if notes else "")


def over_the_network():
    """Whether this logon came over the network (S-1-5-2 in the token)."""
    sid, member = ctypes.create_string_buffer(68), ctypes.wintypes.BOOL()
    adv, size = ctypes.WinDLL("advapi32"), ctypes.wintypes.DWORD(68)
    adv.CreateWellKnownSid(12, None, sid, ctypes.byref(size))
    adv.CheckTokenMembership(None, sid, ctypes.byref(member))
    return bool(member.value)


def limited(lab, times):
    """The same job, started by a process of this user that has no administrator rights."""
    alive, codes, rights = 0, set(), set()
    # What an administrator makes can be the administrators' alone; here it is the user's own too.
    subprocess.run(["icacls", lab.dir.replace("/", "\\"), "/grant", os.environ["USERNAME"] + ":(OI)(CI)F", "/T", "/Q"],
                   check=True, capture_output=True, creationflags=NO_WINDOW)
    for _ in range(times):
        job = win32.Job(win32.KILL_ON_CLOSE)
        p = win32.Limited(lab.start_args(lab.host()), lab.env, lab.dir)
        job.add(p)
        rights.add(("starter", win32.elevated(p.pid)))
        win32.resume(p)
        codes.add(p.wait(60))
        rights.update(("mux", win32.elevated(pid)) for pid in lab.daemons())
        job.close()
        time.sleep(0.5)
        run = lab.exec("echo alive", limit=20)
        alive += run.rc == 0 and run.out.strip() == b"alive"
        lab.ask("stop")
        until(lambda: not lab.daemons(), 10)
    return (alive == times and codes == {0} and ("mux", True) not in rights and ("starter", True) not in rights,
            "%d of %d alive, codes %s, administrator rights %s" % (alive, times, sorted(codes), sorted(rights)))


def leftovers(lab, before):
    """What still runs of the dial programs and console hosts that `before` names."""
    return [(pid, start) for pid, start in before if (seen := win32.look(pid)) and seen[1] == start]


def family(lab):
    """The mux, its dial programs, and each child of both (a conhost.exe is one), with start times."""
    roots = list(lab.daemons()) + [pid for pid, _ in lab.dials_alive()]
    pids = set(roots) | {child for pid in roots for child, _ in win32.children(pid)}
    return [(pid, seen[1]) for pid in pids if (seen := win32.look(pid))]


def gone(lab, report, what, act):
    until(lambda: lab.dials_alive(), 10)
    before = family(lab)
    names = sorted(win32.snapshot().get(pid, (0, "?"))[1] for pid, _ in before)
    t = time.perf_counter()
    act()
    left = until(lambda: not leftovers(lab, before), 10)
    report.check(bool(left and before), "nothing stays after %s" % what,
                 "%s gone in %.1f s" % (names, time.perf_counter() - t) if left and before else "nothing was there" if left else "left: %s" % leftovers(lab, before))


def body(lab, report):
    if lab.host() not in lab.hosts:
        lab.hosts.append(lab.host())
    ok, detail = in_job(lab, win32.KILL_ON_CLOSE | win32.BREAKAWAY_OK, 5)
    report.check(ok, "a job that lets processes leave", detail)
    ok, detail = in_job(lab, win32.KILL_ON_CLOSE, 20)
    report.check(ok, "a job that lets no process leave", detail)
    ok, detail = limited(lab, 20 if "--jobs" in sys.argv else 5)
    if over_the_network() and not ok:
        report.note("the same with no administrator rights, over the network, where WMI lets only an administrator in: "
                    + detail)
    else:
        report.check(ok, "the same with no administrator rights", detail)
    if "--jobs" in sys.argv:
        return

    # From a session of a stock sshd, which ends. A file holds the words, as three shells would read
    # their quotes; the key of the server is known before, as this ssh.exe can hang once it added one.
    ssh = lab.sshd_exe.replace("sshd.exe", "ssh.exe")
    with open(lab.dir + "/start.sh", "w", newline="\n") as f:
        f.write("export PODSSH_CACHE_DIR=%s/cache\n%s\n" % (
            lab.dir, " ".join("'%s'" % word for word in lab.start_args(lab.host()))))
    # Its output goes to files: into pipes this ssh.exe stands still after a few pieces, whoever wrote them.
    said = open(lab.dir + "/ssh.out", "wb")
    remote = lab.run([ssh, "-F", "none", "-i", lab.dir + "/key", "-p", str(lab.port), "-o", "StrictHostKeyChecking=yes",
                      "-o", "HostKeyAlias=lab", "-o", "UserKnownHostsFile=%s/pins" % lab.dir,
                      "%s@127.0.0.1" % lab.user, "sh %s/start.sh" % lab.dir], limit=30, stdout=said, stderr=said)
    said.close()
    time.sleep(1)
    run = lab.exec("echo alive", limit=20)
    report.check(remote.rc == 0 and run.out.strip() == b"alive", "the ssh session that started it ended, the mux lives",
                 "start %r, then %r" % (remote.rc, run.out) + ("" if remote.rc == 0 else " %r" % remote))
    gone(lab, report, "stop", lambda: lab.ask("stop"))

    lab.start()
    lab.exec("true")
    (pid, born), = lab.daemons().items()
    gone(lab, report, "TerminateProcess of the mux", lambda: win32.kill(pid, born, lab.exe))
    run = lab.exec("true", limit=20)
    report.check(run.rc == 69 and run.result["reason_code"] == "not_running", "a killed mux: exec says 69 at once",
                 "%.2f s, %s" % (run.secs, run.result and run.result["error"]))

    for mode, code in (("exit77", 77), ("exit78", 78)):
        lab.mode(mode)
        dials = len(lab.dial_pids())
        run = lab.start(limit=30)
        said = b"the reason of %s" % mode.encode() in run.err
        ended = until(lambda: not lab.dials_alive() and not lab.daemons(), 5)
        report.check(run.rc == code and said and ended, "a dial that ends with %d ends the start, and nothing stays" % code,
                     "rc %s, dials %d, reason said %s, %.1f s" % (run.rc, len(lab.dial_pids()) - dials, said, run.secs))
    lab.mode("exit75")
    p = lab.popen(lab.start_args(lab.host()))
    until(lambda: len(set(lab.dial_pids())) > 5, 15)
    lab.mode("good")
    try:
        _, err = p.communicate(timeout=30)
    except subprocess.TimeoutExpired:
        p.kill()
        err = b"no end within 30 s"
    report.check(p.returncode == 0 and len(lab.daemons()) == 1, "a dial that ends with 75 is tried again until it works",
                 "rc %s, stderr %d bytes" % (p.returncode, len(err)))
    gone(lab, report, "stop after dials that failed", lambda: lab.ask("stop"))

    lab.mode("silent")
    p = lab.popen(lab.start_args(lab.host(), ("-o", "ConnectTimeout=3")))
    until(lambda: lab.dials_alive(), 10)
    first = lab.dials_alive()
    time.sleep(4.5)
    left = leftovers(lab, first)
    report.check(bool(first) and not left, "a dial that never answers is ended at its limit", "limit 3 s, left %s" % left)
    gone(lab, report, "stop while a dial hangs", lambda: lab.ask("stop"))
    p.kill()
    lab.mode("flood")
    run = lab.start(limit=40)
    once = lab.exec("echo x")
    report.check(run.rc == 0 and once.out == b"x\n", "a dial program that writes 1.5 MB to stderr",
                 "start rc %s in %.1f s, %d bytes shown" % (run.rc, run.secs, len(run.err)))
    lab.ask("stop")
    lab.mode("stay")
    lab.start()
    gone(lab, report, "stop with a dial program that does not end by itself", lambda: lab.ask("stop"))
    lab.mode("good")


if __name__ == "__main__":
    main("t4_life", body, 600)
