"""Numbers: the start of the process, a warm command with no delay on the way, and the memory of
1 and of 20 muxes at rest and after copies. It only measures; it fails where a run fails."""
import os
import statistics
import time

import win32
from lab import main


def spread(values):
    values = sorted(values)
    return "p50 %.0f, p95 %.0f ms (n %d)" % (
        1000 * statistics.median(values), 1000 * values[int(0.95 * (len(values) - 1))], len(values))


def total(lab, hosts):
    use = [win32.usage(pid) for pid in lab.daemons()]
    return "%d muxes: private %.1f, working set %.1f MiB, handles %d; the largest %.1f / %.1f" % (
        len(use), sum(u["private"] for u in use), sum(u["ws"] for u in use), sum(u["handles"] for u in use),
        max(u["private"] for u in use), max(u["ws"] for u in use))


def body(lab, report):
    [lab.run([lab.exe, "--version"]) for _ in range(3)]
    report.note("start of the process (--version): %s" % spread([lab.run([lab.exe, "--version"]).secs for _ in range(50)]))
    empty = [os.path.join(os.environ["SystemRoot"], "System32", "whoami.exe")]
    report.note("to compare, whoami.exe: %s" % spread([lab.run(empty).secs for _ in range(50)]))
    starts, hosts = [], [lab.host(i) for i in range(20)]
    starts.append(lab.start(hosts[0]))
    [lab.exec("true", hosts[0]) for _ in range(5)]
    runs = [lab.exec("true", hosts[0]) for _ in range(100)]
    report.note("check, one local round trip: %s" % spread([lab.ask("check", hosts[0]).secs for _ in range(50)]))
    report.note("warm `true`, with the far side's shell: %s" % spread([r.secs for r in runs]))
    time.sleep(10)
    report.note("at rest after 105 commands: " + total(lab, hosts))
    for host in hosts[1:]:
        starts.append(lab.start(host))
    report.note("start of a mux: %s" % spread([r.secs for r in starts]))
    time.sleep(10)
    report.note("at rest: " + total(lab, hosts))
    data = os.urandom(1 << 20) * 30
    with open(lab.dir + "/data", "wb") as f:
        f.write(data)
    copies = [lab.exec("cat %s/data" % lab.dir, host, limit=60) for host in hosts]
    report.note("right after 30 MiB down each: " + total(lab, hosts))
    time.sleep(30)
    report.note("30 s later: " + total(lab, hosts))
    bad = [repr(r)[:300] for r in starts + runs if r.rc != 0] + [r.err for r in copies if r.out != data]
    report.check(not bad, "each run was right", str(bad[:2]) if bad else "")


if __name__ == "__main__":
    main("t8_numbers", body, 400)
