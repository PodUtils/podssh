"""What was measured: values, percentiles, the floor, the table."""

import math
import os
import statistics
import time


def percentile(values, p):
    v = sorted(values)
    return v[max(0, math.ceil(p / 100 * len(v)) - 1)] if v else None


def summary(values):
    return {"n": len(values), "p50": statistics.median(values), "p95": percentile(values, 95), "min": min(values), "max": max(values)} if values else {"n": 0}


def busy(seconds=1.0):
    """The part of all processors in use now, 0 to 1; None where it cannot be read. Work at a lower priority (nice) gives way, so it does not count."""
    def read():
        if os.name == "nt":
            import ctypes
            idle, kernel, user = (ctypes.c_uint64() for _ in range(3))  # the kernel's part holds the idle one
            ctypes.windll.kernel32.GetSystemTimes(ctypes.byref(idle), ctypes.byref(kernel), ctypes.byref(user))
            return kernel.value + user.value, idle.value
        f = [int(x) for x in open("/proc/stat").readline().split()[1:9]]
        return sum(f), f[1] + f[3] + f[4]
    try:
        a = read()
        time.sleep(seconds)
        b = read()
        return round(1 - (b[1] - a[1]) / max(1, b[0] - a[0]), 3)
    except OSError:
        return None


class Score:
    def __init__(self, labels):
        self.labels, self.rows, self.lines = labels, [], []

    def row(self, line, metric, unit, floor=None):
        """A row of the table. floor: the least that any program could reach, in the same unit."""
        r = {"line": line, "metric": metric, "unit": unit, "floor": floor, "programs": {}}
        self.rows.append(r)
        return r

    @staticmethod
    def put(row, label, values, fails=0, note=None):
        s = summary(values)
        s.update(fails=fails, values=[round(v, 3) for v in values])
        if note:
            s["note"] = note
        if values and row["floor"] is not None:
            s["over_floor"] = round(s["p50"] - row["floor"], 3)
        row["programs"][label] = s

    @staticmethod
    def no(row, label, why):
        row["programs"][label] = {"n": 0, "no": why}

    def table(self):
        def num(v, unit):
            return f"{v:.0f}" if v >= 100 else f"{v:.1f}" if unit in ("ms", "s", "MB", "MiB") else f"{v:g}" if v == int(v) else f"{v:.2f}"
        out = ["| Line | Floor | " + " | ".join(self.labels) + " |", "|---|---|" + "---|" * len(self.labels)]
        notes = []
        for r in self.rows:
            cells = []
            for label in self.labels:
                s = r["programs"].get(label)
                if s is None:
                    cells.append("not run")
                    continue
                if "no" in s:
                    text = "no"
                elif not s["n"]:
                    text = "failed"
                elif s["n"] == 1:
                    text = num(s["p50"], r["unit"])
                else:
                    text = f"{num(s['p50'], r['unit'])} / {num(s['p95'], r['unit'])} (n={s['n']})"
                if "over_floor" in s and s["n"]:
                    text += f", {'+' if s['over_floor'] >= 0 else '-'}{num(abs(s['over_floor']), r['unit'])}"
                if s.get("fails"):
                    text += f", **{s['fails']} failed**"
                why = s.get("no") or s.get("note")
                if why:
                    if why not in notes:
                        notes.append(why)
                    text += f" ({notes.index(why) + 1})"
                cells.append(text)
            floor = "" if r["floor"] is None else num(r["floor"], r["unit"])
            out.append(f"| {r['metric']} [{r['unit']}] | {floor} | " + " | ".join(cells) + " |")
        out += ["", "p50 / p95 (n), then the difference of p50 to the floor."]
        out += [f"({i}) {n}" for i, n in enumerate(notes, 1)]
        return "\n".join(out)


def cpu_ns(pid):
    total = 0
    try:
        for t in os.listdir(f"/proc/{pid}/task"):
            total += int(open(f"/proc/{pid}/task/{t}/schedstat").read().split()[0])
    except OSError:
        pass
    return total


def memory(pids):
    """(PSS, private) in MiB, summed."""
    pss = private = 0
    for pid in pids:
        try:
            for text in open(f"/proc/{pid}/smaps_rollup"):
                f = text.split()
                if f[0] == "Pss:":
                    pss += int(f[1])
                elif f[0] in ("Private_Clean:", "Private_Dirty:"):
                    private += int(f[1])
        except OSError:
            pass
    return pss / 1024, private / 1024
