#!/usr/bin/env python3
"""The harmless lines against one real machine, with a fastssh (and a podssh mux) that run already. It starts, stops and changes nothing.

  python live.py MACHINE --fastssh C:/Users/YOU/fastssh/fastssh.exe [--podssh podssh.exe --home DIR] [LINE ...]

It asks both programs for their status first, which starts neither, and ends when one does not hold the machine. LINE: warm stock (the
default), burst40, copy, copyload.
"""

import argparse
import json
import os
import shutil
import subprocess
import sys

import bench


def asked(words):
    p = subprocess.run(words, stdin=subprocess.DEVNULL, capture_output=True, timeout=30)
    return p.returncode, p.stdout.decode("utf-8", "replace"), p.stderr.decode("utf-8", "replace").strip()


def fastssh(program, home, machine):
    """The words of its client and of stock ssh through it, and the round trip in ms."""
    own = [program, "--fastssh", *(["--home", home] if home else [])]
    code, text, _ = asked([*own, "status", "--json"])
    state = json.loads(text or "{}")
    if code or not state.get("running"):
        sys.exit("fastssh does not run. A command would start it, so nothing was measured.")
    found = [m for m in state["machines"] if m["name"].lower() == machine.lower()]
    if not found or not found[0]["connected"]:
        sys.exit(f"fastssh runs but has no connection to {machine}: {found[0]['waiting_reason'] if found else 'no such machine'}")
    config = asked([*own, "config"])[1].strip()
    native = os.path.join(os.environ.get("SystemRoot", ""), "System32", "OpenSSH", "ssh.exe")
    ssh = native if os.path.exists(native) else shutil.which("ssh")
    return [*own, "ssh", machine], [ssh, "-F", config, machine], found[0]["round_trip_ms"]


def main():
    a = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    a.add_argument("machine")
    a.add_argument("lines", nargs="*", metavar="LINE")
    a.add_argument("--fastssh", help="fastssh.exe, not its ssh.exe")
    a.add_argument("--fastssh-home", help="its state folder, when it is not the default one")
    a.add_argument("--podssh", help="a podssh whose mux of --home holds the machine")
    a.add_argument("--home", help="the home of that mux")
    a.add_argument("--podssh-machine", help="the machine's name there, when it is another one")
    a.add_argument("--rtt-ms", type=float, help="the round trip, when fastssh is not there to say it")
    a.add_argument("--n", type=int)
    a.add_argument("--mb", type=int, default=48)
    a.add_argument("--json", default="result.json")
    args = a.parse_args()
    if not args.fastssh and not args.podssh or args.podssh and not args.home:
        a.error("give --fastssh, or --podssh with --home, or both")
    argv, rtt = [], args.rtt_ms
    if args.fastssh:
        words, stock, seen = fastssh(args.fastssh, args.fastssh_home, args.machine)
        rtt = rtt or seen
        argv += ["--given", "fastssh=" + json.dumps(words), "--given-stock", "fastssh=" + json.dumps(stock)]
    if args.podssh:
        name = args.podssh_machine or args.machine
        mux = [args.podssh, "mux"]
        code, _, why = asked([*mux, "check", "--home", args.home, name])
        if code:
            sys.exit(f"podssh holds no connection to {name} in that home ({code}): {why}. Start it first; it is not started from here.")
        argv += ["--given", "podssh=" + json.dumps([*mux, "exec", "--home", args.home, name])]
    argv += ["--mb", str(args.mb), "--json", args.json]
    argv += ["--rtt-ms", str(rtt)] if rtt else []
    argv += ["--n", str(args.n)] if args.n else []
    sys.argv = [sys.argv[0], *argv, *(args.lines or ["warm", "stock"])]
    return bench.main()


if __name__ == "__main__":
    sys.exit(main())
