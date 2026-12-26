"""A command that reads and writes much at the same time (#455): 3 and 64 MiB through a mirror, and one that
writes 5 MB before it reads its input. Neither side of the pipe waits for the other."""
import os
import sys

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


def body(lab, report):
    lab.start()
    mirror, first = far(lab, "mirror", MIRROR), far(lab, "first", FIRST)
    for mib in (3, 64):
        data = os.urandom(mib << 20)
        run = lab.exec(mirror, data=data, limit=120)
        report.check(run.rc == 0 and run.out == data, "%d MiB both ways at once" % mib, "rc %s, %.1f s" % (run.rc, run.secs))
    run = lab.exec(first, data=b"y" * 5000000, limit=60)
    report.check(run.rc == 0 and run.out == b"x" * 5000000 + b"5000000", "5 MB written before 5 MB are read",
                 "rc %s, %d bytes" % (run.rc, len(run.out)))


if __name__ == "__main__":
    main("t18_both", body, 240)