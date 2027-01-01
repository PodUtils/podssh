"""Set JUMP_TEST to the absolute jump_exec test executable from cargo test --no-run.
The lab supplies the loopback target and throwaway key. Observe the desktop for flashes.
"""
import os
import subprocess
import sys
from pathlib import Path

import win32
from lab import main, until


def body(lab, report):
    lab.env["JUMP_LAB"] = lab.dir
    carrier = lab.popen([os.environ["JUMP_TEST"], "--ignored", "--exact", "lab_carrier"], stdin=subprocess.PIPE)
    try:
        ready = Path(lab.dir, "carrier")
        if not until(ready.exists, 15):
            raise RuntimeError("carrier did not start")
        port = int(ready.read_text())
        program = 'exec:"%s" -I -S "%s/dial.py" 127.0.0.1 %d "%s"' % (
            sys.executable.replace("\\", "/"), lab.dir, port, lab.dials)
        for n in range(30):
            name = "m%d" % n
            lab.hosts.append(name)
            args = [lab.exe, "mux", "--home", lab.home, "add", name, "--host-key", lab.dir + "/host.pub",
                    "--", "-F", "none", "-i", lab.dir + "/key", "-J", "user@hop",
                    "--jump-proxy", program, "--jump-login", "none", "--jump-host-key", "any",
                    "-p", str(lab.port), lab.user + "@127.0.0.1"]
            if lab.run(args).rc:
                raise RuntimeError("add failed")
            if n + 1 in (8, 30):
                run = lab.run([lab.exe, "mux", "--home", lab.home, "start", "--all", "--processes", "solo", "--wait", "50"])
                dials = {pid for pid, _ in lab.dials_alive()}
                parents = set(lab.daemons())
                kids = [(pid, exe.lower()) for parent in parents | dials for pid, exe in win32.children(parent)]
                extra = [exe for pid, exe in kids if pid not in parents | dials]
                total = sum(win32.usage(pid)["private"] for pid in parents | dials | {pid for pid, _ in kids})
                report.check(run.rc == 0 and len(parents) == 1 and len(dials) == n + 1 and not extra and
                             all(any(pid == child for child, _ in kids) for pid in dials),
                             "direct children with no shell or console host",
                             "%d dials, %.1f MiB private, extra %s" % (len(dials), total, extra))
                report.check(lab.exec("echo ok", name).rc == 0, "warm command")
    finally:
        lab.run([lab.exe, "mux", "--home", lab.home, "stop", "--all"])
        carrier.stdin.close()
        try:
            carrier.wait(10)
        except subprocess.TimeoutExpired:
            carrier.kill()
            carrier.wait(10)


if __name__ == "__main__":
    main("t21_jump", body, 300)
