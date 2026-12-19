"""Exercise a release binary against a throwaway OpenSSH server and time its mux."""
import argparse
import getpass
import json
import os
from pathlib import Path
import shutil
import socket
import statistics
import subprocess
import sys
import tempfile
import time


def main(binary, directory, samples):
    user = getpass.getuser()
    env = dict(os.environ, HOME=str(directory), PODSSH_CACHE_DIR=str(directory / "cache"))
    for name in ("PODSSH_OFFLINE", "PODSSH_SSH_CONFIG", "SSH_AUTH_SOCK"):
        env.pop(name, None)

    def client(*words, check=True):
        return subprocess.run([binary, *words], capture_output=True, text=True, timeout=30,
                              stdin=subprocess.DEVNULL, env=env, check=check)

    for name in ("host", "client"):
        subprocess.run(["ssh-keygen", "-q", "-t", "ed25519", "-N", "", "-f", directory / name],
                       check=True, timeout=15)
    with socket.socket() as probe:
        probe.bind(("localhost", 0))
        port = probe.getsockname()[1]
    config = directory / "sshd_config"
    config.write_text(f"""ListenAddress localhost
Port {port}
HostKey {directory}/host
PidFile {directory}/sshd.pid
AuthorizedKeysFile {directory}/client.pub
PasswordAuthentication no
KbdInteractiveAuthentication no
UsePAM no
AllowUsers {user}
Subsystem sftp internal-sftp
""")
    proxy = directory / "proxy.py"
    proxy.write_text("""import os, sys
from pathlib import Path
with Path(__file__).with_suffix('.count').open('a') as calls:
    print(sys.argv[1], file=calls)
os.execlp('nc', 'nc', '-N', 'localhost', sys.argv[2])
""")
    pin = directory / "pin"
    def pin_key(which):
        pin.write_text("lease " + (directory / (which + ".pub")).read_text())
    pin_key("host")
    options = ["-F", "none", "-i", str(directory / "client"), "-o", "BatchMode=yes",
               "-o", "IdentitiesOnly=yes", "-o", "StrictHostKeyChecking=yes", "-o", "GlobalKnownHostsFile=none",
               "-o", f'UserKnownHostsFile="{pin}"', "-o", "HostKeyAlias=lease",
               "-o", f'ProxyCommand=exec:"{sys.executable}" "{proxy}" %n {port}']
    host = user + "@build.example"
    def count():
        return len(proxy.with_suffix(".count").read_text().splitlines())
    def timed(*words):
        before = time.monotonic_ns()
        assert client(*words).stdout.strip() == "ready"
        return round((time.monotonic_ns() - before) / 1e6, 3)
    server = subprocess.Popen([shutil.which("sshd"), "-D", "-e", "-f", str(config)],
                              stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE)
    try:
        deadline = time.monotonic() + 5
        while time.monotonic() < deadline:
            if server.poll() is not None:
                raise RuntimeError(server.stderr.read().decode())
            try:
                with socket.create_connection(("localhost", port), timeout=.2):
                    break
            except OSError:
                time.sleep(.05)
        pin_key("client")
        bad = client("ssh", *options, host, "echo ready", check=False)
        assert bad.returncode and "changed" in bad.stderr.lower() and not bad.stdout, bad.stderr
        pin_key("host")
        fresh = [timed("ssh", *options, host, "echo ready") for _ in range(samples)]
        before = count()
        client("mux", "start", "--mux-key", "lease", *options, host)
        try:
            names = [("lease",), ("--mux-key", "lease", "build.example")]
            warm = [timed("mux", "exec", "-n", *names[i % 2], "echo ready") for i in range(samples)]
            assert count() == before + 1
        finally:
            client("mux", "stop", "lease")
        project = directory / "project"
        project.mkdir()
        (project / "message").write_text("copied")
        assert client("run", *options, "--from", str(project), host + ":" + str(directory / "far"),
                      "--", "cat", "message").stdout.strip() == "copied"
        client("session", "start", "probe", *options, host, "echo persistent && sleep 30")
        try:
            deadline = time.monotonic() + 8
            while "persistent" not in client("session", "capture", "probe").stdout:
                if time.monotonic() > deadline:
                    raise RuntimeError("could not read the running session")
                time.sleep(.05)
        finally:
            client("session", "stop", "probe")
        print(json.dumps({"fresh_ms": fresh, "warm_ms": warm, "fresh_median_ms": statistics.median(fresh),
                          "warm_median_ms": statistics.median(warm), "mux_proxy_starts": 1}))
    finally:
        server.terminate()
        server.wait(timeout=5)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("--samples", type=int, default=12)
    args = parser.parse_args()
    if args.samples < 2:
        parser.error("at least two samples are required for alias reuse")
    with tempfile.TemporaryDirectory(dir=Path.cwd()) as scratch:
        try:
            main(args.binary.resolve(), Path(scratch), args.samples)
        except subprocess.CalledProcessError as exc:
            sys.exit(f"client exited {exc.returncode}: {exc.stderr}")
