#!/usr/bin/env python3
"""podssh, fastssh and stock OpenSSH measured in one run, on one machine and one way, in turns. README.md says how.

  bench.py --work DIR --podssh BIN --fastssh BIN [--fastssh-next BIN] [--engine BIN] [LINE ...]     the stand-in, Linux
  bench.py --given LABEL=JSON [--given-stock LABEL=JSON] ... [LINE ...]    programs that run already, also on Windows; harmless lines only
"""

import argparse
import json
import os
import platform
import shutil
import signal
import sys
import time

import adapters
import lablines
import lines
from score import Score, busy

LINES = {**lines.HARMLESS, "burst100": lines.burst100, **lablines.LAB}
ORDER = ["warm", "stock", "first", "killed", "tunnel", "frozen", "burst40", "burst100", "copy", "copyload", "keyecho", "restart", "many", "idle", "size"]


class Context:
    lab = None
    builds = {}

    def __init__(self, args):
        self.delays, self.n, self.megabytes, self.given_rtt = args.delays, args.n, args.mb, args.rtt_ms
        self.delay = max(args.delays)

    def trace(self, text):
        if os.environ.get("BENCH_TRACE"):
            print(time.strftime("  %H:%M:%S"), text, file=sys.stderr, flush=True)

    @property
    def rtt(self):
        return self.lab.rtt if self.lab else self.given_rtt


def words(text):
    label, _, rest = text.partition("=")
    value = json.loads(rest)
    if not label or not isinstance(value, list) or not all(isinstance(w, str) for w in value):
        raise argparse.ArgumentTypeError('LABEL=["PROGRAM", "ARG", ...]')
    return label, value


def main():
    a = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    a.add_argument("lines", nargs="*", metavar="LINE", help=" ".join(ORDER))
    a.add_argument("--work", help="folder of the stand-in: keys, state of the programs, results")
    a.add_argument("--podssh", help="a build of podssh main")
    a.add_argument("--fastssh")
    a.add_argument("--fastssh-next", help="the same source with another build name, for `restart`")
    a.add_argument("--engine", help="a podssh that has `mux start|exec --home`")
    a.add_argument("--home", help="a podssh that has `mux add|restart --home` too")
    a.add_argument("--home-next", help="another build of it, for `restart`")
    a.add_argument("--no-master", action="store_true", help="leave out stock ControlMaster")
    a.add_argument("--delays", type=lambda t: [float(x) for x in t.split(",")], default=[145, 45, 0], help="one way, ms; the largest serves most lines")
    a.add_argument("--given", type=words, action="append", default=[])
    a.add_argument("--given-stock", type=words, action="append", default=[])
    a.add_argument("--rtt-ms", type=float, help="with --given: the round trip to the machine, for the floor")
    a.add_argument("--n", type=int, help="samples of a line")
    a.add_argument("--mb", type=int, default=48, help="size of a copy")
    a.add_argument("--quiet-wait", type=float, default=60, help="seconds to wait before each line for a machine that is less than a quarter busy")
    a.add_argument("--json", help="write the result here (default WORK/result.json)")
    args = a.parse_args()
    allowed = lines.HARMLESS if args.given else LINES
    chosen = args.lines or [n for n in ORDER if n in allowed]
    if unknown := [n for n in chosen if n not in allowed]:
        a.error(f"not {'on programs that run already' if args.given else 'a line'}: {' '.join(unknown)}")
    ctx = Context(args)
    if args.given:
        stock = dict(args.given_stock)
        ctx.programs = [adapters.Given(label, w, stock.get(label)) for label, w in args.given]
        ctx.delays = [None]
    else:
        if os.name != "posix" or not args.work:
            a.error("the stand-in needs Linux and --work; on Windows use --given")
        from lab import Lab
        os.umask(0o077)
        kinds = [(args.engine, adapters.PodsshEngine, "engine"), (args.home, adapters.PodsshHome, "home"), (args.podssh, adapters.PodsshMain, "podssh"), (args.fastssh, adapters.FastSSH, "fastssh"),
                 (None if args.no_master else "ssh", adapters.ControlMaster, "master")]
        kinds = [k for k in kinds if k[0]]
        ctx.lab = Lab(os.path.abspath(args.work), [name for _, _, name in kinds])
        ctx.builds = {k: v for k, v in (("fastssh", (args.fastssh, args.fastssh_next)), ("home", (args.home, args.home_next))) if v[1]}
    signal.signal(signal.SIGTERM, lambda *_: sys.exit(143))  # `timeout` ends it: the programs under test must end too
    begun = time.time()
    result = {"at": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()), "system": f"{platform.system()} {platform.release()} {platform.machine()}",
              "processors": os.cpu_count(), "delays_ms_one_way": ctx.delays, "lines": []}
    try:
        if ctx.lab:
            ctx.lab.start()
            result["stand_in"] = ctx.lab.selftest()
            for _, _, name in kinds:  # the ports are new in each run, so nothing of the last one may stay
                shutil.rmtree(ctx.lab.work / name, ignore_errors=True)
            ctx.programs = [kind(ctx.lab, os.path.abspath(b) if "/" in b else b) for b, kind, _ in kinds]
            ctx.lab.set_all(ctx.delay)
            for p in ctx.programs:
                p.start(1)
        ctx.score = Score([p.label for p in ctx.programs])
        empty = sorted(adapters.run([sys.executable, "-c", ""] if os.name == "nt" else ["true"])[0] * 1000 for _ in range(50))
        result["start_of_an_empty_program_ms"] = {"program": "python -c ''" if os.name == "nt" else "true", "p50": round(empty[25], 2), "p95": round(empty[47], 2)}
        for name in chosen:
            until, load = time.time() + args.quiet_wait, busy()
            while load is not None and load > 0.25 and time.time() < until:
                time.sleep(2)
                load = busy()
            t = time.time()
            entry = {"line": name, "busy_before": load}
            print(f"{name}: {LINES[name].__doc__}", "" if load is None else f"(busy {load:.0%})", file=sys.stderr, flush=True)
            try:
                LINES[name](ctx)
            except Exception as e:  # one line that breaks leaves the others
                entry["error"] = f"{type(e).__name__}: {e}"
                print(f"  {entry['error']}", file=sys.stderr)
            entry.update(seconds=round(time.time() - t, 1), busy_after=busy(0.5))
            result["lines"].append(entry)
    finally:
        if ctx.lab:
            for p in getattr(ctx, "programs", []):
                p.stop()
            ctx.lab.stop()
    result.update(seconds=round(time.time() - begun), rows=ctx.score.rows)
    target = args.json or (os.path.join(args.work, "result.json") if args.work else None)
    if target:
        with open(target, "w", encoding="utf-8") as f:
            json.dump(result, f, indent=1)
    print(ctx.score.table())
    return 1 if any("error" in e for e in result["lines"]) else 0


if __name__ == "__main__":
    sys.exit(main())
