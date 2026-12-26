"""The mux keeps no handle of its starter: a program that reads the output of a shell to its end
gets that end once the shell ended, however the shell sent the output of `mux start` away."""
import os
import shutil
import subprocess
import time

import win32
from lab import main, until


def body(lab, report):
    words = lab.start_args(lab.host())
    lab.hosts.append(lab.host())
    system = os.path.join(os.environ["SystemRoot"], "System32")
    git = os.path.join(os.environ["ProgramFiles"], "Git", "bin", "bash.exe")
    # Each shell reads the words from a file, as each has quotes of its own.
    line = " ".join('"%s"' % word.replace('"', '\\"') for word in words)
    files = {"start.cmd": "@%s >nul 2>&1\r\n" % line.replace("%", "%%"),
             "part.cmd": "@%s 2>nul\r\n" % line.replace("%", "%%"),
             "start.sh": "%s >/dev/null 2>&1\n" % " ".join("'%s'" % word for word in words)}
    quoted = " ".join("'%s'" % word for word in words)
    # PowerShell 5.1 drops the quotes inside a word for a program, so they are escaped for it.
    files["start.ps1"] = "& %s *> $null\r\nexit $LASTEXITCODE\r\n" % quoted.replace('"', '\\"')
    files["start7.ps1"] = "& %s *> $null\r\nexit $LASTEXITCODE\r\n" % quoted
    # What a script does that wants the place of the mux.
    files["plain.cmd"] = "@%s 2>nul\r\n" % line.replace("%", "%%")
    files["for.cmd"] = "@for /f \"delims=\" %%i in ('call plain.cmd') do @echo got %%i\r\n"
    keep = "$x = & %s 2>$null\r\nif (\"$x\" -notmatch 'podssh-mux') { exit 9 }\r\nexit $LASTEXITCODE\r\n"
    files["keep.ps1"], files["keep7.ps1"] = keep % quoted.replace('"', '\\"'), keep % quoted
    files["session.sh"] = "export PODSSH_CACHE_DIR=%s/cache\n%s\n" % (lab.dir, quoted)
    for name, text in files.items():
        with open("%s/%s" % (lab.dir, name), "w", newline="") as f:
            f.write(text)
    shell = ["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File"]
    rows = [("directly", words), ("cmd, >nul 2>&1", [system + "\\cmd.exe", "/d", "/c", "start.cmd"]),
            ("cmd, 2>nul", [system + "\\cmd.exe", "/d", "/c", "part.cmd"]),
            ("cmd, for /f", [system + "\\cmd.exe", "/d", "/c", "for.cmd"]),
            ("PowerShell 5.1, $x =", [system + r"\WindowsPowerShell\v1.0\powershell.exe", *shell, "keep.ps1"]),
            ("PowerShell 5.1, *> $null", [system + r"\WindowsPowerShell\v1.0\powershell.exe", *shell, "start.ps1"])]
    if shutil.which("pwsh"):
        rows.append(("PowerShell 7, *> $null", [shutil.which("pwsh"), *shell, "start7.ps1"]))
        rows.append(("PowerShell 7, $x =", [shutil.which("pwsh"), *shell, "keep7.ps1"]))
    if os.path.exists(git):
        rows.append(("Git Bash, >/dev/null 2>&1", [git, "start.sh"]))
    # A program that shares its starter's console gets copies of its streams from Windows itself, so each
    # way is tried with a console (of its own, not shown) and with none.
    hidden = dict(creationflags=0x10, startupinfo=subprocess.STARTUPINFO(dwFlags=1, wShowWindow=0))
    for what, args, how in [(w + end, a, h) for end, h in (("", {}), (", with a console", hidden)) for w, a in rows]:
        run = lab.run(args, data=b"", limit=20, **how)  # it reads both pipes to their end
        alive = lab.exec("echo alive", limit=20)
        report.check(run.rc == 0 and alive.out == b"alive\n", "the output of the shell ends, the mux lives: " + what,
                     "%s after %.1f s, %s" % (run.rc, run.secs, alive.out) + ("" if run.rc == 0 else " %r" % run))
        lab.ask("stop")
        until(lambda: not lab.daemons(), 10)
        time.sleep(0.2)

    # A session of ssh ends with `mux start` in it, each time, and the mux lives.
    client = os.path.join(os.environ["ProgramFiles"], "Git", "usr", "bin", "ssh.exe")
    good, last = 0, None
    for _ in range(4):
        last = lab.run([client, "-F", "none", "-i", lab.dir + "/key", "-p", str(lab.port), "-o", "HostKeyAlias=lab",
                        "-o", "StrictHostKeyChecking=yes", "-o", "UserKnownHostsFile=%s/pins" % lab.dir,
                        "%s@127.0.0.1" % lab.user, "sh %s/session.sh" % lab.dir], limit=15)
        good += last.rc == 0 and b"podssh-mux" in last.out and lab.exec("echo alive", limit=20).out == b"alive\n"
        lab.ask("stop")
        until(lambda: not lab.daemons(), 10)
    report.check(good == 4, "an ssh session that runs mux start ends, and the mux lives", "%d of 4, last %r" % (good, last))
    # No stream at all, as a service or a program with a window has none: the mux works, and writes its log.
    p = subprocess.Popen(lab.start_args(lab.host(), ("-v",)), env=lab.env, cwd=lab.dir, creationflags=8)
    code = p.wait(30)
    for pid, born in lab.dials_alive():
        win32.kill(pid, born)
    lab.exec("true", limit=20)
    alive = lab.exec("echo alive", limit=20)
    logs = sum(os.path.getsize(os.path.join(root, name)) for root, _, names in os.walk(lab.dir) for name in names
               if name.startswith("mux-") and name.endswith(".log"))
    # 74: the place of the mux could be written nowhere, which start says by its code; the mux runs.
    report.check(code in (0, 74) and alive.out == b"alive\n" and logs > 0, "a starter with no stream at all",
                 "start %s, exec %r after a break, %d bytes of log" % (code, alive.out, logs))


if __name__ == "__main__":
    main("t9_streams", body, 500)
