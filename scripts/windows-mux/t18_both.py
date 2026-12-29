"""A command that reads and writes much at the same time (#455): 3 and 64 MiB through a mirror, and one that
writes 5 MB before it reads its input. Neither side of the pipe waits for the other.

A stock sshd of Windows can stand still, with its whole connection, when the end of a command's input comes
while the command still writes: Git's ssh with no podssh stalled in 3 of 8 such copies of 64 MiB, and in none
of 11 where that end came last. So the large copy here ends its input once its output is whole."""
import os
import subprocess
import sys
import threading
import time

from lab import main

# The `cat` of Git for Windows reads the pipe of a Windows sshd wrong, so the mirror is Python's.
MIRROR = "import shutil,sys\nshutil.copyfileobj(sys.stdin.buffer,sys.stdout.buffer,65536)\nsys.stdout.buffer.flush()\n"
FIRST = ("import sys\nsys.stdout.buffer.write(b'x'*5000000)\nsys.stdout.buffer.flush()\n"
         "n=len(sys.stdin.buffer.read())\nsys.stdout.buffer.write(b'%d'%n)\n")


def far(lab, name, text):
    """The command that runs `text` as Python at the far side."""
    with open("%s/%s.py" % (lab.dir, name), "w") as f:
        f.write(text)
    with open("%s/%s.sh" % (lab.dir, name), "w", newline="\n") as f:
        f.write("exec '%s' -I -S %s/%s.py\n" % (sys.executable.replace("\\", "/"), lab.dir, name))
    return "sh %s/%s.sh" % (lab.dir, name)


def held(lab, command, data, limit):
    """`data` through `command`, whose input ends once as much came back: (code, output, seconds)."""
    began, out, whole = time.perf_counter(), bytearray(), threading.Event()
    p = lab.popen(lab.exec_args(command), stdin=subprocess.PIPE, stderr=subprocess.DEVNULL)

    def read():
        while piece := os.read(p.stdout.fileno(), 1 << 16):
            out.extend(piece)
            if len(out) >= len(data):
                whole.set()
        whole.set()

    def write():
        try:
            p.stdin.write(data)
            p.stdin.flush()
            whole.wait(limit)
            p.stdin.close()
        except OSError:  # it ended: its code says why
            pass

    threads = [threading.Thread(target=work, daemon=True) for work in (read, write)]
    [t.start() for t in threads]
    try:
        code = p.wait(limit)
    except subprocess.TimeoutExpired:
        p.kill()
        code = "no end within %d s" % limit
    threads[0].join(5)
    return code, bytes(out), time.perf_counter() - began


def body(lab, report):
    lab.start()
    mirror, first = far(lab, "mirror", MIRROR), far(lab, "first", FIRST)
    data = os.urandom(3 << 20)
    run = lab.exec(mirror, data=data, limit=60)
    report.check(run.rc == 0 and run.out == data, "3 MiB both ways at once", "rc %s, %.1f s" % (run.rc, run.secs))
    data = os.urandom(64 << 20)
    for n in range(5):
        code, out, secs = held(lab, mirror, data, 30)
        report.check(code == 0 and out == data, "64 MiB both ways at once, copy %d" % (n + 1),
                     "rc %s, %.1f s, %d bytes short" % (code, secs, len(data) - len(out)))
    run = lab.exec(first, data=b"y" * 5000000, limit=60)
    report.check(run.rc == 0 and run.out == b"x" * 5000000 + b"5000000", "5 MB written before 5 MB are read",
                 "rc %s, %d bytes" % (run.rc, len(run.out)))


if __name__ == "__main__":
    main("t18_both", body, 240)