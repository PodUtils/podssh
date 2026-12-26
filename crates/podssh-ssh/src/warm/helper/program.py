# The helper of a podssh mux where the machine has no podssh: loopback
# listeners and connections over stdin and stdout. The frames are those of
# wire.rs. It ends with its session, and leaves nothing behind.
import errno, ipaddress, os, queue, socket, struct, sys, threading

HEAD = struct.Struct(">cII")
WINDOW = 2 << 20
streams, listeners = {}, {}
wire = threading.Lock()
count = [1]


def send(kind, number, data=b""):
    view = memoryview(HEAD.pack(kind, number, len(data)) + data)
    try:
        with wire:
            while view:
                view = view[os.write(1, view):]
    except OSError:
        os._exit(0)


def refuse(number, e):
    code = {errno.EADDRINUSE: b"u", errno.EACCES: b"a"}.get(getattr(e, "errno", 0), b"o")
    send(b"N", number, code + str(getattr(e, "strerror", None) or e).encode()[:1000])


class Stream:
    def __init__(self, number, sock):
        self.number, self.sock = number, sock
        self.credit, self.halves, self.over = WINDOW, 0, False
        # The end of the input came: what waits before it still goes out. Then
        # the mux closed the stream; and all of the input is written.
        self.whole = self.gone = self.written = False
        self.turn, self.queue = threading.Condition(), queue.Queue()
        sock.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
        streams[number] = self

    def start(self):
        for way in (self.down, self.up):
            threading.Thread(target=way, daemon=True).start()

    def down(self):
        took = 0
        while True:
            data = self.queue.get()
            try:
                if data is None:
                    self.sock.shutdown(socket.SHUT_WR)
                    with self.turn:
                        self.written = True
                    return self.half()
                self.sock.sendall(data)
            except OSError:
                return self.end()
            took += len(data)
            if took >= WINDOW // 4:
                send(b"W", self.number, struct.pack(">I", took))
                took = 0

    def up(self):
        while True:
            try:
                data = self.sock.recv(32768)
            except OSError:
                return self.end()
            if not data:
                if not self.over:
                    send(b"E", self.number)
                return self.half()
            with self.turn:
                while self.credit < len(data) and not self.over:
                    self.turn.wait()
                self.credit -= len(data)
                if self.over:
                    return
            send(b"D", self.number, data)

    def took(self, n):
        with self.turn:
            self.credit += n
            self.turn.notify_all()

    def half(self):
        with self.turn:
            self.halves += 1
            if self.halves < 2 and not (self.gone and self.written):
                return
        self.end()

    def close(self):
        with self.turn:
            self.gone = True
            if self.whole and not self.written:
                return
        self.end()

    def end(self):
        with self.turn:
            if self.over:
                return
            self.over = True
            self.turn.notify_all()
        streams.pop(self.number, None)
        # It wakes the thread that waits in recv.
        try:
            self.sock.shutdown(socket.SHUT_RDWR)
        except OSError:
            pass
        self.queue.put(None)
        self.sock.close()
        send(b"X", self.number)


def accept(number, server):
    while True:
        try:
            sock, address = server.accept()
        except OSError as e:
            if number not in listeners or e.errno in (errno.EBADF, errno.EINVAL):
                return
            continue
        with wire:
            mine = count[0]
            count[0] += 2
        stream = Stream(mine, sock)
        send(b"O", mine, struct.pack(">II", number, address[1]) + address[0].encode())
        stream.start()


def listen(number, port):
    server = socket.socket()
    try:
        server.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
        server.bind(("127.0.0.1", port))
        server.listen(128)
    except (OSError, OverflowError) as e:
        server.close()
        return refuse(number, e)
    listeners[number] = server
    send(b"l", number, struct.pack(">I", server.getsockname()[1]))
    threading.Thread(target=accept, args=(number, server), daemon=True).start()


def unlisten(number):
    server = listeners.pop(number, None)
    if server:
        try:
            server.shutdown(socket.SHUT_RDWR)
        except OSError:
            pass
        server.close()
    send(b"u", number)


def connect(number, port, host):
    try:
        # No resolver is asked: a name could lead elsewhere.
        hosts = ["127.0.0.1", "::1"] if host == "localhost" else [host]
        try:
            here = all(ipaddress.ip_address(one).is_loopback for one in hosts)
        except ValueError:
            here = False
        if not here:
            raise OSError(errno.EACCES, "the helper connects to this machine only")
        try:
            sock = socket.create_connection((hosts[0], port), 20)
        except OSError:
            if len(hosts) == 1:
                raise
            sock = socket.create_connection((hosts[1], port), 20)
        sock.settimeout(None)
    except (OSError, OverflowError, UnicodeError) as e:
        return refuse(number, e)
    stream = Stream(number, sock)
    send(b"c", number)
    stream.start()


def mark():
    try:
        with open("/proc/self/stat") as stat, open("/proc/sys/kernel/random/boot_id") as boot:
            return "%d:%s:%s" % (os.getpid(), stat.read().rsplit(") ", 1)[1].split()[19], boot.read().strip())
    except (OSError, IndexError):
        return "-"


def main():
    send(b"H", 0, ("1 " + mark() + " python3").encode())
    source = os.fdopen(0, "rb")
    while True:
        head = source.read(9)
        if len(head) < 9:
            os._exit(0)
        kind, number, size = HEAD.unpack(head)
        data = source.read(size)
        stream = streams.get(number)
        if kind == b"L":
            listen(number, *struct.unpack(">I", data))
        elif kind == b"U":
            unlisten(number)
        elif kind == b"C":
            port, host = struct.unpack(">I", data[:4])[0], data[4:].decode("utf-8", "replace")
            threading.Thread(target=connect, args=(number, port, host), daemon=True).start()
        elif not stream:
            pass
        elif kind == b"D":
            stream.queue.put(data)
        elif kind == b"E":
            stream.whole = True
            stream.queue.put(None)
        elif kind == b"W":
            stream.took(*struct.unpack(">I", data))
        elif kind == b"X":
            stream.close()


main()
