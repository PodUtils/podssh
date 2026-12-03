#!/usr/bin/env python3
"""podssh serve's pty (T-110), against two clients that run in a real local pty.

The script starts `podssh serve --listen 127.0.0.1:0` with a throwaway host
key and the test key as its one authorized key. Then OpenSSH's `ssh -tt` and
podssh's own `podssh ssh -t` log in to it, each from a local pty, and each
gets the same checks: a shell, the window size and a resize that reach the
remote `stty size`, Ctrl-C, vi, less and top, the exit status, the local
terminal restored, and `~.` (exit 255). Then the `-tt` cases with no local
terminal (pipes only), as scripts/interop.sh runs them against sshd: `tty`
names a slave, Ctrl-C through a pipe, vi through pipes. Last, SIGTERM stops
serve.

Prints one `ok` or `FAIL` line per check; exits 1 if any check failed. Each
wait has a time limit; each process and file of the run is removed at the end.
Called by scripts/interop-servepty.sh with: PODSSH KEY WORKDIR.
"""

import fcntl
import os
import pty
import re
import select
import shlex
import shutil
import signal
import struct
import subprocess
import sys
import termios
import time

BIN, KEY, WORK = sys.argv[1:4]
HOME = os.path.join(WORK, "home")
SERVE_LOG = os.path.join(WORK, "serve.log")
# A start of serve that names no port within this many seconds fails.
LISTEN_LIMIT = 30
# Each run of a client through pipes ends within this many seconds.
PIPE_LIMIT = 40

fails = 0
children = []  # the pids of each local pty, killed at the end


# check(ID, TEXT, ...): `ok ID TEXT` or `FAIL ID TEXT`, as scripts/interop-lib.sh
# prints them; the ids are in scripts/interop-baseline.txt (T-199).
def check(name, text, condition, detail=b""):
    global fails
    if condition:
        print(f"ok    {name} {text}")
    else:
        fails += 1
        print(f"FAIL  {name} {text}")
        tail = detail[-800:].decode("utf-8", "replace")
        for line in tail.splitlines():
            print(f"      | {line!r}")
    sys.stdout.flush()


# The environment of each client and of serve: a home of this run, no agent,
# and a terminal type that vi, less and top know.
ENV = {k: v for k, v in os.environ.items() if k != "SSH_AUTH_SOCK"}
ENV.update(HOME=HOME, TERM="xterm-256color", PODSSH_CACHE_DIR=os.path.join(HOME, "cache"))
ENV.pop("PODSSH_LISTEN", None)


class Terminal:
    """`command` under /bin/sh on a local pty of ROWS x COLS."""

    def __init__(self, rows, cols, command):
        pid, fd = pty.fork()
        if pid == 0:
            os.execve("/bin/sh", ["/bin/sh", "-c", command], ENV)
        children.append(pid)
        self.pid, self.fd, self.buf = pid, fd, b""
        self.resize(rows, cols)

    def resize(self, rows, cols):
        fcntl.ioctl(self.fd, termios.TIOCSWINSZ, struct.pack("HHHH", rows, cols, 0, 0))

    def send(self, data, pause=0.0):
        os.write(self.fd, data)
        if pause:
            time.sleep(pause)

    def _read(self, timeout):
        ready, _, _ = select.select([self.fd], [], [], timeout)
        if not ready:
            return True
        try:
            chunk = os.read(self.fd, 65536)
        except OSError:
            return False
        if not chunk:
            return False
        self.buf += chunk
        return True

    def expect(self, needle, timeout=15, since=0):
        """Wait for `needle` in what came after byte `since` of the output."""
        end = time.time() + timeout
        while needle not in self.buf[since:] and time.time() < end:
            if not self._read(min(0.5, max(0.0, end - time.time()))):
                break
        return needle in self.buf[since:]

    def finish(self, timeout=15):
        """Wait for the wrapper to exit; return the status the client exited with."""
        self.expect(b"RC=", timeout)
        self.expect(b"\n", 2)
        end = time.time() + 5
        while time.time() < end:
            pid, _ = os.waitpid(self.pid, os.WNOHANG)
            if pid:
                break
            self._read(0.1)
        else:
            os.kill(self.pid, signal.SIGKILL)
            os.waitpid(self.pid, 0)
        children.remove(self.pid)
        os.close(self.fd)
        text = self.buf.decode("utf-8", "replace")
        if "RC=" not in text:
            return None
        return int(text.rsplit("RC=", 1)[1].split()[0])

    def restored(self):
        text = self.buf.decode("utf-8", "replace")
        if "STTY:" not in text:
            return False
        stty = " " + text.rsplit("STTY:", 1)[1].split("RC=")[0] + " "
        return " icanon " in stty and " echo " in stty and " -icanon " not in stty


def marker(t, word, a, b):
    """Run `echo WORD-$((a+b))` and wait for the computed value, which the
    echo of the typed line cannot contain."""
    t.send(f"echo {word}-$(({a}+{b}))\r".encode())
    return t.expect(f"{word}-{a + b}".encode())


def serve_start():
    """serve on a port of the loopback that the system picks: its process and
    the port that its line names, or None for the port."""
    cmd = [BIN, "serve", "--listen", "127.0.0.1:0", "--host-key", os.path.join(WORK, "host_ed25519"),
           "--authorized-key", open(KEY + ".pub").read().strip(), "--shell", "/bin/sh"]
    log = open(SERVE_LOG, "wb")
    proc = subprocess.Popen(cmd, stdin=subprocess.DEVNULL, stdout=log, stderr=log, env=ENV, cwd=WORK)
    log.close()
    end = time.time() + LISTEN_LIMIT
    while time.time() < end and proc.poll() is None:
        with open(SERVE_LOG, "rb") as f:
            m = re.search(rb"listening on 127\.0\.0\.1:(\d+)", f.read())
        if m:
            return proc, int(m.group(1))
        time.sleep(0.1)
    return proc, None


def serve_stop(proc):
    """SIGTERM, serve's clean stop (T-117); whether it ended within 10 s. A
    kill follows where it did not."""
    if proc.poll() is not None:
        return False
    proc.send_signal(signal.SIGTERM)
    try:
        proc.wait(10)
        return True
    except subprocess.TimeoutExpired:
        proc.kill()
        proc.wait()
        return False


def serve_log():
    try:
        with open(SERVE_LOG, "rb") as f:
            return f.read()
    except OSError:
        return b"(no log of serve)"


def openssh(port):
    """OpenSSH's client to serve, with no ssh_config and a known_hosts of its own."""
    return ["ssh", "-F", "/dev/null", "-p", str(port), "-o", "BatchMode=yes", "-o", "IdentitiesOnly=yes",
            "-o", "IdentityAgent=none", "-o", f"UserKnownHostsFile={WORK}/known_hosts.openssh",
            "-o", "StrictHostKeyChecking=accept-new", "-o", "ConnectTimeout=20", "-i", KEY,
            "-tt", "anyone@127.0.0.1"]


def podssh(port):
    """podssh's own client to serve, the road --direct, a known_hosts of its own."""
    return [BIN, "ssh", "--direct", "-p", str(port), "-o", "BatchMode=yes", "-o", "IdentitiesOnly=yes",
            "-o", "IdentityAgent=none", "-o", f"UserKnownHostsFile={WORK}/known_hosts.podssh",
            "-o", "StrictHostKeyChecking=accept-new", "-o", "ConnectTimeout=20", "-i", KEY,
            "-t", "anyone@127.0.0.1"]


# After the client exits, the local shell reports the terminal's settings and
# the exit status, so a terminal left in raw mode is visible.
def wrapper(argv):
    client = " ".join(shlex.quote(a) for a in argv)
    return f"{client}; rc=$?; echo; echo STTY: $(stty -a | tr '\\n' ' '); echo RC=$rc"


SESSION_KEYS = ["shell", "size", "resize", "ctrl_c", "vi", "less", "top", "exit_status", "restore", "escape"]


def interactive(argv, tag):
    """The checks of one client in a local pty: each key of SESSION_KEYS to
    whether it held, and the output of the session to show for a failure."""
    if argv is None:
        return dict.fromkeys(SESSION_KEYS, False), b"serve did not listen:\n" + serve_log()
    r = {}
    t = Terminal(40, 100, wrapper(argv))
    r["shell"] = marker(t, "READY", 1, 2)
    t.send(b"stty size\r")
    r["size"] = t.expect(b"40 100")
    t.resize(50, 120)
    time.sleep(1)
    t.send(b"stty size\r")
    r["resize"] = t.expect(b"50 120")
    t.send(b"sleep 30\r", 1.5)
    start = time.time()
    t.send(b"\x03")
    r["ctrl_c"] = marker(t, "INT", 3, 4) and time.time() - start < 10
    vi_file = f"{WORK}/vi-{tag}"
    t.send(f"rm -f {vi_file}\r".encode(), 0.5)
    t.send(f"vi {vi_file}\r".encode(), 1.5)
    t.send(b"ihello from vi\x1b", 0.5)
    t.send(b":wq\r", 1.0)
    t.send(f"cat {vi_file}\r".encode())
    r["vi"] = t.expect(b"hello from vi") and marker(t, "VI", 5, 5)
    t.send(b"seq 1 500 | less\r", 1.5)
    t.send(b"G", 0.5)
    t.send(b"q", 0.5)
    r["less"] = marker(t, "LESS", 6, 6)
    t.send(b"top\r", 2.0)
    t.send(b"q", 0.5)
    r["top"] = marker(t, "TOP", 7, 7)
    t.send(b"exit 7\r")
    r["exit_status"] = t.finish() == 7
    r["restore"] = t.restored()
    shown = t.buf
    # A second session, ended by the escape ~. at the start of a line.
    t = Terminal(24, 80, wrapper(argv))
    ready = marker(t, "AGAIN", 2, 2)
    t.send(b"\r~.")
    status = t.finish()
    r["escape"] = ready and status == 255 and t.restored()
    return r, shown + b"\n--- the session of ~.:\n" + t.buf


def piped(argv, remote, steps):
    """The client with stdin and stdout on pipes (no local terminal), and
    `remote` as its command where given: STEPS of (pause, bytes) written to
    stdin, which is then closed. Its exit code (None past PIPE_LIMIT), its
    output with CR taken out, and the time it took."""
    if argv is None:
        return None, b"serve did not listen", 0.0
    start = time.time()
    out_path = os.path.join(WORK, "piped.out")
    with open(out_path, "wb") as out:
        p = subprocess.Popen(argv + ([remote] if remote else []), stdin=subprocess.PIPE, stdout=out,
                             stderr=subprocess.STDOUT, env=ENV, cwd=WORK)
        try:
            for pause, data in steps:
                time.sleep(pause)
                p.stdin.write(data)
                p.stdin.flush()
            p.stdin.close()
        except OSError:
            pass
        try:
            code = p.wait(max(1.0, PIPE_LIMIT - (time.time() - start)))
        except subprocess.TimeoutExpired:
            p.kill()
            p.wait()
            code = None
    with open(out_path, "rb") as f:
        text = f.read().replace(b"\r", b"")
    return code, text, time.time() - start


def tt_checks(argv, tag):
    """The -tt cases of scripts/interop.sh (pipes only), against serve: tty,
    Ctrl-C, vi. Each to whether it held, and what to show for a failure."""
    r = {}
    code, out, _ = piped(argv, "tty", [])
    first = out.strip().splitlines()[:1]
    r["tty"] = code == 0 and bool(first) and first[0].startswith(b"/dev/")
    shown = b"tty: exit %r: " % code + out
    steps = [(1, b"sleep 30\n"), (1, b"\x03"), (1, b"echo AFTER-$((2+3))\nexit 9\n")]
    code, out, took = piped(argv, None, steps)
    r["ctrl_c"] = b"AFTER-5" in out and code == 9 and took < 15
    shown += b"\nctrl_c: exit %r after %.1f s: " % (code, took) + out
    vi_file = f"{WORK}/pipe-vi-{tag}"
    steps = [(1, f"rm -f {vi_file}; vi {vi_file}\n".encode()), (2, b"ithrough a pipe\x1b"), (1, b":wq\n"),
             (1, b"exit 0\n")]
    code, out, _ = piped(argv, None, steps)
    try:
        with open(vi_file, "rb") as f:
            saved = f.read().strip()
    except OSError:
        saved = b""
    r["vi"] = code == 0 and saved == b"through a pipe"
    shown += b"\nvi: exit %r, the file holds %r: " % (code, saved) + out
    return r, shown


def stop_on_term(_signum, _frame):
    # The harness's bound sends TERM: end through `finally`, which stops serve.
    raise SystemExit(124)


def main():
    signal.signal(signal.SIGTERM, stop_on_term)
    shutil.rmtree(WORK, ignore_errors=True)
    os.makedirs(os.path.join(HOME, "cache"), mode=0o700)
    os.chmod(WORK, 0o700)
    proc = None
    try:
        proc, port = serve_start()
        check("servepty.serve.listens", f"podssh serve names its port on 127.0.0.1 (port {port})",
              port is not None, serve_log())
        ssh_argv = openssh(port) if port else None
        pod_argv = podssh(port) if port else None

        r, shown = interactive(ssh_argv, "openssh")
        check("servepty.openssh.shell", "OpenSSH's ssh -tt: a shell over a local pty", r["shell"], shown)
        check("servepty.openssh.size", "OpenSSH's ssh -tt: the window size reaches stty (40x100)", r["size"], shown)
        check("servepty.openssh.resize", "OpenSSH's ssh -tt: a resize reaches stty (50x120)", r["resize"], shown)
        check("servepty.openssh.ctrl_c", "OpenSSH's ssh -tt: Ctrl-C interrupts the command", r["ctrl_c"], shown)
        check("servepty.openssh.vi", "OpenSSH's ssh -tt: vi edits and saves a file", r["vi"], shown)
        check("servepty.openssh.less", "OpenSSH's ssh -tt: less pages and quits", r["less"], shown)
        check("servepty.openssh.top", "OpenSSH's ssh -tt: top draws and quits", r["top"], shown)
        check("servepty.openssh.exit_status", "OpenSSH's ssh -tt: the exit status comes back (7)",
              r["exit_status"], shown)
        check("servepty.openssh.restore", "OpenSSH's ssh -tt: the local terminal is restored", r["restore"], shown)
        check("servepty.openssh.escape", "OpenSSH's ssh -tt: ~. disconnects (exit 255), the terminal restored",
              r["escape"], shown)

        r, shown = interactive(pod_argv, "podssh")
        check("servepty.podssh.shell", "podssh ssh -t: a shell over a local pty", r["shell"], shown)
        check("servepty.podssh.size", "podssh ssh -t: the window size reaches stty (40x100)", r["size"], shown)
        check("servepty.podssh.resize", "podssh ssh -t: a resize reaches stty (50x120)", r["resize"], shown)
        check("servepty.podssh.ctrl_c", "podssh ssh -t: Ctrl-C interrupts the command", r["ctrl_c"], shown)
        check("servepty.podssh.vi", "podssh ssh -t: vi edits and saves a file", r["vi"], shown)
        check("servepty.podssh.less", "podssh ssh -t: less pages and quits", r["less"], shown)
        check("servepty.podssh.top", "podssh ssh -t: top draws and quits", r["top"], shown)
        check("servepty.podssh.exit_status", "podssh ssh -t: the exit status comes back (7)",
              r["exit_status"], shown)
        check("servepty.podssh.restore", "podssh ssh -t: the local terminal is restored", r["restore"], shown)
        check("servepty.podssh.escape", "podssh ssh -t: ~. disconnects (exit 255), the terminal restored",
              r["escape"], shown)

        r, shown = tt_checks(ssh_argv, "openssh")
        check("servepty.tt.openssh.tty", "OpenSSH's ssh -tt through pipes: tty names a slave under /dev",
              r["tty"], shown)
        check("servepty.tt.openssh.ctrl_c", "OpenSSH's ssh -tt through pipes: Ctrl-C interrupts the command (exit 9)",
              r["ctrl_c"], shown)
        check("servepty.tt.openssh.vi", "OpenSSH's ssh -tt through pipes: vi edits and saves a file", r["vi"], shown)
        tt_pod = pod_argv[:-2] + ["-tt", pod_argv[-1]] if pod_argv else None
        r, shown = tt_checks(tt_pod, "podssh")
        check("servepty.tt.podssh.tty", "podssh ssh -tt through pipes: tty names a slave under /dev", r["tty"], shown)
        check("servepty.tt.podssh.ctrl_c", "podssh ssh -tt through pipes: Ctrl-C interrupts the command (exit 9)",
              r["ctrl_c"], shown)
        check("servepty.tt.podssh.vi", "podssh ssh -tt through pipes: vi edits and saves a file", r["vi"], shown)

        stopped = serve_stop(proc)
        check("servepty.serve.stops", "SIGTERM ends podssh serve within 10 s", stopped, serve_log())
    finally:
        for pid in list(children):
            try:
                os.kill(pid, signal.SIGKILL)
                os.waitpid(pid, 0)
            except OSError:
                pass
        if proc is not None and proc.poll() is None:
            proc.kill()
            proc.wait()
        shutil.rmtree(WORK, ignore_errors=True)
    sys.exit(1 if fails else 0)


main()
