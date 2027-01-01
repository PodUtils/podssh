#!/usr/bin/env python3
"""bench.py: copies of podssh beside stock scp and rsync, over a way with a delay and a loss of its own (T-1309).

Two network namespaces, a veth pair between them, `tc netem` on both ends, and a stock sshd in the far one. Each case copies into a
new place and has a limit of time: a copy that the limit ends is counted by what had arrived (marked `cut`). One case runs at a time.
Needs Linux, Python 3, iproute2, ethtool, OpenSSH and `sudo` with no password. It makes and removes the namespaces `pcpa` and `pcpb`.

    python3 bench.py --work DIR --podssh now=/path/podssh --net 285:0 --case small-up,big-down --tool scp,rsync,now,now:-par4
"""

import argparse
import hashlib
import json
import os
import random
import shutil
import signal
import subprocess
import sys
import time
from pathlib import Path

NEAR, FAR = "pcpa", "pcpb"
NEAR_IP, FAR_IP = "10.231.7.1", "10.231.7.2"
PORT = 2299
SECOND = 2300  # The same sshd once more, as the second server of a copy between two.


def sudo(*words, check=True):
    return subprocess.run(["sudo", "-n", *words], check=check, capture_output=True, text=True)


def down():
    for ns in (NEAR, FAR):
        pids = sudo("ip", "netns", "pids", ns, check=False).stdout.split()
        if pids:
            sudo("kill", "-9", *pids, check=False)
        sudo("ip", "netns", "del", ns, check=False)


def up(congestion):
    down()
    for ns in (NEAR, FAR):
        sudo("ip", "netns", "add", ns)
    sudo("ip", "link", "add", "pcp0", "netns", NEAR, "type", "veth", "peer", "name", "pcp1", "netns", FAR)
    for ns, dev, ip in ((NEAR, "pcp0", NEAR_IP), (FAR, "pcp1", FAR_IP)):
        run = ("ip", "netns", "exec", ns)
        sudo(*run, "ip", "link", "set", "lo", "up")
        sudo(*run, "ip", "addr", "add", ip + "/24", "dev", dev)
        sudo(*run, "ip", "link", "set", dev, "up")
        # A packet of netem is one of the wire, not a bundle of 64 KiB.
        sudo(*run, "ethtool", "-K", dev, "tso", "off", "gso", "off", "gro", "off", check=False)
        # By the route, as a host's sysctl lets a namespace choose only what the whole host allows.
        sudo(*run, "ip", "route", "replace", "10.231.7.0/24", "dev", dev, "src", ip, "congctl", congestion)


def shape(rtt, loss):
    for ns, dev in ((NEAR, "pcp0"), (FAR, "pcp1")):
        words = ["netem", "delay", f"{rtt / 2}ms", "limit", "200000"] + (["loss", f"{loss}%"] if loss else [])
        sudo("ip", "netns", "exec", ns, "tc", "qdisc", "replace", "dev", dev, "root", *words)


def sshd(work):
    for name in ("host", "user"):
        if not (work / name).exists():
            subprocess.run(["ssh-keygen", "-q", "-t", "ed25519", "-N", "", "-f", str(work / name)], check=True)
    shutil.copy(work / "user.pub", work / "authorized")
    os.chmod(work / "authorized", 0o600)
    conf = work / "sshd_config"
    conf.write_text(
        f"ListenAddress {FAR_IP}:{PORT}\nListenAddress {FAR_IP}:{SECOND}\nHostKey {work}/host\nAuthorizedKeysFile {work}/authorized\nPidFile none\n"
        "StrictModes no\nUsePAM no\nPasswordAuthentication no\nSubsystem sftp internal-sftp\nMaxStartups 100\n"
    )
    log = open(work / "sshd.log", "ab")
    user = os.environ["USER"] if "USER" in os.environ else subprocess.check_output(["id", "-un"], text=True).strip()
    subprocess.Popen(
        ["sudo", "-n", "ip", "netns", "exec", FAR, "sudo", "-u", user, shutil.which("sshd") or "/usr/sbin/sshd", "-D", "-e", "-f",
         str(conf)], stdin=subprocess.DEVNULL, stdout=log, stderr=log, start_new_session=True)
    key = (work / "host.pub").read_text().split()
    (work / "known").write_text("".join(f"[{FAR_IP}]:{port} {key[0]} {key[1]}\n" for port in (PORT, SECOND)))
    return user


def made(path, make):
    if not path.exists():
        part = path.with_name(path.name + ".making")
        shutil.rmtree(part, ignore_errors=True)
        make(part)
        part.rename(path)
    return path


def many(count, folders):
    def make(at):
        rnd = random.Random(7)
        for i in range(count):
            folder = at / f"d{i % folders:03d}"
            folder.mkdir(parents=True, exist_ok=True)
            (folder / f"f{i:05d}.txt").write_bytes(rnd.randbytes(rnd.randint(200, 8000)))
    return make


def big(size):
    def make(at):
        at.mkdir(parents=True)
        with open(at / "big.bin", "wb") as f:
            for _ in range(size >> 20):
                f.write(os.urandom(1 << 20))
    return make


def measure(path):
    """The files that have their names, and the bytes on the disk."""
    files = size = 0
    for root, _, names in os.walk(path):
        for name in names:
            try:
                size += os.stat(os.path.join(root, name)).st_blocks * 512
            except OSError:
                continue
            files += not name.startswith(".")
    return files, size


def digest(path):
    sums = []
    for root, _, names in os.walk(path):
        for name in names:
            full = os.path.join(root, name)
            with open(full, "rb") as f:
                sums.append((os.path.relpath(full, path), hashlib.file_digest(f, "sha256").hexdigest()))
    return sorted(sums)


def command(tool, programs, work, src, dst, way, user):
    upward = way == "up"
    opts = ["-i", f"{work}/user", "-o", f"UserKnownHostsFile={work}/known", "-o", "IdentitiesOnly=yes", "-o", "BatchMode=yes"]
    far = f"{user}@{FAR_IP}:"
    a, b = (f"{src}/.", f"{far}{dst}") if upward else (f"{far}{src}/.", str(dst))
    if way == "across":
        a, b = (f"scp://{user}@{FAR_IP}:{port}/{path}" for port, path in ((PORT, f"{src}/."), (SECOND, dst)))
    if tool == "scp":
        if way == "across":
            return ["scp", "-3", "-q", "-r", "-F", "none", *opts, a, b]
        return ["scp", "-q", "-r", "-P", str(PORT), "-F", "none", *opts, a, b]
    if tool == "rsync":
        ssh = " ".join(["ssh", "-F", "none", "-p", str(PORT), *opts])
        return ["rsync", "-rp", "-e", ssh, a[:-1], b + "/"]
    name, _, extra = tool.partition(":")
    return [programs[name], "cp", "-q", "-r", "--timeout", "1h", "--direct", "--port", str(PORT), "-F", "none", *opts, *extra.split(), a, b]


def case(args, programs, work, user, tool, name, rtt, loss, size):
    kind, way = name.split("-")
    src = made(work / f"small-{args.files}", many(args.files, args.folders)) if kind == "small" else made(work / f"big-{size}", big(size << 20))
    dst = work / "dst" / f"{os.getpid()}-{time.monotonic_ns()}"
    dst.mkdir(parents=True)
    words = command(tool, programs, work, src, dst, way, user)
    env = ["env", f"HOME={work}/home", f"XDG_CACHE_HOME={work}/cache", "PATH=" + os.environ["PATH"]]
    (work / "home").mkdir(exist_ok=True)
    full = ["sudo", "-n", "ip", "netns", "exec", NEAR, "sudo", "-u", user, *env, "timeout", "-s", "KILL", str(args.limit), *words]
    began = time.monotonic()
    ran = subprocess.run(full, stdin=subprocess.DEVNULL, capture_output=True, text=True)
    took = time.monotonic() - began
    cut = ran.returncode in (137, -9)
    files, size_done = measure(dst)
    if not cut and ran.returncode == 0:
        want = digest(src)
        if digest(dst) != want:
            ran.returncode = -99
        size_done = sum(os.path.getsize(src / rel) for rel, _ in want)
    shutil.rmtree(dst, ignore_errors=True)
    row = {"rtt": rtt, "loss": loss, "case": name, "tool": tool, "s": round(took, 2), "files": files, "mb": round(size_done / 1e6, 1),
           "mb_s": round(size_done / 1e6 / took, 2), "files_s": round(files / took, 1), "cut": cut, "exit": ran.returncode,
           "load": round(os.getloadavg()[0], 1)}
    if ran.returncode not in (0, 137, -9):
        row["said"] = ran.stderr[-400:]
    return row


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--work", required=True)
    p.add_argument("--podssh", action="append", default=[])
    p.add_argument("--net", default="1:0,50:0,285:0,50:1,285:1")
    p.add_argument("--case", default="big-up,big-down,small-up,small-down")
    p.add_argument("--tool", default="scp,rsync")
    p.add_argument("--size", default="1:1024,50:512,285:256", help="RTT:MB of the large file; a loss takes a quarter")
    p.add_argument("--files", type=int, default=2000)
    p.add_argument("--folders", type=int, default=40)
    p.add_argument("--limit", type=int, default=45)
    p.add_argument("--congestion", default="cubic")
    p.add_argument("--out", default="result.jsonl")
    args = p.parse_args()
    work = Path(args.work).resolve()
    work.mkdir(parents=True, exist_ok=True)
    programs = dict(one.split("=", 1) for one in args.podssh)
    sizes = {int(a): int(b) for a, b in (one.split(":") for one in args.size.split(","))}
    signal.signal(signal.SIGTERM, lambda *_: sys.exit(143))
    up(args.congestion)
    try:
        user = sshd(work)
        time.sleep(0.5)
        for net in args.net.split(","):
            rtt, loss = (float(x) for x in net.split(":"))
            shape(rtt, loss)
            for name in args.case.split(","):
                size = sizes[int(rtt)] // (4 if loss else 1)
                for tool in args.tool.split(","):
                    row = case(args, programs, work, user, tool, name, rtt, loss, size)
                    with open(work / args.out, "a", encoding="utf-8") as f:
                        f.write(json.dumps(row) + "\n")
                    print(f"{rtt:g} ms {loss:g}% {name:10} {tool:24} {row['s']:7.2f} s {row['mb_s']:8.2f} MB/s {row['files_s']:7.1f} files/s"
                          f" {'cut ' if row['cut'] else ''}{'EXIT ' + str(row['exit']) if row['exit'] not in (0, 137, -9) else ''}", flush=True)
    finally:
        down()


if __name__ == "__main__":
    main()
