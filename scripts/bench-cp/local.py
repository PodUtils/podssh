"""Rootless matrix with bench-warm's delayed TCP forwarder. Print only measurements."""

import argparse
import getpass
import socket
import subprocess
import sys
import tempfile
import time
from pathlib import Path

import bench

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "bench-warm"))
from lab import Lab, clean_env


def prepare(work, lab):
    """Pin the throwaway server at the forwarder for all three clients."""
    bench.PORT = lab.route["copy"]
    bench.FAR_IP = socket.inet_ntoa((0x7f000001).to_bytes(4, "big"))
    (work / "user").symlink_to(lab.key)
    pin = lab.known.read_text().split(maxsplit=1)[1]
    (work / "known").write_text(f"[{bench.FAR_IP}]:{bench.PORT} {pin}")


def run(args, work, lab):
    prepare(work, lab)
    programs = {"cp": str(args.binary.resolve())}
    if args.before:
        programs["before"] = str(args.before.resolve())
    for kind in args.kind.split(","):
        src = work / kind
        (bench.big(args.size << 20) if kind == "big" else bench.many(2000, 40))(src)
        want = bench.digest(src)
        for net in args.net.split(","):
            rtt, loss = map(float, net.split(":"))
            lab.tell("set", "copy", rtt / 2, 0, loss)
            for tool in args.tools.split(","):
                for way in ("up", "down"):
                    with tempfile.TemporaryDirectory(dir=work) as dest:
                        words = bench.command(tool, programs, work, src, dest, way, getpass.getuser())
                        start = time.monotonic()
                        try:
                            code = subprocess.run(words, timeout=args.limit, env=clean_env(HOME=work),
                                                  stdin=subprocess.DEVNULL, capture_output=True).returncode
                        except subprocess.TimeoutExpired:
                            code = "cut"
                        elapsed = time.monotonic() - start
                        if not code and bench.digest(dest) != want:
                            code = "mismatch"
                        print(net, kind, tool, way, round(elapsed, 2), (bench.measure(dest)[0] if kind == "small" else round(bench.measure(dest)[1] / 1e6, 1)), code, flush=True)
                        lab.tell("cut", "copy")
                        if code and code != "cut":
                            raise SystemExit(1)


if __name__ == "__main__":
    p = argparse.ArgumentParser()
    p.add_argument("binary", type=Path)
    p.add_argument("--before", type=Path, help="earlier binary, selected by before in --tools")
    p.add_argument("--kind", default="big,small")
    p.add_argument("--net", default="285:0,50:0,1:0,285:1,50:1,1:1")
    p.add_argument("--size", type=int, default=1024)
    p.add_argument("--limit", type=int, default=400)
    p.add_argument("--tools", default="cp,cp:--parallel 1,cp:--parallel 4,cp:--parallel 16,"
                   "cp:--connections 2,cp:--connections 4,scp,rsync")
    with tempfile.TemporaryDirectory() as folder:
        server = Lab(folder, ["copy"])
        try:
            server.start()
            run(p.parse_args(), Path(folder), server)
        finally:
            server.stop()
