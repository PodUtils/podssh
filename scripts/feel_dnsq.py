#!/usr/bin/env python3
"""The DNS side of the dns row of scripts/feel-matrix.py (T-1096): a query
client for `podssh pipe 'exec:...' udp:node:NAME`, and a stand-in DNS server
for a host with no dnsmasq. Standard library only.

query   Sends A queries one at a time and times each answer: a warm-up that
        waits for the road, N idle queries, then (after the harness says GO
        by a file) N queries while the harness runs a bulk copy on the
        same road. Its stdin and stdout are the pipe's: a datagram socket
        (Unix: each send is one datagram) or, where the pipe could not make
        one, pipes that carry each datagram after its length in two bytes,
        big-endian. The figures go to --out as JSON, written whole.
serve   Answers each A query for any name with 192.0.2.1 on 127.0.0.1:PORT.
--self-test   The two against each other on the loopback, with no podssh;
        a server that answers a wrong id must show as lost queries.
"""

import argparse
import json
import math
import os
import select
import socket
import struct
import sys
import threading
import time

TIMEOUT = 5.0  # a query with no answer in this long is lost
GAP = 0.1  # between two queries: a user's lookups are not a flood
WARMUP_LIMIT = 40.0
PHASE_LIMIT = 240.0  # a phase ends at this, whatever it has sent
GO_LIMIT = 300.0
ANSWER = bytes([192, 0, 2, 1])


def query_packet(qid, name):
    """An A query for `name`, recursion desired."""
    labels = b"".join(bytes([len(p)]) + p.encode("ascii") for p in name.split("."))
    return struct.pack(">HHHHHH", qid, 0x0100, 1, 0, 0, 0) + labels + b"\0" + struct.pack(">HH", 1, 1)


def answers(packet, qid):
    """True when `packet` is a successful answer to query `qid`; a short
    packet, another id, a query or an error code is not."""
    if len(packet) < 12:
        return False
    got, flags, _, an = struct.unpack(">HHHH", packet[:8])
    return got == qid and flags & 0x8000 != 0 and flags & 0xF == 0 and an >= 1


def reply_packet(packet):
    """The server's answer to a query: its question, one A record."""
    if len(packet) < 12:
        return None
    question = packet[12:]
    return (packet[:2] + struct.pack(">HHHHH", 0x8180, 1, 1, 0, 0) + question
            + struct.pack(">HHHIH", 0xC00C, 1, 1, 60, 4) + ANSWER)


def rank(sorted_values, p):
    """The value at nearest rank p of an ascending list, as podssh ping ranks."""
    return sorted_values[min(max(math.ceil(p * len(sorted_values)), 1), len(sorted_values)) - 1]


def summary(phase):
    """p50, p99 and max of a phase's answers in ms, a lost query counted as
    TIMEOUT so that loss shows in the tail; `lost` and `sent` as they are."""
    values = sorted(phase["ms"] + [TIMEOUT * 1000] * phase["lost"])
    figures = {"sent": phase["sent"], "answered": len(phase["ms"]), "lost": phase["lost"]}
    if values:
        figures.update(p50_ms=rank(values, 0.50), p99_ms=rank(values, 0.99), max_ms=values[-1])
    return figures


class Datagrams:
    """One query at a time over a datagram socket."""

    def __init__(self, sock):
        self.sock = sock

    def send(self, data):
        self.sock.send(data)

    def recv(self, limit):
        """One datagram within `limit` seconds, or None."""
        self.sock.settimeout(max(limit, 0.001))
        try:
            return self.sock.recv(65535)
        except (socket.timeout, BlockingIOError):
            return None


class Framed:
    """The pipe's fallback: a length of two bytes, then the datagram."""

    def __init__(self, rfd, wfd):
        self.rfd, self.wfd, self.buf = rfd, wfd, b""

    def send(self, data):
        os.write(self.wfd, struct.pack(">H", len(data)) + data)

    def recv(self, limit):
        deadline = time.monotonic() + limit
        while True:
            if len(self.buf) >= 2:
                size = struct.unpack(">H", self.buf[:2])[0]
                if len(self.buf) >= 2 + size:
                    data, self.buf = self.buf[2:2 + size], self.buf[2 + size:]
                    return data
            wait = deadline - time.monotonic()
            if wait <= 0 or not select.select([self.rfd], [], [], wait)[0]:
                return None
            more = os.read(self.rfd, 65536)
            if not more:
                raise EOFError("the pipe ended")
            self.buf += more


def stdio():
    """The pipe's end: the datagram socket on stdin, else framed pipes."""
    try:
        sock = socket.socket(fileno=os.dup(0))
        if sock.type == socket.SOCK_DGRAM:
            return Datagrams(sock)
    except OSError:
        pass
    return Framed(0, 1)


def ask(wire, qid, name, limit=TIMEOUT):
    """The ms of one query's answer, or None when none came within `limit`.
    Late answers of earlier queries carry another id and are skipped."""
    started = time.monotonic()
    wire.send(query_packet(qid, name))
    while True:
        left = limit - (time.monotonic() - started)
        if left <= 0:
            return None
        packet = wire.recv(left)
        if packet is None:
            return None
        if answers(packet, qid):
            return round((time.monotonic() - started) * 1000, 1)


def phase(wire, queries, base):
    """`queries` queries, GAP apart, within PHASE_LIMIT; the phase's figures."""
    got = {"sent": 0, "lost": 0, "ms": []}
    began = time.monotonic()
    for i in range(queries):
        if time.monotonic() - began > PHASE_LIMIT:
            break
        ms = ask(wire, (base + i) & 0xFFFF, f"q{base + i}.lab.test")
        got["sent"] += 1
        if ms is None:
            got["lost"] += 1
        else:
            got["ms"].append(ms)
        time.sleep(GAP)
    return got


def warmup(wire):
    """Wait for the road: a query again every 2 s until one is answered."""
    deadline = time.monotonic() + WARMUP_LIMIT
    while time.monotonic() < deadline:
        if ask(wire, 1, "warmup.lab.test", 2.0) is not None:
            return True
    return False


def write_whole(path, doc):
    tmp = f"{path}.tmp"
    with open(tmp, "w", encoding="utf-8") as f:
        json.dump(doc, f, indent=1)
        f.write("\n")
    os.replace(tmp, path)


def wait_for(path, limit):
    deadline = time.monotonic() + limit
    while not os.path.exists(path):
        if time.monotonic() > deadline:
            return False
        time.sleep(0.1)
    return True


def run_query(wire, args):
    """The whole run; the exit code: 0 measured, 3 no road, 4 no GO."""
    doc = {"schema": 1, "timeout_ms": TIMEOUT * 1000, "gap_ms": GAP * 1000}
    if not warmup(wire):
        doc["error"] = f"no answer within {WARMUP_LIMIT:.0f} s of the first query"
        write_whole(args.out, doc)
        return 3
    doc["idle"] = summary(phase(wire, args.queries, 1000))
    open(args.idle_done, "w").close()
    if not wait_for(args.go, GO_LIMIT):
        doc["error"] = f"no GO within {GO_LIMIT:.0f} s"
        write_whole(args.out, doc)
        return 4
    doc["loaded"] = summary(phase(wire, args.queries, 5000))
    write_whole(args.out, doc)
    return 0


def serve(port, stop=None):
    """The stand-in server, until `stop` is set (or for ever)."""
    sock = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    sock.bind(("127.0.0.1", port))
    sock.settimeout(0.2)
    while stop is None or not stop.is_set():
        try:
            data, peer = sock.recvfrom(65535)
        except socket.timeout:
            continue
        answer = reply_packet(data)
        if answer:
            sock.sendto(answer, peer)
    sock.close()


def self_test():
    """The client against the server, and against one with a wrong id."""
    results = {}
    for name, wrong in (("right", False), ("wrong id", True)):
        probe = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        probe.bind(("127.0.0.1", 0))
        port = probe.getsockname()[1]
        probe.close()
        stop = threading.Event()
        if wrong:
            def bad(port=port, stop=stop):
                s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
                s.bind(("127.0.0.1", port))
                s.settimeout(0.2)
                while not stop.is_set():
                    try:
                        data, peer = s.recvfrom(65535)
                    except socket.timeout:
                        continue
                    s.sendto(bytes([data[0] ^ 1]) + reply_packet(data)[1:], peer)
            thread = threading.Thread(target=bad, daemon=True)
        else:
            thread = threading.Thread(target=serve, args=(port, stop), daemon=True)
        thread.start()
        client = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        client.connect(("127.0.0.1", port))
        wire = Datagrams(client)
        time.sleep(0.2)
        got = {"sent": 0, "lost": 0, "ms": []}
        for i in range(5):
            ms = ask(wire, 100 + i, f"q{i}.lab.test", 0.3)
            got["sent"] += 1
            if ms is None:
                got["lost"] += 1
            else:
                got["ms"].append(ms)
        stop.set()
        thread.join(2)
        results[name] = summary(got)
    right, wrong = results["right"], results["wrong id"]
    checks = {
        "five answers, none lost": right["answered"] == 5 and right["lost"] == 0,
        "p99 of answers is a few ms": right["p99_ms"] < 200,
        "a wrong id is a lost query": wrong["answered"] == 0 and wrong["lost"] == 5,
        "loss shows in the tail": wrong["p99_ms"] == TIMEOUT * 1000,
        "the packet is its own answer's question": answers(reply_packet(query_packet(7, "a.b")), 7)
        and not answers(query_packet(7, "a.b"), 7),
    }
    for name, ok in checks.items():
        print(f"{'ok  ' if ok else 'FAIL'} {name}")
    return 0 if all(checks.values()) else 1


def main(argv):
    if argv == ["--self-test"]:
        return self_test()
    parser = argparse.ArgumentParser()
    sub = parser.add_subparsers(dest="mode", required=True)
    q = sub.add_parser("query")
    q.add_argument("--out", required=True)
    q.add_argument("--idle-done", required=True)
    q.add_argument("--go", required=True)
    q.add_argument("--queries", type=int, default=100)
    s = sub.add_parser("serve")
    s.add_argument("port", type=int)
    args = parser.parse_args(argv)
    if args.mode == "serve":
        serve(args.port)
        return 0
    try:
        return run_query(stdio(), args)
    except (OSError, EOFError) as e:
        write_whole(args.out, {"schema": 1, "error": f"the pipe failed: {e}"})
        return 5


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
