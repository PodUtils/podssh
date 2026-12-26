"""The .exe is renamed and replaced while the mux runs: a new client talks to the old mux."""
import os
import shutil

import win32
from lab import main, until


def body(lab, report):
    lab.start()
    (pid, born), = lab.daemons().items()
    old = lab.exe + ".old.exe"
    try:
        os.replace(lab.exe, old)
        shutil.copyfile(old, lab.exe)
        done = "renamed and replaced"
    except OSError as e:
        done = "refused: %s" % e
    alive = win32.look(pid)
    run, check = lab.exec("echo new"), lab.ask("check")
    again = lab.start()
    report.check(done == "renamed and replaced" and run.out == b"new\n" and str(pid).encode() in check.out
                 and again.rc == 0 and not lab.daemons() and bool(alive) and alive[1] == born,
                 "a new file, the old mux", "%s, exec %r, check rc %d, start rc %d, new muxes %d" % (
                     done, run.out, check.rc, again.rc, len(lab.daemons())))
    # A break makes the old mux dial again, with its file gone from its first name.
    for dial, start in lab.dials_alive():
        win32.kill(dial, start)
    run = lab.exec("echo again", limit=30)
    if run.rc == 255:  # it went out in the moment of the break
        run = lab.exec("echo again", limit=30)
    report.check(run.out == b"again\n", "the old mux connects again", repr(run))
    lab.ask("stop")
    left = until(lambda: not win32.look(pid), 10)


    def removed():
        # Windows frees the file a moment after the end of its process.
        try:
            os.remove(old)
        except OSError:
            pass
        return not os.path.exists(old)

    until(removed, 5)
    report.check(bool(left) and not os.path.exists(old), "after stop the old file can be removed")


if __name__ == "__main__":
    main("t7_replace", body, 120)
