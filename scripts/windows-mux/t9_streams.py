"""The mux keeps no handle of its starter: a program that reads the output of a shell to its end
gets that end once the shell ended, however the shell sent the output of `mux start` away."""
import os
import shutil
import subprocess
import time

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
    for name, text in files.items():
        with open("%s/%s" % (lab.dir, name), "w", newline="") as f:
            f.write(text)
    shell = ["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File"]
    rows = [("directly", words), ("cmd, >nul 2>&1", [system + "\\cmd.exe", "/d", "/c", "start.cmd"]),
            ("cmd, 2>nul", [system + "\\cmd.exe", "/d", "/c", "part.cmd"]),
            ("PowerShell 5.1, *> $null", [system + r"\WindowsPowerShell\v1.0\powershell.exe", *shell, "start.ps1"])]
    if shutil.which("pwsh"):
        rows.append(("PowerShell 7, *> $null", [shutil.which("pwsh"), *shell, "start7.ps1"]))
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


if __name__ == "__main__":
    main("t9_streams", body, 240)
