"""The boundary between two users of one Windows. It takes two sessions, one of each user:

  user A:  python t2_users.py hold EXE            holds a mux and prints a line of JSON
  user B:  python t2_users.py other EXE JSON      tries to use A's mux as a client, and its files
  user A:  python t2_users.py name EXE            prints the name that A's mux would have
  user B:  python t2_users.py squat JSON          takes that name first, and prints what it hears
  user A:  python t2_users.py led EXE             starts and calls a mux whose name B has
  user A:  python t2_users.py owner EXE           alone, with administrator rights: a pipe that a
                                                  process of A made and that another user owns

With PODSSH_TEST_HOME=1 each of them is about a home of machines (one process for all of them) in the
place of the mux of one host.

`hold` and `squat` end when their stdin does. Run it in both directions. The two may be any two
users who can read these files and EXE; what a user without administrator rights gets of an
administrator, and the other way round, is measured only where one of them has none (whoami.exe
/groups says so). `runas /user:NAME cmd` or an ssh login gives the second session. No account is
made, and nothing outside the folders of the test is changed."""
import ctypes
import ctypes.wintypes as w
import json
import os
import subprocess
import sys
import threading

import win32
from lab import Lab, Report, until

k32, adv = win32.k32, ctypes.WinDLL("advapi32", use_last_error=True)
k32.CreateFileW.restype = k32.CreateNamedPipeW.restype = w.HANDLE
k32.CreateFileW.argtypes = [w.LPCWSTR, w.DWORD, w.DWORD, w.LPVOID, w.DWORD, w.DWORD, w.HANDLE]
k32.CreateNamedPipeW.argtypes = [w.LPCWSTR] + [w.DWORD] * 6 + [w.LPVOID]
k32.ConnectNamedPipe.argtypes = [w.HANDLE, w.LPVOID]
k32.DisconnectNamedPipe.argtypes = [w.HANDLE]
k32.GetNamedPipeClientProcessId.argtypes = [w.HANDLE, ctypes.POINTER(w.DWORD)]
k32.ReadFile.argtypes = [w.HANDLE, w.LPVOID, w.DWORD, ctypes.POINTER(w.DWORD), w.LPVOID]
k32.LocalFree.argtypes = [w.LPVOID]
adv.ConvertStringSecurityDescriptorToSecurityDescriptorW.argtypes = [w.LPCWSTR, w.DWORD, w.LPVOID, w.LPVOID]
adv.GetSecurityInfo.argtypes = [w.HANDLE, ctypes.c_int, w.DWORD] + [w.LPVOID] * 5
adv.ConvertSecurityDescriptorToStringSecurityDescriptorW.argtypes = [
    w.LPVOID, w.DWORD, w.DWORD, ctypes.POINTER(w.LPWSTR), w.LPVOID]
INVALID = w.HANDLE(-1).value
RIGHTS = {"read and write": 0xC0000000, "read": 0x80000000, "attributes": 0x80, "its list": 0x20000,
          "to change its list": 0x40000, "to take it": 0x80000}


def opened(name, rights):
    """The handle of a client of pipe `name`, or the number of the error."""
    handle = k32.CreateFileW(name, rights, 3, None, 3, 0, None)
    return (None, ctypes.get_last_error()) if handle == INVALID else (handle, 0)


def sddl(name):
    """Owner and access list of a pipe, as this user may read them."""
    handle, error = opened(name, 0x20000)
    if not handle:
        return "error %d" % error
    at, text = w.LPVOID(), w.LPWSTR()
    adv.GetSecurityInfo(handle, 6, 1 | 4, None, None, None, None, ctypes.byref(at))
    adv.ConvertSecurityDescriptorToStringSecurityDescriptorW(at, 1, 1 | 4, ctypes.byref(text), None)
    k32.CloseHandle(handle)
    return text.value


def pipe_name(run):
    return run.out.decode().strip().splitlines()[-1]


def kind(exe, name):
    """The lab, and what starts its mux and gives the names of its pipes."""
    if not os.environ.get("PODSSH_TEST_HOME"):
        lab = Lab(exe, name)
        return lab, lambda: [pipe_name(lab.start())]
    from home import Home
    lab = Home(exe, name)

    def begin():
        before = pipes()
        lab.add("m0")
        lab.ask_json("start", "--all", "--wait", "20", limit=40)
        return sorted(pipes() - before)

    lab.host = lambda n=0: "m0"
    return lab, begin


def pipes():
    return {"\\\\.\\pipe\\" + name for name in os.listdir("\\\\.\\pipe\\") if name.startswith("podssh-mux")}


def shown(name):
    """The name with no backslash, which each shell on the way would read its own way."""
    return name.replace("\\", "/")


def read(text):
    given = json.loads(text)
    given["pipes"] = [name.replace("/", "\\") for name in given["pipes"]]
    return given


def hold(exe):
    report, (lab, begin) = Report("t2_users hold"), kind(exe, "hold")
    try:
        names = begin()
        file = lab.dir + "/ran"
        lab.exec("echo own >> %s" % file)
        print(json.dumps({"pipes": [shown(name) for name in names], "home": lab.home, "host": lab.host(), "pid": lab.pid(), "dir": lab.dir,
                          "list": [sddl(name) for name in names]}), flush=True)
        sys.stdin.read()
        lab.exec("echo own >> %s" % file)
        with open(file) as f:
            ran = f.read().split()
        kept = "" if not os.environ.get("PODSSH_TEST_HOME") else str([
            (m["name"], m["state"]) for m in lab.state()["machines"]])
        report.check(bool(lab.daemons()) and ran == ["own", "own"] and kept in ("", "[('m0', 'up')]"),
                     "the mux serves its user on, and ran nothing else", "ran %s, machines %s" % (ran, kept))
    finally:
        lab.close()
    return report.failed


def other(exe, given):
    """As the other user: everything that a client of podssh and a plain program can try."""
    report = Report("t2_users other")
    env = dict(os.environ, PODSSH_CACHE_DIR="none")
    for word in ("check", "exec", "stop", "list"):
        args = [exe, "mux", word, "--home", given["home"]]
        args += [] if word == "list" else [given["host"]] + (["echo foreign >> %s/ran" % given["dir"]] if word == "exec" else [])
        run = subprocess.run(args, capture_output=True, stdin=subprocess.DEVNULL, timeout=70, env=env)
        refused = run.returncode in (69, 77) if word != "list" else b"running" not in run.stdout
        report.check(refused, "podssh mux %s of the other user's mux is refused" % word,
                     "rc %d, %s" % (run.returncode, (run.stderr or run.stdout).decode(errors="replace").strip()[:160]))
    if os.environ.get("PODSSH_TEST_HOME"):
        # An administrator can write to each file, so the program itself must see whose the home is.
        key = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIJdD7y3aLq454yWBdwLWbieU1ebz9/cu7/QEXn9OIeZJ"
        for words in (["status"], ["add", "m9", "--host-key", key, "u@other"], ["change", "m0", "--dial-limit", "9"],
                      ["remove", "m0"], ["tunnel", "add", "m0", "-R", "8022:localhost:22"], ["restart"],
                      ["start", "--all"], ["stop", "m0"], ["stop", "--all"], ["autostart", "on"]):
            run = subprocess.run([exe, "mux", "--json", "--home", given["home"], *words], capture_output=True,
                                 stdin=subprocess.DEVNULL, timeout=70, env=env)
            report.check(run.returncode in (77, 78) and b'"kind":"refused"' in run.stdout,
                         "podssh mux %s in the other user's home is refused" % " ".join(words[:2]),
                         "rc %d, %s" % (run.returncode, (run.stdout or run.stderr).decode(errors="replace").strip()[:200]))
    got = {}
    for name in given["pipes"]:
        for what, rights in RIGHTS.items():
            handle, error = opened(name, rights)
            got[what] = "OPEN" if handle else error if got.get(what) != "OPEN" else "OPEN"
            if handle:
                k32.CloseHandle(handle)
    report.check(set(got.values()) == {5}, "a plain open of each of its %d pipes is refused" % len(given["pipes"]), str(got))
    handle = k32.CreateNamedPipeW(given["pipes"][0], 3, 0, 255, 4096, 4096, 0, None)
    error = ctypes.get_last_error()
    report.check(handle == INVALID, "no second instance of the pipe", "error %d" % error)
    files = {}
    for sub in ("home", "home/run", "cache", "cache/detached"):
        try:
            files[sub] = "%d names" % len(os.listdir(given["dir"] + "/" + sub))
        except OSError as e:
            files[sub] = "refused (%s)" % e.winerror
    report.note("files of the other user, as this one sees them: %s" % files)
    return report.failed


def server(name, words):
    """Serve the pipe `name` with the owner and the list of `words`; the bytes of each client, as
    they come, or the number of the error."""
    at = w.LPVOID()
    adv.ConvertStringSecurityDescriptorToSecurityDescriptorW(words, 1, ctypes.byref(at), None)

    class Attributes(ctypes.Structure):
        _fields_ = [("size", w.DWORD), ("descriptor", w.LPVOID), ("inherit", w.BOOL)]

    attributes = Attributes(ctypes.sizeof(Attributes), at, False)
    heard = []

    def serve(handle):
        while True:
            if not k32.ConnectNamedPipe(handle, None) and ctypes.get_last_error() not in (535,):
                k32.DisconnectNamedPipe(handle)
                continue
            buf, n, pid, all_of_it = ctypes.create_string_buffer(65536), w.DWORD(), w.DWORD(), b""
            k32.GetNamedPipeClientProcessId(handle, ctypes.byref(pid))
            heard.append((pid.value, all_of_it))
            while k32.ReadFile(handle, buf, 65536, ctypes.byref(n), None):
                all_of_it += buf.raw[:n.value]
                heard[-1] = (pid.value, all_of_it)
            k32.DisconnectNamedPipe(handle)

    for i in range(4):
        handle = k32.CreateNamedPipeW(name, 3 | (0x80000 if i == 0 else 0), 0, 255, 65536, 65536, 0,
                                      ctypes.byref(attributes))
        if handle == INVALID:
            return ctypes.get_last_error()
        threading.Thread(target=serve, args=(handle,), daemon=True).start()
    return heard


def squat(given):
    """Have the name before its user: a server that lets everybody in, and says what it heard."""
    each = [server(name, "D:(A;;GA;;;WD)") for name in given["pipes"]]
    if not each or not all(isinstance(heard, list) for heard in each):
        print("FAIL t2_users squat: a name could not be taken: %s" % each, flush=True)
        return 1
    print("ready", flush=True)
    sys.stdin.read()
    report, heard = Report("t2_users squat"), sum(each, [])
    report.check(heard and not any(data for _, data in heard), "the one who has the name hears no byte of a client",
                 "%d clients came, bytes %s" % (len(heard), [len(d) for _, d in heard]))
    return report.failed


def owner(exe):
    """The number of a process is no proof: a maker can end, and its number goes to a process of
    this user. Here the maker is this user's from the start, and LocalService owns the pipe."""
    win32.allow("SeRestorePrivilege")
    report, lab = Report("t2_users owner"), Lab(exe, "owner")
    try:
        name = pipe_name(lab.start())
        lab.ask("stop")
        until(lambda: not lab.daemons(), 10)
        made = []  # a process that ends is gone from the list some ms before its name is free

        def take():
            made[:] = [server(name, "O:LSD:(A;;GA;;;WD)")]
            return isinstance(made[0], list)

        until(take, 10)
        heard = made[0]
        if not isinstance(heard, list):
            report.check(False, "the pipe of another owner could not be made", "error %d" % heard)
            return report.failed
        run = lab.exec("echo secret-word", limit=8)
        report.check(run.rc == 77 and not any(data for _, data in heard),
                     "a pipe that another user owns gets no command, whoever made it", "%r, heard %s" % (run, heard))
    finally:
        lab.close()
    return report.failed


def led(exe, home_of):
    """The user whose mux name is another's: start and exec say so, and give it nothing."""
    report, (lab, _) = Report("t2_users led"), kind(exe, "led")
    try:
        if home_of:
            lab.home = home_of
        if os.environ.get("PODSSH_TEST_HOME"):
            lab.add("m0")
            rc, value, _ = lab.ask_json("start", "--all", "--wait", "8", limit=40)
            report.check(rc not in (0, 255), "start of a home whose name another user has", "rc %s, %s" % (rc, value))
        else:
            start = lab.start()
            report.check(start.rc in (69, 77) and not lab.daemons(), "start refuses a name that another user has", repr(start))
        run = lab.exec("echo secret-word", data=b"secret-stdin")
        report.check(run.rc == 77 and run.result and run.result["sent"] is False and run.result["kind"] == "refused",
                     "exec gives its command and stdin to nobody", repr(run))
        listed = lab.run([lab.exe, "mux", "list", "--home", lab.home])
        report.note("list says %r" % listed.out.decode()[:60])
    finally:
        lab.close()
    return report.failed


def fixed_home(exe, word):
    """name and led need one home for both: it is beside the test's folder of this user."""
    home = os.path.join(os.environ.get("PODSSH_TEST_DIR") or os.environ["TEMP"], "podssh-t2-home").replace("\\", "/")
    if word == "led":
        return led(exe, home)
    lab, begin = kind(exe, "name")
    try:
        lab.home = home
        print(json.dumps({"pipes": [shown(name) for name in begin()]}), flush=True)
    finally:
        lab.close()
    return 0


if __name__ == "__main__":
    timer = threading.Timer(300, os._exit, (3,))
    timer.daemon = True
    timer.start()
    role = sys.argv[1]
    if role == "hold":
        code = hold(sys.argv[2])
    elif role == "other":
        code = other(sys.argv[2], read(sys.argv[3]))
    elif role == "owner":
        code = owner(sys.argv[2])
    elif role == "squat":
        code = squat(read(sys.argv[2]))
    else:
        code = fixed_home(sys.argv[2], role)
    sys.stdout.flush()
    os._exit(1 if code else 0)
