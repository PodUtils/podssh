"""An agent's pipe that is there and never answers holds no login: with the method none, at the carrier of a
jump and at the machine, nothing opens it; a login with a key file goes on with the file after 5 s.
JUMP_TEST is the absolute path of the jump_exec test executable, the carrier that lets anybody in."""
import ctypes
import os
import subprocess
import sys
import threading
from pathlib import Path

import win32
from lab import main, until


class Silent:
    """A named pipe that takes each client, reads nothing and says nothing."""

    def __init__(self, name):
        self.path, self.came = r"\\.\pipe\%s" % name, 0
        self.handles = []
        threading.Thread(target=self.serve, daemon=True).start()

    def serve(self):
        make = win32.k32.CreateNamedPipeW
        make.restype = ctypes.c_void_p
        while True:
            handle = make(self.path, 3, 0, 255, 4096, 4096, 0, None)
            self.handles.append(handle)
            win32.k32.ConnectNamedPipe(ctypes.c_void_p(handle), None)
            self.came += 1


def body(lab, report):
    lab.env["JUMP_LAB"] = lab.dir
    carrier = lab.popen([os.environ["JUMP_TEST"], "--ignored", "--exact", "lab_carrier"], stdin=subprocess.PIPE,
                        stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    try:
        ready = Path(lab.dir, "carrier")
        if not until(ready.exists, 15):
            raise RuntimeError("carrier did not start")
        port = int(ready.read_text())
        agent = Silent("podssh-lab-%d" % os.getpid())
        until(lambda: agent.handles, 5)
        lab.env["SSH_AUTH_SOCK"] = agent.path
        program = 'exec:"%s" -I -S "%s/dial.py" 127.0.0.1 %d "%s"' % (
            sys.executable.replace("\\", "/"), lab.dir, port, lab.dials)
        way = ["-F", "none", "-i", lab.dir + "/key", "-J", "user@hop", "--jump-proxy", program, "--jump-login", "none",
               "--jump-host-key", "any"]
        strict = ["-o", "BatchMode=yes", "-o", "StrictHostKeyChecking=yes", "-o", "GlobalKnownHostsFile=none",
                  "-o", 'UserKnownHostsFile="%s/pins"' % lab.dir, "-o", "HostKeyAlias=lab"]
        # The carrier has the same host key as the lab's server.
        run = lab.run([lab.exe, "ssh", *strict, *way, "--login-method", "none", "-p", str(port), "user@127.0.0.1", "greet"],
                      limit=60)
        report.check(run.rc == 0 and run.out and agent.came == 0, "no login with none opens the agent",
                     "%d, %r" % (agent.came, run))
        run = lab.run([lab.exe, "ssh", *strict, *way, "-p", str(lab.port), lab.user + "@127.0.0.1", "echo up"], limit=60)
        report.check(run.rc == 0 and b"up" in run.out and run.secs < 20 and agent.came == 1 and
                     run.err.count(b"gave no answer within 5 s") == 1, "a login with a key file goes on",
                     "%d, %r" % (agent.came, run))
        lab.hosts.append("m0")
        lab.run([lab.exe, "mux", "--home", lab.home, "add", "m0", "--host-key", lab.dir + "/host.pub", "--", *way,
                 "-p", str(lab.port), lab.user + "@127.0.0.1"])
        run = lab.run([lab.exe, "mux", "--home", lab.home, "start", "--all", "--processes", "solo", "--wait", "20"])
        report.check(run.rc == 0 and lab.exec("echo ok", "m0").rc == 0 and agent.came <= 2, "so does a home",
                     "%d, %r" % (agent.came, run))
    finally:
        lab.run([lab.exe, "mux", "--home", lab.home, "stop", "--all"])
        carrier.stdin.close()
        try:
            carrier.wait(10)
        except subprocess.TimeoutExpired:
            carrier.kill()
            carrier.wait(10)


if __name__ == "__main__":
    main("t22_agent", body, 300)
