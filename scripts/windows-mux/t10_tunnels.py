"""Three tunnels with -R, two from the start and one added: each carries bytes, and after the dial
program was killed under a stream all three are back; `forward rm` closes one and leaves the others."""
import socket
import sys
import threading
import time

import win32
from lab import free_port, main, until


def service(name):
    """A listener here that says its name, then gives back what it gets; its port."""
    listener = socket.create_server(("127.0.0.1", 0))

    def one(s):
        with s:
            s.sendall(name)
            try:
                while data := s.recv(65536):
                    s.sendall(data)
            except OSError:
                pass

    def serve():
        while True:
            s, _ = listener.accept()
            threading.Thread(target=one, args=(s,), daemon=True).start()

    threading.Thread(target=serve, daemon=True).start()
    return listener.getsockname()[1]


def through(port, name, data=b"x" * 100000):
    """Whether the far end of a tunnel leads to the service of `name`, with bytes both ways."""
    try:
        with socket.create_connection(("127.0.0.1", port), 3) as s:
            s.settimeout(5)
            s.sendall(data)
            want, got = name + data, b""
            while len(got) < len(want) and (more := s.recv(65536)):
                got += more
            return got == want
    except OSError:
        return False


def body(lab, report):
    names = [b"one\n", b"two\n", b"three\n"]
    near, far = [service(name) for name in names], [free_port() for _ in names]
    specs = ["127.0.0.1:%d:127.0.0.1:%d" % pair for pair in zip(far, near)]

    def forward(word, spec):
        return lab.run([lab.exe, "mux", "forward", word, "--home", lab.home, "-R", spec, lab.host()], limit=30)

    def up():
        return [through(port, name) for port, name in zip(far, names)]

    run = lab.start(extra=("-R", specs[0], "-R", specs[1]))
    added = forward("add", specs[2])
    report.check(run.rc == 0 and added.rc == 0 and until(lambda: all(up()), 10), "three tunnels, one of them added",
                 "start %s, add %s, up %s %s" % (run.rc, added.rc, up(), (run.err + added.err)[-200:]))
    slowest = 0
    good = True
    for _ in range(5):
        stream = socket.create_connection(("127.0.0.1", far[0]), 5)
        stream.settimeout(10)
        ends, moved = [], [0]

        def flow():
            try:
                while True:
                    stream.sendall(b"y" * 65536)
                    moved[0] += len(stream.recv(65536))
            except OSError as e:
                ends.append(repr(e))

        t = threading.Thread(target=flow, daemon=True)
        t.start()
        until(lambda: moved[0] > 1 << 20, 10)
        for pid, born in lab.dials_alive():
            win32.kill(pid, born, sys.executable)
        cut = time.perf_counter()
        back = until(lambda: all(up()), 30)
        slowest = max(slowest, time.perf_counter() - cut)
        stream.close()
        t.join(10)
        good = good and bool(back) and moved[0] > 1 << 20
    report.check(good and len(lab.daemons()) == 1, "all three are back after a break under a stream, 5 times",
                 "after at most %.1f s, up %s" % (slowest, up()))
    again = forward("add", specs[1])
    gone = forward("rm", specs[1])
    left = until(lambda: up() == [True, False, True], 10)
    report.check(again.rc == 0 and gone.rc == 0 and bool(left), "the same one again is no error, and rm closes one alone",
                 "add %s, rm %s, up %s" % (again.rc, gone.rc, up()))
    lab.ask("stop")
    report.check(bool(until(lambda: not any(up()), 10)), "stop closes them all")


if __name__ == "__main__":
    main("t10_tunnels", body, 240)
