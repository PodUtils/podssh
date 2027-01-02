"""Check JSONL counts and sparse allocation past the 16- and 32-bit boundaries."""

import getpass
import json
import subprocess
import sys
import tempfile
from pathlib import Path

from local import Lab, bench, clean_env, prepare


def check(binary, work, src, way, files, size, sparse):
    with tempfile.TemporaryDirectory(dir=work) as folder:
        dest = Path(folder)
        tool = "cp:--jsonl --sparse" if sparse else "cp:--jsonl"
        command = bench.command(tool, {"cp": binary}, work, src, dest, way, getpass.getuser())
        result = subprocess.run(command, env=clean_env(HOME=work), stdin=subprocess.DEVNULL,
                                capture_output=True, timeout=1200)
        assert result.returncode == 0, (way, result.returncode)
        final = json.loads(result.stdout.splitlines()[-1])
        assert (final["event"], final["files"], final["bytes"]) == ("summary", files, size)
        if sparse:
            assert (dest / "long").stat().st_blocks * 512 < size // 2
        assert bench.digest(src) == bench.digest(dest)
        print(way, files, size, flush=True)


def run(binary, work):
    src = work / "many"
    src.mkdir()
    for index in range(65537):
        directory = src / str(index // 1024)
        directory.mkdir(exist_ok=True)
        (directory / str(index)).touch()
    sparse = work / "sparse"
    sparse.mkdir()
    with (sparse / "long").open("wb") as out:
        out.write(b"begin")
        out.seek(2**32 + 7)
        out.write(b"end")
    for way in ("up", "down"):
        check(binary, work, src, way, 65537, 0, False)
        check(binary, work, sparse, way, 1, 2**32 + 10, True)


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as tmp:
        lab = Lab(tmp, ["copy"])
        try:
            lab.start()
            prepare(Path(tmp), lab)
            run(Path(sys.argv[1]).resolve(), Path(tmp))
        finally:
            lab.stop()
