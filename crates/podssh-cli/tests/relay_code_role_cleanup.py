"""Run from the workspace root on Linux with Python 3 and OpenSSL on PATH."""

import os
from pathlib import Path
import subprocess
import sys
import tempfile


def main():
    case = "a_node_s_host_gives_its_pair_by_a_code_through_the_role_s_mailbox"
    with tempfile.TemporaryDirectory() as private:
        root = Path(private)
        print("TMPDIR before:", sorted(root.iterdir()), flush=True)
        run = subprocess.run(
            # The gate's packages, so that its build serves here too.
            ["cargo", "test", "--locked", "--offline", "-p", "podssh-ssh", "-p", "podssh-cli",
             "--test", "relay_code_role", "--", case, "--exact", "--nocapture"],
            env={**os.environ, "TMPDIR": private},
            stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True,
        )
        print(run.stdout, end="")
        left = sorted(p.name for p in root.iterdir())
        print("TMPDIR after:", left)
        if run.returncode or "did not run:" in run.stdout or f"test {case} ... ok" not in run.stdout:
            sys.exit("The pairing fixture must run and pass.")
        if left:
            sys.exit("The pairing fixture left entries in TMPDIR.")


if __name__ == "__main__":
    main()
