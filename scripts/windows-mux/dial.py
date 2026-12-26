"""The dial program of the tests: copies bytes between its stdin and stdout and a TCP port.

  python dial.py HOST PORT LOG [MODEFILE]

It adds a line `pid` to LOG as it starts, and to LOG-NAME where the machine has a name in a home. MODEFILE,
or MODEFILE-NAME where it is there, holds one word, read at each start:
good; silent (never answers); exit75, exit77, exit78, exit1 (a line on stderr, then the end);
flood (much stderr, then good); slow (good, after 3 s); stay (good, but goes on after its connection ended).
"""
import os
import socket
import sys
import threading
import time


def main():
    host, port, log = sys.argv[1], int(sys.argv[2]), sys.argv[3]
    machine = os.environ.get("PODSSH_MUX_MACHINE", "")
    machine = "-" + machine if machine.isalnum() else ""
    for path in {log, log + machine}:
        fd = os.open(path, os.O_WRONLY | os.O_APPEND | os.O_CREAT)
        os.write(fd, b"%d\n" % os.getpid())
        os.close(fd)
    mode, file = "good", sys.argv[4] if len(sys.argv) > 4 else ""
    if os.path.exists(file + machine):
        file += machine
    if os.path.exists(file):
        with open(file) as f:
            mode = f.read().strip() or mode
    if mode == "silent":
        time.sleep(3600)
    if mode.startswith("exit"):
        sys.stderr.write("dial: first line\ndial: the reason of %s\n" % mode)
        sys.stderr.flush()
        os._exit(int(mode[4:]))
    if mode == "flood":
        for i in range(20000):
            sys.stderr.write("dial: line %d of much that nobody needs %s\n" % (i, "x" * 60))
        sys.stderr.flush()
    if mode == "slow":
        time.sleep(3)
    s = socket.create_connection((host, port), 10)
    s.settimeout(None)
    s.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)

    def up():
        while True:
            data = os.read(0, 65536)
            if not data:
                break
            s.sendall(data)
        if mode != "stay":
            os._exit(0)

    threading.Thread(target=up, daemon=True).start()
    try:
        while True:
            data = s.recv(65536)
            if not data:
                break
            view = memoryview(data)
            while view:
                view = view[os.write(1, view):]
    except OSError as e:
        sys.stderr.write("dial: %s\n" % e)
        sys.stderr.flush()
    if mode == "stay":
        time.sleep(3600)
    os._exit(0)


main()
