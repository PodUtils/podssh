"""Cut the copy after a saved offset, refuse logins for 45 seconds, then check every byte."""

import getpass
import json
import socket
import subprocess
import sys
import tempfile
import time
from pathlib import Path

from local import Lab, bench, clean_env


def checkpoint(cache):
    for path in cache.glob("*.resume"):
        try:
            if json.loads(path.read_bytes()).get("offset", 0) > 0:
                return True
        except (OSError, ValueError):
            continue
    return False


def test(lab, work, binary, lose_one):
    bench.PORT = lab.route["copy"]
    bench.FAR_IP = socket.inet_ntoa((0x7f000001).to_bytes(4, "big"))
    (work / "user").symlink_to(lab.key)
    pin = lab.known.read_text().split(maxsplit=1)[1]
    (work / "known").write_text(f"[{bench.FAR_IP}]:{bench.PORT} {pin}")
    src, dst, cache = (work / leaf for leaf in ("src", "dst", "cache"))
    bench.big((80 if lose_one else 32) << 20)(src)
    dst.mkdir()
    lab.set_all(5)
    options = "cp:--retry-for 90s -l 32000 --jsonl"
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
                lab.tell("refuse", "copy", 45)
                assert lab.tell("cut", "copy")["cut"] > 0
            out, _ = p.communicate(timeout=135)
            seconds = time.monotonic() - began
            assert p.returncode == 0 and (lose_one or seconds >= 45), (p.returncode, seconds)
            assert bench.digest(src) == bench.digest(dst)
            assert json.loads(out.splitlines()[-1])["event"] == "summary"
            failure = "one of two connections cut" if lose_one else "45 s outage"
            print(f"{failure}: recovered and verified in {seconds:.1f} s")
        finally:
            if p.poll() is None:
                p.kill()
                p.wait(timeout=5)


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as folder:
        lab = Lab(folder, ["copy"])
        try:
            lab.start()
            test(lab, Path(folder), Path(sys.argv[1]).resolve(), "--lose-one" in sys.argv[2:])
        finally:
            lab.stop()
