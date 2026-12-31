"""Stock ssh begins the mux of one host (T-1350), and a lock file holds it (T-1349): 40 at once with no mux, by
Git's ssh and by Windows' own; a mux that was stopped by hand; one that is started from inside a job that ends;
and a lock file of PowerShell, one that another program holds open, and what runs while it comes."""
import ctypes
import json
import os
import subprocess
import sys
import time

import win32
from lab import main, together, until

HOST = "m0"
FIRST = ("import subprocess, sys\nsys.stdin.readline()\n"
         "sys.exit(subprocess.run(sys.argv[1:], stdin=subprocess.DEVNULL).returncode)\n")


def clients():
    """The stock clients of this Windows, by name."""
    programs = os.environ.get("ProgramFiles", r"C:\Program Files")
    newer = sorted(name for name in os.listdir(programs) if name.lower().startswith("openssh"))
    found = {"Git's ssh": os.path.join(programs, "Git", "usr", "bin", "ssh.exe"),
             "Windows' ssh": os.path.join(os.environ["SystemRoot"], "System32", "OpenSSH", "ssh.exe")}
    found.update({name: os.path.join(programs, name, "ssh.exe") for name in newer})
    return {name: path for name, path in found.items() if os.path.exists(path)}


def ends(lab, client):
    """Whether this ssh ends by itself at the lab's sshd with no podssh between: the one of Windows (9.5p2) did not, run
    from a service's session."""
    return lab.run([client, "-F", lab.dir + "/config", HOST, "echo direct"], limit=10).rc == 0


def flags(lab):
    """The flags of a start, straight to the lab's sshd: so its children are the logins."""
    with open(lab.dir + "/config", "w", newline="\n") as f:
        f.write('Host %s\n HostName 127.0.0.1\n Port %d\n User %s\n IdentityFile "%s/key"\n IdentitiesOnly yes\n'
                ' BatchMode yes\n StrictHostKeyChecking yes\n HostKeyAlias lab\n UserKnownHostsFile "%s/pins"\n'
                % (HOST, lab.port, lab.user, lab.dir, lab.dir))
    return ["--direct", "-F", lab.dir + "/config"]


def block(lab, *more):
    run = lab.run([lab.exe, "mux", "ssh-config", "--home", lab.home, *more, *flags(lab), HOST])
    with open(lab.dir + "/block", "wb") as f:
        f.write(run.out)
    return run


def ssh(lab, client, command):
    return [client, "-F", lab.dir + "/block", HOST, command]


def end(lab):
    """End the mux with no word: nothing says that somebody stopped it."""
    for pid, born in lab.daemons().items():
        win32.kill(pid, born, lab.exe)
    return until(lambda: not lab.daemons(), 10)


def begins(lab, report, client, name):
    end(lab)
    until(lambda: not win32.children(lab.sshd.pid), 10)
    began = time.perf_counter()
    # Each output is read to its end: a mux that kept a stream of its starter would hold the run.
    runs = together(40, lambda i: lab.run(ssh(lab, client, "echo %d" % i), limit=100))
    took = time.perf_counter() - began
    bad = ["%d: %r" % (i, r) for i, r in enumerate(runs) if r.rc != 0 or r.out.split() != [b"%d" % i]]
    one = until(lambda: len(lab.daemons()) == 1, 15)
    logins = len(win32.children(lab.sshd.pid))
    # Ten sessions go over one login; 40 need four, and those that wait open one or two ahead.
    report.check(not bad and one and logins <= 6, "%s: 40 at once with no mux: each works, one mux, few logins" % name,
                 "%.1f s, %d failed, %d processes, %d logins %s" % (took, len(bad), len(lab.daemons()), logins, bad[:1]))


def held(lab, report, client):
    lab.ask("stop", HOST)
    until(lambda: not lab.daemons(), 10)
    run = lab.run(ssh(lab, client, "echo no"))
    report.check(run.rc == 255 and not run.out and b"was stopped" in run.err and not lab.daemons(),
                 "one that was stopped by hand stays so", repr(run))
    lab.run([lab.exe, "mux", "start", "--home", lab.home, *flags(lab), HOST])
    end(lab)
    for limits, word in ((win32.KILL_ON_CLOSE | win32.BREAKAWAY_OK, "that lets go"), (win32.KILL_ON_CLOSE, "that lets nothing go")):
        end(lab)
        job = win32.Job(limits)
        p = lab.popen([sys.executable, "-I", "-S", "-c", FIRST, *ssh(lab, client, "echo in")], stdin=subprocess.PIPE)
        job.add(p)
        out, err = p.communicate(b"\n", timeout=100)
        job.close()
        time.sleep(1)
        report.check(p.returncode == 0 and out.split() == [b"in"] and len(lab.daemons()) == 1,
                     "a mux begun inside a job %s outlives it" % word, "%s %r %d" % (p.returncode, err[-200:], len(lab.daemons())))


def locked(lab, report, client):
    end(lab)
    file, ran = lab.dir + "/lock", lab.dir + "/ran"
    made = block(lab, "--lock-file", file)

    def refused(reason, extra=""):
        run = lab.exec("echo x >> %s" % ran, HOST, limit=20)
        stock = lab.run(ssh(lab, client, "echo x >> %s" % ran), limit=30)
        result = run.result or {}
        return (run.rc == 77 and result.get("sent") is False and result.get("reason_code") == "locked"
                and reason in result.get("error", "") and stock.rc == 255 and reason.encode() in stock.err
                and not os.path.exists(ran)), "%r; %r%s" % (run, stock, extra)

    with open(file, "w") as f:
        f.write("the time is over\n")
    run = lab.run(ssh(lab, client, "echo no"))
    report.check(made.rc == 0 and run.rc == 255 and b"locked: the time is over" in run.err and not lab.daemons(),
                 "no mux begins while the lock file is there", repr(run))
    os.remove(file)
    before = lab.run(ssh(lab, client, "echo yes"))
    long = lab.popen(lab.exec_args("sleep 5; echo whole", HOST))
    time.sleep(1.5)
    with open(file, "w", encoding="utf-16") as f:  # as `"..." > lock` of Windows' own PowerShell
        f.write("held by bob\r\nmore\r\n")
    ok, detail = refused("locked: held by bob")
    out = long.communicate(timeout=30)[0]
    report.check(before.rc == 0 and ok and out.split() == [b"whole"], "a lock file refuses what is new, and what runs ends well",
                 "%s; before %r; long %r" % (detail, before, out))
    k32 = ctypes.WinDLL("kernel32", use_last_error=True)
    k32.CreateFileW.restype = ctypes.c_void_p
    k32.CreateFileW.argtypes = [ctypes.c_wchar_p, ctypes.c_uint32, ctypes.c_uint32, ctypes.c_void_p, ctypes.c_uint32,
                                ctypes.c_uint32, ctypes.c_void_p]
    k32.CloseHandle.argtypes = [ctypes.c_void_p]
    alone = k32.CreateFileW(file, 0x80000000, 0, None, 3, 0, None)  # GENERIC_READ, shared with nobody
    ok, detail = refused("cannot be read")
    k32.CloseHandle(alone)
    report.check(ok, "a lock file that another program holds open locks too", detail)
    os.remove(file)
    after = lab.exec("echo again", HOST)
    report.check(after.rc == 0 and after.out.split() == [b"again"] and not os.path.exists(ran),
                 "without the file the next command runs, and none ran under it", repr(after))
    state = lab.run([lab.exe, "mux", "start", "--home", lab.home, "--lock-file", file + "2", *flags(lab), HOST])
    report.check(state.rc == 78, "a start with another lock file does not take the mux that runs", repr(state))


def body(lab, report):
    found = clients()
    if not found:
        raise SystemExit("no stock ssh.exe here")
    lab.hosts.append(HOST)
    made = block(lab)
    report.check(made.rc == 0 and b" --start " in made.out, "the block begins its mux", json.dumps(made.out.decode()[:300]))
    for name, client in found.items():
        if ends(lab, client):
            begins(lab, report, client, name)
        else:
            report.note("%s does not end at the lab's sshd without podssh either: left out" % name)
    client = next(iter(found.values()))
    held(lab, report, client)
    locked(lab, report, client)


if __name__ == "__main__":
    main("t19_begin", body, 900)
