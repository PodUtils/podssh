"""No console window: start, exec, a new dial, and stop, from a program with no console.

  python t3_windows.py EXE [--out FILE]

It means most on a desktop: there, `pythonw` from a task of the user who is logged on, with
PODSSH_TEST_FAR=FOLDER of a lab that `python t3_windows.py EXE --far` holds in another session."""
import ctypes
import ctypes.wintypes as w
import os
import subprocess
import sys
import threading
import time

import win32
from lab import Lab, NO_WINDOW, main, until

u32 = ctypes.WinDLL("user32")
CALLBACK = ctypes.WINFUNCTYPE(w.BOOL, w.HWND, w.LPARAM)
u32.EnumWindows.argtypes = [CALLBACK, w.LPARAM]
u32.GetForegroundWindow.restype = w.HWND
CONSOLES = ("ConsoleWindowClass", "CASCADIA_HOSTING_WINDOW_CLASS", "PseudoConsoleWindow")


class Watch:
    """New visible windows, looked for each 5 ms, and new conhost.exe processes, each 30 ms. Of a
    window that is neither a console nor of the test only the number is kept: it is somebody's."""

    def __init__(self):
        self.known, self.windows, self.others, self.hosts, self.looks = set(self.visible()), [], 0, [], 0
        self.front = []
        self.seen_hosts = {pid for pid, (_, name) in win32.snapshot().items() if name.lower() == "conhost.exe"}
        self.on = True
        self.threads = [threading.Thread(target=t, daemon=True) for t in (self.look, self.look_hosts)]
        ctypes.WinDLL("winmm").timeBeginPeriod(1)
        [t.start() for t in self.threads]

    @staticmethod
    def visible():
        found = []

        def one(window, _):
            if u32.IsWindowVisible(window):
                found.append(window)
            return True

        u32.EnumWindows(CALLBACK(one), 0)
        return found

    def look(self):
        while self.on:
            self.looks += 1
            for window in self.visible():
                if window in self.known:
                    continue
                self.known.add(window)
                name, pid = ctypes.create_unicode_buffer(100), w.DWORD()
                u32.GetClassNameW(w.HWND(window), name, 100)
                u32.GetWindowThreadProcessId(w.HWND(window), ctypes.byref(pid))
                seen = win32.look(pid.value)
                image = os.path.basename(seen[0]).lower() if seen else "?"
                if name.value in CONSOLES or image.startswith(("podssh", "python")):
                    self.windows.append((name.value, image))
                    if u32.GetForegroundWindow() == window:
                        self.front.append(name.value)
                else:
                    self.others += 1
            time.sleep(0.005)

    def look_hosts(self):
        while self.on:
            for pid, (parent, name) in win32.snapshot().items():
                if name.lower() == "conhost.exe" and pid not in self.seen_hosts:
                    self.seen_hosts.add(pid)
                    self.hosts.append(pid)
            time.sleep(0.03)

    def end(self):
        self.on = False
        [t.join() for t in self.threads]


def body(lab, report):
    session = w.DWORD()
    win32.k32.ProcessIdToSessionId(os.getpid(), ctypes.byref(session))
    report.note("session %d, console window of this program: %s" % (session.value, win32.k32.GetConsoleWindow()))
    if session.value == 0:
        report.note("no desktop here, so no window is ever seen: only the exit codes count (see the head of the file)")
    # The watcher must see a console: a small one, minimised, that takes no focus.
    control = Watch()
    info = subprocess.STARTUPINFO(dwFlags=1, wShowWindow=7)
    subprocess.run([sys.executable.replace("pythonw", "python"), "-I", "-S", "-c", "import time; time.sleep(0.3)"],
                   creationflags=0x10, startupinfo=info)
    control.end()
    report.check(session.value == 0 or any(kind in CONSOLES for kind, _ in control.windows), "the watcher sees a console window that comes",
                 str(control.windows))
    for flags, how in ((NO_WINDOW, "CREATE_NO_WINDOW"), (8, "DETACHED_PROCESS")):
        watch, codes = Watch(), []
        codes.append(lab.run(lab.start_args(lab.host()), creationflags=flags).rc)
        if lab.host() not in lab.hosts:
            lab.hosts.append(lab.host())
        codes += [lab.exec("echo %d" % n, creationflags=flags).rc for n in range(5)]
        for pid, born in lab.dials_alive():
            win32.kill(pid, born)
        until(lab.dials_alive, 10)
        codes.append(lab.exec("echo again", creationflags=flags).rc)
        codes.append(lab.run([lab.exe, "mux", "stop", "--home", lab.home, lab.host()], creationflags=flags).rc)
        until(lambda: not lab.daemons(), 10)
        time.sleep(0.3)
        watch.end()
        left = [pid for pid in watch.hosts if win32.look(pid)]
        report.check(not watch.windows and not watch.front and codes[:6] == [0] * 6 and codes[-1] == 0,
                     "no window at start, 5 exec, a new dial, exec and stop (podssh started with %s)" % how,
                     "windows %s, %d looks, codes %s, conhost.exe that came %d, of them still there %d, windows of others %d"
                     % (watch.windows, watch.looks, codes, len(watch.hosts), len(left), watch.others))


def far(exe):
    lab = Lab(exe, "far")
    print(lab.dir, flush=True)
    try:
        sys.stdin.read()
    finally:
        lab.close()


if __name__ == "__main__":
    if "--far" in sys.argv:
        far(sys.argv[1])
    else:
        main("t3_windows", body, 90)
