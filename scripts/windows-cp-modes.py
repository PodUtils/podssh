#!/usr/bin/env python3
"""windows-cp-modes.py EXE USER@HOST PORT KEY FOLDER: the modes that a copy up
from a host with no permission bits leaves on a server (T-1387).

Run it on Windows with the built podssh.exe, against a server with a strict
umask (`Subsystem sftp internal-sftp -u 077`). FOLDER is a new directory there,
which stays. KEY is the file of a throwaway key. Each line is a mode and how the
file came: a new one must have the bits of FOLDER, which `sftp mkdir` asks 0777
for, without x, and one that was there keeps 0640.
On Linux a debug build plays such a host with PODSSH_TEST_NO_FILE_MODES=1.
"""
import os
import subprocess
import sys
import tempfile

if len(sys.argv) != 6:
    sys.exit(__doc__)
exe, dest, port, key, folder = sys.argv[1:]
exe, key = os.path.abspath(exe), os.path.abspath(key)
login = ["--direct", "-P", port, "-i", key, "-o", "BatchMode=yes", "-o", "StrictHostKeyChecking=accept-new"]


def podssh(verb, *words, text=None):
    run = subprocess.run([exe, verb, "--timeout", "120s", *login, *words], input=text, capture_output=True, text=True)
    if run.returncode:
        sys.exit(f"{verb} {' '.join(words)}: exit {run.returncode}\n{run.stderr}")
    return run.stdout


here = tempfile.mkdtemp(prefix="podssh-modes-")
os.chdir(here)
os.makedirs("tree/sub")
for name in ("new", "tree/one", "tree/sub/two"):
    with open(name, "wb") as f:
        f.write(b"a key\n" * 1000)
open("empty", "wb").close()
login += ["-o", "UserKnownHostsFile=" + os.path.join(here, "known_hosts").replace("\\", "/")]
to = f"{dest}:{folder}"
podssh("sftp", "-b", "-", dest, text=f"mkdir {folder}\nput new {folder}/sftp-put\n")
for words in ("cp", "cp -p", "cp --inplace", "cp --delta", "scp", "scp -p"):
    podssh(*words.split(), "new", f"{to}/{words.replace(' ', '')}")
podssh("cp", "empty", f"{to}/empty")
podssh("cp", "-r", "tree", f"{to}/tree")
podssh("scp", "-r", "tree", f"{to}/scp-tree")
podssh("cp", "new", f"{to}/there")
podssh("sftp", "-b", "-", dest, text=f"chmod 640 {folder}/there\n")
podssh("scp", "new", f"{to}/there")
ls = "".join(f"ls -la {folder}{at}\n" for at in ("", "/tree", "/tree/sub", "/scp-tree", "/scp-tree/sub"))
listing = podssh("sftp", "-b", "-", dest, text=ls)
rows = [line.split() for line in listing.splitlines() if line[:1] in ("-", "d")]
want = "-" + next(row[0] for row in rows if row[-1].rsplit("/", 1)[-1] == ".")[1:10].replace("x", "-")
rows = [row for row in rows if row[-1].rsplit("/", 1)[-1] not in (".", "..")]
wrong = 0
for row in rows:
    name, bits = row[-1].rsplit("/", 1)[-1], row[0][:10]
    wrong += (bad := bits[0] == "-" and bits != ("-rw-r-----" if name == "there" else want))
    print(bits, name, "WRONG" if bad else "")
print(f"a new file of this server: {want}; {wrong} wrong of {len(rows)}")
sys.exit(1 if wrong or len(rows) < 17 else 0)
