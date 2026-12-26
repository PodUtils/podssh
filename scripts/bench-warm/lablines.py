"""The lines that start, cut and kill things: only against the stand-in."""

import os
import shutil
import socket
import subprocess
import threading
import time

from adapters import run, spread
from lab import free_port
from lines import last, turns
from score import cpu_ns, memory

LIMIT = 30  # seconds after which a thing did not come back


def first(ctx):
    """The first connection: with the program running, and with nothing running."""
    ctx.lab.set_all(ctx.delay)
    floor = 4 * ctx.rtt  # TCP, key exchange, login, command: no stock sshd takes them in fewer round trips
    row = ctx.score.row("first", "first connection, program running", "ms", floor)
    able = [p for p in ctx.programs if p.add_first("m2")]
    got = {p.label: ([], [0]) for p in able}
    for p in able:
        p.ready()
    for _, p in turns(able, ctx.n or 6):
        begun = time.perf_counter()
        run(p.add_first("m2"), p.env)
        code = run(p.warm("m2", "true"), p.env, 60)[1]
        took = (time.perf_counter() - begun) * 1000
        got[p.label][0].append(took) if code == 0 else got[p.label][1].__setitem__(0, got[p.label][1][0] + 1)
        p.forget("m2")
    for p in ctx.programs:
        ctx.score.put(row, p.label, got[p.label][0], got[p.label][1][0]) if p in able else ctx.score.no(row, p.label, p.first_note)
    row = ctx.score.row("first", "first connection, nothing running", "ms", floor)
    got = {p.label: ([], [0]) for p in ctx.programs}
    for _, p in turns(ctx.programs, ctx.n or 6):
        p.stop()
        begun, code = time.perf_counter(), 0
        for words in p.cold("m1"):
            code = code or run(words, p.env, 60, out=-3)[1]
        took = (time.perf_counter() - begun) * 1000
        got[p.label][0].append(took) if code == 0 else got[p.label][1].__setitem__(0, got[p.label][1][0] + 1)
    for p in ctx.programs:
        ctx.score.put(row, p.label, got[p.label][0], got[p.label][1][0])


def killed(ctx):
    """All sshd sessions of the machine are killed; commands follow each other until one works."""
    ctx.lab.set_all(ctx.delay)
    row = ctx.score.row("killed", "sshd sessions killed, until a command works", "ms", 4.5 * ctx.rtt)
    lost_row = ctx.score.row("killed", "commands lost meanwhile", "count", 0)
    got = {p.label: ([], [], {}) for p in ctx.programs}
    for _, p in turns(ctx.programs, ctx.n or 6):
        times, lost, no = got[p.label]
        if no:
            continue
        p.ready()
        ctx.lab.end_sessions(p.name)
        begun, failed = time.perf_counter(), 0
        while True:
            _, code, _, err = run(p.warm("m1", "true"), p.env, LIMIT)
            now = time.perf_counter() - begun
            if code == 0:
                times.append(now * 1000)
                lost.append(failed)
                break
            failed += 1
            if now > 8:
                no["why"] = f"does not come back by itself (8 s): {last(ctx, err)}"
                break
            time.sleep(0.05)
    for p in ctx.programs:
        times, lost, no = got[p.label]
        for r, values in ((row, times), (lost_row, lost)):
            ctx.score.no(r, p.label, no["why"]) if no else ctx.score.put(r, p.label, values)


class Local:
    """What a tunnel leads to: it gives a word to each connection."""

    def __init__(self):
        self.s = socket.create_server(("127.0.0.1", 0), backlog=64)
        self.port = self.s.getsockname()[1]
        threading.Thread(target=self.serve, daemon=True).start()

    def serve(self):
        while True:
            try:
                c, _ = self.s.accept()
            except OSError:
                return
            c.sendall(b"here")
            c.close()

    @staticmethod
    def asked(port, limit):
        """Whether the word arrives through the machine's port."""
        try:
            with socket.create_connection(("127.0.0.1", port), limit) as c:
                c.settimeout(limit)
                return c.recv(4) == b"here"
        except OSError:
            return False

    def until(self, port, limit, ask):
        begun = time.perf_counter()
        while time.perf_counter() - begun < limit:
            if self.asked(port, ask):
                return time.perf_counter() - begun
            time.sleep(0.02)
        return None


def tunnel(ctx):
    """A standing reverse tunnel comes back: after a cut, after its program was killed, and while the far sshd still holds the port."""
    ctx.lab.set_all(ctx.delay)
    local, rtt = Local(), ctx.rtt / 1000
    floor = 4.5 * ctx.rtt  # TCP, key exchange, login, half for the request, one to carry the word
    ways = (("after a cut", lambda p: ctx.lab.tell("cut", p.name), 4, LIMIT),
            ("after its program was killed", lambda p: p.kill_program(), 3, 10),
            ("the far sshd still holds the port", lambda p: ctx.lab.tell("halfcut", p.name), 1, LIMIT))
    for title, harm, rounds, limit in ways:
        row = ctx.score.row("tunnel", f"reverse tunnel back, {title}", "ms", floor)
        got = {p.label: ([], {}) for p in ctx.programs}
        for _, p in turns(ctx.programs, rounds):
            times, no = got[p.label]
            if no:
                continue
            p.ready()
            far = free_port()
            if not p.tunnel(far, local.port):
                no["why"] = p.tunnel_note
                continue
            if local.until(far, 20, 2 + 3 * rtt) is None:
                no["why"] = "the tunnel did not come up at all"
                continue
            harm(p)
            ctx.trace(f"{p.label}: {title}")
            took = local.until(far, limit, 1 + 3 * rtt)
            if took is None:
                no["why"] = f"not back within {limit} s"
            else:
                times.append(took * 1000)
            ctx.trace(f"{p.label}: {took}")
            ctx.lab.tell("reap")
            p.tunnel_off(far)
        for p in ctx.programs:
            times, no = got[p.label]
            ctx.score.no(row, p.label, no["why"]) if no else ctx.score.put(row, p.label, times)


def frozen(ctx):
    """The open connection stands still for 20 s and nothing is closed; a new one would work. A command of 6 s runs meanwhile."""
    ctx.lab.set_all(ctx.delay)
    row = ctx.score.row("frozen", "frozen 20 s: the running command ends well", "s", 21 + 2 * ctx.rtt / 1000)  # it starts that long before
    new = ctx.score.row("frozen", "frozen 20 s: new commands meanwhile", "ms", ctx.rtt)
    results = {}

    def one(p):
        long_one, new_ones, failed, gave_up = [], [], [], []

        def runs():
            begun = time.perf_counter()
            _, code, text, err = run(p.warm("m1", "sleep 6; echo done"), p.env, 60)
            if code == 0 and text.strip() == b"done":
                long_one.append(time.perf_counter() - begun)
            else:
                gave_up.append(f"the running command is lost after {time.perf_counter() - begun:.0f} s, code {code}: {last(ctx, err)}")
        t = threading.Thread(target=runs)
        t.start()
        time.sleep(1 + 2 * ctx.rtt / 1000)
        ctx.lab.tell("freeze", p.name, 20)
        # One each second, none waits for another: one that was sent into the frozen connection must not hide how the later ones do.
        order = []

        def new_one(second):
            took, code, _, _ = run(p.warm("m1", "true"), p.env, 40)
            (new_ones if code == 0 else failed).append(took * 1000)
            order.append((second, round(took * 1000), code))
        asks = [threading.Thread(target=new_one, args=(i,)) for i in range(19)]
        for a in asks:
            a.start()
            time.sleep(1)
        for a in asks:
            a.join()
        row.setdefault("new_commands", {})[p.label] = sorted(order)
        t.join()
        results[p.label] = long_one, new_ones, failed, gave_up
    for p in ctx.programs:
        p.ready()
    threads = [threading.Thread(target=one, args=(p,)) for p in ctx.programs]  # each has its own machine and its own way
    for t in threads:
        t.start()
    for t in threads:
        t.join()
    for p in ctx.programs:
        long_one, new_ones, failed, gave_up = results[p.label]
        ctx.score.no(row, p.label, gave_up[0]) if gave_up else ctx.score.put(row, p.label, long_one)
        slowest = f"the slowest new command took {max(new_ones + failed) / 1000:.1f} s" + (", and that one failed" if max(failed, default=0) > max(new_ones, default=0) else "")
        ctx.score.put(new, p.label, new_ones, len(failed), slowest)


def keyecho(ctx):
    """A key on a pty until its echo is back. What a program shows before that (prediction) is NOT measured here: see README."""
    import pty
    import select
    import tty
    ctx.lab.set_all(ctx.delay)
    row = ctx.score.row("keyecho", "key echo, real, without prediction", "ms", ctx.rtt)
    got = {p.label: ([], [0]) for p in ctx.programs}
    open_ones = {}
    able = [p for p in ctx.programs if p.has_tty]
    for p in ctx.programs:
        if p not in able:
            ctx.score.no(row, p.label, "it gives no pty yet")
    for p in able:
        p.ready()
        near, far = pty.openpty()
        tty.setraw(near)
        q = subprocess.Popen(p.warm("m1", "cat", tty=True), stdin=far, stdout=far, stderr=subprocess.DEVNULL, env=p.env, start_new_session=True)
        os.close(far)
        open_ones[p.label] = near, q
    time.sleep(2 + 6 * ctx.rtt / 1000)
    for i, p in turns(able, ctx.n or 25):
        near, _ = open_ones[p.label]
        while select.select([near], [], [], 0)[0]:
            os.read(near, 4096)
        key = bytes([97 + i % 26])
        begun, seen = time.perf_counter(), b""
        os.write(near, key)
        while key not in seen and select.select([near], [], [], 5)[0]:
            seen += os.read(near, 4096)
        if key in seen:
            got[p.label][0].append((time.perf_counter() - begun) * 1000)
        else:
            got[p.label][1][0] += 1
    for p in able:
        near, q = open_ones[p.label]
        q.kill()
        q.wait()
        os.close(near)
        ctx.score.put(row, p.label, *[got[p.label][0], got[p.label][1][0]])


def restart(ctx):
    """Another build takes over while 4 callers send commands and one long command runs."""
    ctx.lab.set_all(ctx.delay)
    worst = ctx.score.row("restart", "restart under load: the longest wait of a command", "ms", ctx.rtt)
    lost = ctx.score.row("restart", "restart under load: commands lost", "count", 0)
    for p in ctx.programs:
        builds = ctx.builds.get(p.name)
        if not builds:
            for r in (worst, lost):
                ctx.score.no(r, p.label, p.restart_note)
            continue
        waits, losses, sent = [], [], 0
        for i in range(2):
            p.ready()
            stop, took, failed = threading.Event(), [], []

            def caller():
                while not stop.is_set():
                    t, code, _, _ = run(p.warm("m1", "true"), p.env)
                    (took if code == 0 else failed).append(t * 1000)

            def long_one():
                if run(p.warm("m1", "sleep 5; echo done"), p.env)[2].strip() != b"done":
                    failed.append(0)
            threads = [threading.Thread(target=f) for f in (caller, caller, caller, caller, long_one)]
            for t in threads:
                t.start()
            time.sleep(1.5)
            code = p.restart(builds[(i + 1) % 2])
            time.sleep(2.5)
            stop.set()
            for t in threads:
                t.join()
            waits.append(max(took))
            losses.append(len(failed) + (code != 0))
            sent += len(took) + len(failed)
        ctx.score.put(worst, p.label, waits)
        ctx.score.put(lost, p.label, losses, note=f"of {sent} commands in two restarts; the one of 5 s that ran across it counts too")


def many(ctx):
    """40 machines: memory, processor time at rest over 30 s, processes. The helpers that are the way have a row of their own."""
    count = 40
    ctx.lab.set_all(ctx.delay)
    rows = [ctx.score.row("many", f"{count} machines: {t}", u, f) for t, u, f in (
        ("memory, PSS", "MiB", None), ("memory, private", "MiB", None), ("memory of the helpers that are the way, PSS", "MiB", None), ("processor at rest", "ms a s", 0), ("processes", "count", 1),
        ("a command on each works", "count", count))]
    for p in ctx.programs:
        p.stop()
        p.start(count)
    good = {p.label: sum(spread(p.ok, p.machines(count))) for p in ctx.programs}
    time.sleep(15)
    pids = {p.label: p.all_pids() for p in ctx.programs}
    before = {k: sum(map(cpu_ns, v)) for k, v in pids.items()}
    time.sleep(30)
    for p in ctx.programs:
        mine = pids[p.label]
        pss, private = memory(mine)
        cpu = (sum(map(cpu_ns, mine)) - before[p.label]) / 30e6
        way = p.way_pids()
        for r, v in zip(rows, (pss, private, memory(way)[0], cpu, len(mine), good[p.label])):
            ctx.score.put(r, p.label, [v])
        rows[2]["programs"][p.label]["note"] = f"{len(way)} helpers (`netdelay pipe`), one for each machine" if way else "it goes to the way by itself"
    for p in ctx.programs:
        p.stop()


def size(ctx):
    """The program's file."""
    row = ctx.score.row("size", "size of the program", "MB")
    for p in ctx.programs:
        ctx.score.put(row, p.label, [os.path.getsize(shutil.which(p.binary)) / 1e6])


def idle(ctx):
    """Bytes of one connection at rest, both ways, over two minutes, for an hour."""
    ctx.lab.set_all(ctx.delay)
    row = ctx.score.row("idle", "bytes at rest for one machine in an hour (from 2 min)", "kB", 0)
    for p in ctx.programs:
        p.stop()
        p.start(1)
        p.ready()
    time.sleep(3)
    read = lambda: {p.label: sum(ctx.lab.tell("stats", p.name)[k] for k in ("up", "down")) for p in ctx.programs}
    before = read()
    time.sleep(120)
    after = read()
    for p in ctx.programs:
        n = after[p.label] - before[p.label]
        ctx.score.put(row, p.label, [n * 30 / 1000], note=None if n else "it sends nothing, so it does not notice a dead connection either")


LAB = {"first": first, "killed": killed, "tunnel": tunnel, "frozen": frozen, "keyecho": keyecho, "restart": restart, "many": many,
       "size": size, "idle": idle}
