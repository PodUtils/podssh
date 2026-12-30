#!/usr/bin/env python3
"""windows-cp-modes.py EXE USER@HOST PORT KEY FOLDER EXEC_PORT: the modes that a
copy up from a host with no permission bits leaves on a server (T-1387).

Run it on Windows with the built podssh.exe, against two sshd of one host, each
with the umask 077: the one at PORT with `Subsystem sftp internal-sftp -u 077`,
the one at EXEC_PORT with no Subsystem line, started under `umask 077`. A new
file of another mode than 0600 there ends the run. FOLDER and FOLDER-exec are new
directories, which stay. KEY is the file of a throwaway key. Each line is a mode
and how the file came: a new one is 0600, and one in the place of a file of 0640,
or of a link to one, is 0640.
On Linux a debug build plays such a host with PODSSH_TEST_NO_FILE_MODES=1.
"""
import os
import subprocess
import sys
import tempfile

if len(sys.argv) != 7:
    sys.exit(__doc__)
exe, dest, port, key, folder, exec_port = sys.argv[1:]
exe, key = os.path.abspath(exe), os.path.abspath(key)
PRIVATE, KEPT = "-rw-------", "-rw-r-----"
login = ["--direct", "-i", key, "-o", "BatchMode=yes", "-o", "StrictHostKeyChecking=accept-new"]


def podssh(verb, *words, at=port, text=None):
    where = ["-p", at] if verb == "ssh" else ["--timeout", "120s", "-P", at]
    line = [exe, verb, *where, *login, *words]
    run = subprocess.run(line, input=text or "", capture_output=True, text=True, timeout=150)
    if run.returncode:
        sys.exit(f"{verb} {' '.join(words)}: exit {run.returncode}\n{run.stderr}")
    return run


def judge(listing, own, least):
    """Print each row of `ls -la`; the count of the wrong ones."""
    rows = [(line.split()[0][:10], line.split()[-1].rsplit("/", 1)[-1]) for line in listing.splitlines() if line[:1] in ("-", "d", "l")]
    server = "-" + dict((name, bits) for bits, name in reversed(rows))[own][1:].replace("x", "-")
    if server != PRIVATE:
        sys.exit(f"a new file of this server is {server}: this check needs one with the umask 077")
    rows = [row for row in rows if row[1] not in (".", "..", own, "secret")]
    wrong = 0
    for bits, name in rows:
        wrong += (bad := bits[0] != "d" and bits != (KEPT if name in ("there", "link") else PRIVATE))
        print(bits, name, "WRONG" if bad else "")
    if len(rows) != least:
        sys.exit(f"{len(rows)} rows, not {least}:\n{listing}")
    return wrong


here = tempfile.mkdtemp(prefix="podssh-modes-")
os.chdir(here)
os.makedirs("tree/sub")
for name in ("new", "tree/one", "tree/sub/two"):
    with open(name, "wb") as f:
        f.write(b"a key\n" * 1000)
open("empty", "wb").close()
login += ["-o", "UserKnownHostsFile=" + os.path.join(here, "known_hosts").replace("\\", "/")]
batch = ["-b", "-", dest]
to = f"{dest}:{folder}"
podssh("sftp", *batch, text=f"mkdir {folder}\nput new {folder}/sftp-put\n")
for words in ("cp", "cp -p", "cp --inplace", "cp --delta", "scp", "scp -p"):
    podssh(*words.split(), "new", f"{to}/{words.replace(' ', '')}")
podssh("cp", "empty", f"{to}/empty")
podssh("cp", "-r", "tree", f"{to}/tree")
podssh("scp", "-r", "tree", f"{to}/scp-tree")
podssh("cp", "new", f"{to}/there")
podssh("sftp", *batch, text=f"chmod 640 {folder}/there\n")
podssh("scp", "new", f"{to}/there")
ls = "".join(f"ls -la {folder}{at}\n" for at in ("", "/tree", "/tree/sub", "/scp-tree", "/scp-tree/sub"))
wrong = judge(podssh("sftp", *batch, text=ls).stdout, ".", 17)

print("with no SFTP:")
folder += "-exec"
make = f"mkdir {folder} && cd {folder} && : >own && echo old >secret && chmod 640 secret && ln -s secret link && cp -p secret there"
podssh("ssh", dest, make, at=exec_port)
for name, words in (("cp", "cp -v"), ("cp-p", "cp -p"), ("scp", "scp"), ("inplace", "cp --inplace"), ("there", "scp"), ("link", "cp")):
    said = podssh(*words.split(), "new", f"{dest}:{folder}/{name}", at=exec_port).stderr
    if name == "cp" and "by exec" not in said:
        sys.exit(f"the server at {exec_port} has SFTP:\n{said}")
wrong += judge(podssh("ssh", dest, f"ls -la {folder}", at=exec_port).stdout, "own", 6)
print(f"{wrong} wrong")
sys.exit(1 if wrong else 0)
