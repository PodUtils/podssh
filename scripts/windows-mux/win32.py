"""What the tests of the mux on Windows need of Win32: processes with their path
and start time, jobs, suspended processes, handles and memory. Standard library only."""
import ctypes
import ctypes.wintypes as w
import os
import subprocess

k32 = ctypes.WinDLL("kernel32", use_last_error=True)
ntdll = ctypes.WinDLL("ntdll")
psapi = ctypes.WinDLL("psapi", use_last_error=True)

for name, res, args in [
    ("OpenProcess", w.HANDLE, [w.DWORD, w.BOOL, w.DWORD]),
    ("CloseHandle", w.BOOL, [w.HANDLE]),
    ("TerminateProcess", w.BOOL, [w.HANDLE, w.UINT]),
    ("WaitForSingleObject", w.DWORD, [w.HANDLE, w.DWORD]),
    ("QueryFullProcessImageNameW", w.BOOL, [w.HANDLE, w.DWORD, w.LPWSTR, ctypes.POINTER(w.DWORD)]),
    ("GetProcessTimes", w.BOOL, [w.HANDLE] + [ctypes.POINTER(w.FILETIME)] * 4),
    ("CreateToolhelp32Snapshot", w.HANDLE, [w.DWORD, w.DWORD]),
    ("CreateJobObjectW", w.HANDLE, [w.LPVOID, w.LPCWSTR]),
    ("AssignProcessToJobObject", w.BOOL, [w.HANDLE, w.HANDLE]),
    ("SetInformationJobObject", w.BOOL, [w.HANDLE, ctypes.c_int, w.LPVOID, w.DWORD]),
    ("GetProcessHandleCount", w.BOOL, [w.HANDLE, ctypes.POINTER(w.DWORD)]),
    ("IsProcessInJob", w.BOOL, [w.HANDLE, w.HANDLE, ctypes.POINTER(w.BOOL)]),
]:
    f = getattr(k32, name)
    f.restype, f.argtypes = res, args
psapi.GetProcessMemoryInfo.argtypes = [w.HANDLE, w.LPVOID, w.DWORD]
for name in ("NtSuspendProcess", "NtResumeProcess"):
    getattr(ntdll, name).argtypes = [w.HANDLE]

QUERY = 0x1000  # PROCESS_QUERY_LIMITED_INFORMATION
ALL = 0x1F0FFF
CREATE_NO_WINDOW = 0x08000000
CREATE_SUSPENDED = 0x4
KILL_ON_CLOSE, BREAKAWAY_OK = 0x2000, 0x800


class Entry(ctypes.Structure):
    _fields_ = [
        ("size", w.DWORD), ("usage", w.DWORD), ("pid", w.DWORD), ("heap", ctypes.c_void_p), ("module", w.DWORD),
        ("threads", w.DWORD), ("parent", w.DWORD), ("base", w.LONG), ("flags", w.DWORD), ("name", w.WCHAR * 260),
    ]


def snapshot():
    """{pid: (parent pid, file name)} of each process."""
    snap = k32.CreateToolhelp32Snapshot(2, 0)
    entry, found = Entry(), {}
    entry.size = ctypes.sizeof(Entry)
    more = k32.Process32FirstW(w.HANDLE(snap), ctypes.byref(entry))
    while more:
        found[entry.pid] = (entry.parent, entry.name)
        more = k32.Process32NextW(w.HANDLE(snap), ctypes.byref(entry))
    k32.CloseHandle(snap)
    return found


def born(handle):
    times = [w.FILETIME() for _ in range(4)]
    if not k32.GetProcessTimes(handle, *[ctypes.byref(t) for t in times]):
        return None
    if times[1].dwHighDateTime and k32.WaitForSingleObject(handle, 0) == 0:
        return None  # it ended; somebody only holds its handle
    return times[0].dwHighDateTime << 32 | times[0].dwLowDateTime


def look(pid):
    """(path, start time) of a process that runs, else None."""
    handle = k32.OpenProcess(QUERY | 0x100000, False, pid)
    if not handle:
        return None
    try:
        size = w.DWORD(1024)
        path = ctypes.create_unicode_buffer(1024)
        start = born(handle)
        if start is None or not k32.QueryFullProcessImageNameW(handle, 0, path, ctypes.byref(size)):
            return None
        return path.value, start
    finally:
        k32.CloseHandle(handle)


def of_image(path):
    """{pid: start time} of each process that runs the file `path`."""
    base = path.replace("/", "\\").rsplit("\\", 1)[1].lower()
    found = {}
    for pid, (_, name) in snapshot().items():
        if name.lower() == base:
            seen = look(pid)
            if seen and seen[0].lower() == path.replace("/", "\\").lower():
                found[pid] = seen[1]
    return found


def children(pid):
    """(pid, name) of what `pid` started and what still runs; an older process that
    only has the number of an earlier parent does not count."""
    seen = look(pid)
    return [
        (child, name) for child, (parent, name) in snapshot().items()
        if parent == pid and child != pid and (its := look(child)) and (not seen or its[1] >= seen[1])
    ]


def kill(pid, start, path=None):
    """TerminateProcess on the process that has this pid AND start time (and path)."""
    seen = look(pid)
    if not seen or seen[1] != start or (path and seen[0].lower() != path.replace("/", "\\").lower()):
        return False
    handle = k32.OpenProcess(ALL, False, pid)
    done = bool(handle and k32.TerminateProcess(handle, 1))
    if handle:
        k32.WaitForSingleObject(handle, 3000)
        k32.CloseHandle(handle)
    return done


def freeze(pid, on):
    """Suspend a process as a whole, or let it go on."""
    handle = k32.OpenProcess(0x800, False, pid)
    (ntdll.NtSuspendProcess if on else ntdll.NtResumeProcess)(handle)
    k32.CloseHandle(handle)


def only_on(processors):
    """This process, and each that it starts from now on, on the last few processors alone and at
    idle priority: they take the time of each other and of nobody else."""
    k32.GetCurrentProcess.restype = w.HANDLE
    k32.SetPriorityClass.argtypes = [w.HANDLE, w.DWORD]
    k32.SetProcessAffinityMask.argtypes = [w.HANDLE, ctypes.c_size_t]
    count = os.cpu_count()
    mask = sum(1 << n for n in range(max(count - processors, 0), count))
    if count <= processors or not (
            k32.SetProcessAffinityMask(k32.GetCurrentProcess(), mask)
            and k32.SetPriorityClass(k32.GetCurrentProcess(), 0x40)):
        raise SystemExit("the load cannot be kept to %d of %d processors" % (processors, count))


class Job:
    """A job object with limits; `close` ends what is in it (KILL_ON_CLOSE)."""

    def __init__(self, limits=KILL_ON_CLOSE):
        self.handle = k32.CreateJobObjectW(None, None)
        info = (ctypes.c_byte * 144)()  # JOBOBJECT_EXTENDED_LIMIT_INFORMATION on 64 bits
        ctypes.c_uint32.from_buffer(info, 16).value = limits
        if not k32.SetInformationJobObject(self.handle, 9, info, 144):
            raise ctypes.WinError(ctypes.get_last_error())

    def add(self, popen):
        if not k32.AssignProcessToJobObject(self.handle, int(popen._handle)):
            raise ctypes.WinError(ctypes.get_last_error())

    def close(self):
        if self.handle:
            k32.CloseHandle(self.handle)
            self.handle = None


class Startup(ctypes.Structure):
    _fields_ = [("cb", w.DWORD)] + [(n, w.LPWSTR) for n in ("reserved", "desktop", "title")] + [
        (n, w.DWORD) for n in ("x", "y", "xs", "ys", "xc", "yc", "fill", "flags")] + [
        ("show", w.WORD), ("more", w.WORD), ("at", w.LPVOID), ("stdin", w.HANDLE), ("stdout", w.HANDLE), ("stderr", w.HANDLE)]


class Made(ctypes.Structure):
    _fields_ = [("process", w.HANDLE), ("thread", w.HANDLE), ("pid", w.DWORD), ("tid", w.DWORD)]


class Limited:
    """A suspended process of this user without its administrator rights: a token with
    LUA_TOKEN, as Windows itself makes for a program of an administrator that asks for none."""

    def __init__(self, args, env, cwd):
        adv = ctypes.WinDLL("advapi32", use_last_error=True)
        adv.CreateRestrictedToken.argtypes = [w.HANDLE, w.DWORD] + [w.DWORD, w.LPVOID] * 3 + [w.LPVOID]
        adv.CreateProcessAsUserW.argtypes = [w.HANDLE, w.LPCWSTR, w.LPWSTR, w.LPVOID, w.LPVOID, w.BOOL, w.DWORD,
                                             w.LPVOID, w.LPCWSTR, w.LPVOID, w.LPVOID]
        k32.GetCurrentProcess.restype = w.HANDLE
        own, less, made, how = w.HANDLE(), w.HANDLE(), Made(), Startup()
        adv.OpenProcessToken.argtypes = [w.HANDLE, w.DWORD, w.LPVOID]
        ok = adv.OpenProcessToken(k32.GetCurrentProcess(), 0xF01FF, ctypes.byref(own))
        ok = ok and adv.CreateRestrictedToken(own, 4, 0, None, 0, None, 0, None, ctypes.byref(less))
        if ok:
            self._open_to_its_user(adv, less)
        how.cb = ctypes.sizeof(how)
        block = ctypes.create_unicode_buffer("".join("%s=%s\0" % item for item in sorted(env.items())) + "\0")
        line = ctypes.create_unicode_buffer(subprocess.list2cmdline(args))
        flags = CREATE_SUSPENDED | CREATE_NO_WINDOW | 0x400
        ok = ok and adv.CreateProcessAsUserW(less, None, line, None, None, False, flags, block, cwd, ctypes.byref(how),
                                             ctypes.byref(made))
        if not ok:
            raise ctypes.WinError(ctypes.get_last_error())
        self._handle, self.pid = made.process, made.pid

    @staticmethod
    def _open_to_its_user(adv, token):
        """What such a process makes is its user's: the list of an administrator's token names the
        administrators alone, and a program without that right could not even start (0xC0000142)."""
        user, size, words = (ctypes.c_byte * 256)(), w.DWORD(), w.LPWSTR()
        adv.GetTokenInformation.argtypes = [w.HANDLE, ctypes.c_int, w.LPVOID, w.DWORD, w.LPVOID]
        adv.SetTokenInformation.argtypes = [w.HANDLE, ctypes.c_int, w.LPVOID, w.DWORD]
        adv.ConvertSidToStringSidW.argtypes = [w.LPVOID, w.LPVOID]
        adv.ConvertStringSecurityDescriptorToSecurityDescriptorW.argtypes = [w.LPCWSTR, w.DWORD, w.LPVOID, w.LPVOID]
        adv.GetSecurityDescriptorDacl.argtypes = [w.LPVOID] * 4
        adv.GetTokenInformation(token, 1, user, 256, ctypes.byref(size))
        adv.ConvertSidToStringSidW(ctypes.c_void_p.from_buffer(user), ctypes.byref(words))
        at, there, acl, by_default = w.LPVOID(), w.BOOL(), w.LPVOID(), w.BOOL()
        adv.ConvertStringSecurityDescriptorToSecurityDescriptorW(
            "D:(A;;GA;;;%s)(A;;GA;;;SY)" % words.value, 1, ctypes.byref(at), None)
        adv.GetSecurityDescriptorDacl(at, ctypes.byref(there), ctypes.byref(acl), ctypes.byref(by_default))
        if not adv.SetTokenInformation(token, 6, ctypes.byref(acl), ctypes.sizeof(acl)):
            raise ctypes.WinError(ctypes.get_last_error())

    def wait(self, seconds):
        code = w.DWORD()
        k32.WaitForSingleObject(self._handle, int(seconds * 1000))
        k32.GetExitCodeProcess(w.HANDLE(self._handle), ctypes.byref(code))
        return code.value


def allow(privilege):
    """Switch on a privilege that this process's token holds."""
    adv = ctypes.WinDLL("advapi32", use_last_error=True)

    class One(ctypes.Structure):
        _pack_ = 4
        _fields_ = [("count", w.DWORD), ("luid", ctypes.c_int64), ("attributes", w.DWORD)]

    one, token = One(1, 0, 2), w.HANDLE()
    luid = ctypes.c_int64()
    k32.GetCurrentProcess.restype = w.HANDLE
    adv.OpenProcessToken.argtypes = [w.HANDLE, w.DWORD, w.LPVOID]
    adv.AdjustTokenPrivileges.argtypes = [w.HANDLE, w.BOOL, w.LPVOID, w.DWORD, w.LPVOID, w.LPVOID]
    adv.OpenProcessToken(k32.GetCurrentProcess(), 0x28, ctypes.byref(token))
    adv.LookupPrivilegeValueW(None, privilege, ctypes.byref(luid))
    one.luid = luid.value
    if not adv.AdjustTokenPrivileges(token, False, ctypes.byref(one), 0, None, None) or ctypes.get_last_error():
        raise SystemExit("this user has no %s: run it with administrator rights" % privilege)


def elevated(pid):
    """Whether the token of a process has administrator rights (TokenElevation)."""
    adv = ctypes.WinDLL("advapi32", use_last_error=True)
    adv.OpenProcessToken.argtypes = [w.HANDLE, w.DWORD, w.LPVOID]
    adv.GetTokenInformation.argtypes = [w.HANDLE, ctypes.c_int, w.LPVOID, w.DWORD, w.LPVOID]
    process, token, value, size = k32.OpenProcess(QUERY, False, pid), w.HANDLE(), w.DWORD(), w.DWORD()
    adv.OpenProcessToken(process, 8, ctypes.byref(token))
    adv.GetTokenInformation(token, 20, ctypes.byref(value), 4, ctypes.byref(size))
    k32.CloseHandle(token)
    k32.CloseHandle(process)
    return bool(value.value)


def resume(popen):
    ntdll.NtResumeProcess(int(popen._handle))


class Memory(ctypes.Structure):
    _fields_ = [("cb", w.DWORD), ("faults", w.DWORD)] + [
        (n, ctypes.c_size_t) for n in
        ("peak_ws", "ws", "a", "b", "c", "d", "pagefile", "peak_pagefile", "private")
    ]


def usage(pid):
    """Handles, threads, private bytes and working set (MiB) of a process."""
    handle = k32.OpenProcess(QUERY | 0x10, False, pid)
    memory, count = Memory(), w.DWORD()
    memory.cb = ctypes.sizeof(Memory)
    ok = psapi.GetProcessMemoryInfo(handle, ctypes.byref(memory), memory.cb)
    k32.GetProcessHandleCount(handle, ctypes.byref(count))
    k32.CloseHandle(handle)
    if not ok:
        return None
    mib = 1024 * 1024
    return {"handles": count.value, "private": round(memory.private / mib, 1), "ws": round(memory.ws / mib, 1),
            "peak_ws": round(memory.peak_ws / mib, 1)}
