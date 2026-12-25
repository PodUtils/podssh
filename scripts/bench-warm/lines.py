"""The lines of the scoreboard that need nothing but calls of a program: harmless on a machine that is in use."""

import hashlib
import subprocess
import threading
import time

from adapters import run

PATTERN = b"podssh and fastssh carry these bytes 0123456789\n"
SSHD_WINDOW = 2 << 20  # what OpenSSH's sshd grants one session (CHAN_SES_WINDOW_DEFAULT)
RATE = 100  # Mbit/s of the stand-in while a line copies


def turns(programs, rounds):
    """ABC BCA CAB ...: a disturbance hits all, and none has always the same neighbour."""
    for r in range(rounds):
        k = r % max(1, len(programs))
        yield from ((r, p) for p in programs[k:] + programs[:k])


def each_delay(ctx):
    for delay in ctx.delays:
        if ctx.lab:
            ctx.lab.set_all(delay)
        for p in ctx.programs:
            p.ready()
        yield f", {delay} ms one way" if ctx.lab else ""


def timed(ctx, name, title, words_of, repeats, n):
    for where in each_delay(ctx):
        row = ctx.score.row(name, title + where, "ms", ctx.rtt)
        got = {p.label: [[] for _ in range(repeats)] for p in ctx.programs}
        fails = dict.fromkeys(got, 0)
        words = {p.label: words_of(p) for p in ctx.programs}
        for i in range(repeats):
            for _, p in turns([p for p in ctx.programs if words[p.label]], n):
                took, code, _, _ = run(words[p.label], p.env)
                if code == 0:
                    got[p.label][i].append(took * 1000)
                else:
                    fails[p.label] += 1
        for p in ctx.programs:
            if not words[p.label]:
                ctx.score.no(row, p.label, p.stock_note)
                continue
            groups = [g for g in got[p.label] if g]
            ctx.score.put(row, p.label, sum(groups, []), fails[p.label])
            if repeats > 1:
                row["programs"][p.label]["p50_of_each_repeat"] = [round(sorted(g)[len(g) // 2], 1) for g in groups]


def warm(ctx):
    """`true` on the open connection with the program's own client, three times."""
    timed(ctx, "warm", "warm `true`, own client", lambda p: p.warm("m1", "true"), 3, ctx.n or 15)


def stock(ctx):
    """`true` with stock ssh through the program."""
    timed(ctx, "stock", "warm `true`, stock ssh through it", lambda p: p.stock("m1", "true"), 1, ctx.n or 30)


def last(ctx, text):
    """The last line of a program's stderr, for a note."""
    line = (text.splitlines() or ["no line"])[-1]
    return (line.replace(str(ctx.lab.work), "WORK") if ctx.lab else line)[:160]


def burst(ctx, count):
    if ctx.lab:
        ctx.lab.set_all(ctx.delay)
    whole = ctx.score.row(f"burst{count}", f"{count} commands at once, all done", "ms", ctx.rtt)
    single = ctx.score.row(f"burst{count}", f"{count} commands at once, each", "ms", ctx.rtt)
    got = {p.label: ([], [], [0]) for p in ctx.programs}
    why = {}
    for _, p in turns(ctx.programs, 3):
        p.ready()
        walls, ones, fails = got[p.label]
        lock, gate = threading.Lock(), threading.Barrier(count + 1)

        def one(i):
            words = p.warm("m1", f"echo {i}")
            gate.wait()
            took, code, text, err = run(words, p.env, 90)
            with lock:
                if code == 0 and text.strip() == str(i).encode():
                    ones.append(took * 1000)
                else:
                    fails[0] += 1
                    why.setdefault(p.label, f"code {code}: {last(ctx, err)}")
        threads = [threading.Thread(target=one, args=(i,)) for i in range(count)]
        for t in threads:
            t.start()
        gate.wait()
        begun = time.perf_counter()
        for t in threads:
            t.join()
        walls.append((time.perf_counter() - begun) * 1000)
    for p in ctx.programs:
        walls, ones, fails = got[p.label]
        ctx.score.put(whole, p.label, walls)
        ctx.score.put(single, p.label, ones, fails[0], why.get(p.label))


def burst40(ctx):
    """40 commands at once against MaxSessions 10."""
    burst(ctx, 40)


def burst100(ctx):
    """100 commands at once against MaxSessions 10."""
    burst(ctx, 100)


def content(size):
    return (PATTERN * (size // len(PATTERN) + 1))[:size]


def down_words(p, size):
    return p.warm("m1", f"yes '{PATTERN.decode().strip()}' | head -c {size}")


def copy_down(p, size):
    """(seconds, whether the checksum is right)."""
    t, h = time.perf_counter(), hashlib.sha256()
    q = subprocess.Popen(down_words(p, size), stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, env=p.env)
    while data := q.stdout.read(1 << 18):
        h.update(data)
    code = q.wait()
    return time.perf_counter() - t, code == 0 and h.digest() == hashlib.sha256(content(size)).digest()


def copy_up(p, size, data=None):
    data = data or content(size)
    t = time.perf_counter()
    q = subprocess.Popen(p.warm("m1", "sha256sum"), stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, env=p.env)
    try:
        text, _ = q.communicate(data, timeout=180)
    except (subprocess.TimeoutExpired, OSError):
        q.kill()
        return time.perf_counter() - t, False
    return time.perf_counter() - t, text.split()[:1] == [hashlib.sha256(data).hexdigest().encode()]


def copy(ctx):
    """--mb (48) MB down and up on one connection, with a checksum. Nothing is written to the machine's disk."""
    size = ctx.megabytes * 1000 * 1000
    if ctx.lab:
        ctx.lab.set_all(ctx.delay, RATE)
    down = ctx.lab and size * 8 / (RATE * 1e6) + ctx.rtt / 1000
    # Upwards stock sshd is the limit: it lets a session send 2 MiB, and more only a round trip later. Downwards the client sets the window.
    up = ctx.lab and max(down, -(-size // SSHD_WINDOW) * ctx.rtt / 1000)
    for word, do, floor in (("down", copy_down, down), ("up", copy_up, up)):
        row = ctx.score.row("copy", f"{ctx.megabytes} MB {word}" + (f", {RATE} Mbit/s" if ctx.lab else ""), "s", floor)
        got = {p.label: ([], [0]) for p in ctx.programs}
        for p in ctx.programs:
            p.ready()
        for _, p in turns(ctx.programs, 2):
            took, good = do(p, size)
            if good:
                got[p.label][0].append(took)
            else:
                got[p.label][1][0] += 1
        for p in ctx.programs:
            ctx.score.put(row, p.label, got[p.label][0], got[p.label][1][0])


def copyload(ctx):
    """`true` while a copy runs on the same connection, each way."""
    if ctx.lab:
        ctx.lab.set_all(ctx.delay, RATE)
    for word in ("down", "up"):
        row = ctx.score.row("copyload", f"warm `true` during a copy {word}", "ms", ctx.rtt)
        got = {p.label: ([], [0]) for p in ctx.programs}
        for _, p in turns(ctx.programs, 2):
            p.ready()
            stop, ended = threading.Event(), []

            def load():
                if word == "down":
                    q = subprocess.Popen(p.warm("m1", f"yes '{PATTERN.decode().strip()}'"), stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
                                         stderr=subprocess.DEVNULL, env=p.env)
                    while not stop.is_set() and q.stdout.read(1 << 18):
                        pass
                else:
                    q = subprocess.Popen(p.warm("m1", "cat >/dev/null"), stdin=subprocess.PIPE, stdout=subprocess.DEVNULL,
                                         stderr=subprocess.DEVNULL, env=p.env)
                    block = content(1 << 18)
                    try:
                        while not stop.is_set():
                            q.stdin.write(block)
                    except OSError:
                        pass
                ended.append(not stop.is_set())
                q.kill()  # the client that this line started, not the program
                q.wait()
            t = threading.Thread(target=load)
            t.start()
            time.sleep(1 + 4 * (ctx.rtt or 300) / 1000)
            for _ in range(8):
                took, code, _, _ = run(p.warm("m1", "true"), p.env)
                if code == 0:
                    got[p.label][0].append(took * 1000)
                else:
                    got[p.label][1][0] += 1
            stop.set()
            t.join(30)
            if ended != [False]:
                got[p.label][1][0] += 1  # the copy itself broke
            if ctx.lab:  # podssh main's master goes on reading for a client that is gone, and that would fill the way in the next turn
                p.stop()
                p.start(1)
        for p in ctx.programs:
            ctx.score.put(row, p.label, got[p.label][0], got[p.label][1][0])


HARMLESS = {"warm": warm, "stock": stock, "burst40": burst40, "copy": copy, "copyload": copyload}
