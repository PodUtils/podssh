"""Cut a live copy after a saved offset and verify every byte after recovery."""

import argparse
import getpass
import json
import subprocess
import tempfile
import time
from pathlib import Path

from local import Lab, bench, clean_env, prepare


def checkpoint(cache):
    for path in cache.glob("*.resume"):
        try:
            if json.loads(path.read_bytes()).get("offset", 0) > 0:
                return True
        except (OSError, ValueError):
            continue
    return False


def test(lab, work, binary, lose_one, outage):
    prepare(work, lab)
    src, dst, cache = (work / leaf for leaf in ("src", "dst", "cache"))
    bench.big((80 if lose_one else 32) << 20)(src)
    dst.mkdir()
    lab.set_all(5)
    options = f"cp:--retry-for {outage + 45}s -l 32000 --jsonl"
    if lose_one:
        options += " --parallel 4 --connections 2"
    cmd = bench.command(options, {"cp": binary}, work, src, dst, "up", getpass.getuser())
    env = clean_env(HOME=work, PODSSH_CACHE_DIR=cache)
    with subprocess.Popen(cmd, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, env=env) as p:
        try:
            until = time.monotonic() + 40
            while not checkpoint(cache) or (lose_one and lab.tell("stats", "copy")["open"] < 2):
                if p.poll() is not None or time.monotonic() >= until:
                    raise RuntimeError("no checkpoint")
                try:
                    p.wait(timeout=0.02)
                except subprocess.TimeoutExpired:
                    pass
            began = time.monotonic()
            if lose_one:
                assert lab.tell("cut", "copy", "one")["cut"] == 1
            else:
                lab.tell("refuse", "copy", outage)
                assert lab.tell("cut", "copy")["cut"] > 0
            out, _ = p.communicate(timeout=outage + 90)
            seconds = time.monotonic() - began
            assert p.returncode == 0 and (lose_one or seconds >= outage), (p.returncode, seconds)
            assert bench.digest(src) == bench.digest(dst)
            assert json.loads(out.splitlines()[-1])["event"] == "summary"
            failure = "one of two connections cut" if lose_one else f"{outage} s outage"
            print(f"{failure}: recovered and verified in {seconds:.1f} s")
        finally:
            if p.poll() is None:
                p.kill()
                p.wait(timeout=5)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("--seconds", type=int, default=45)
    parser.add_argument("--lose-one", action="store_true")
    args = parser.parse_args()
    if args.seconds < 1:
        parser.error("--seconds must be positive")
    with tempfile.TemporaryDirectory() as folder:
        lab = Lab(folder, ["copy"])
        try:
            lab.start()
            test(lab, Path(folder), args.binary.resolve(), args.lose_one, args.seconds)
        finally:
            lab.stop()
