"""The rows iroh and derp of scripts/feel-matrix.py (T-660): the far ends
of the iroh road and of the DERP road on this host's loopback, made of the
binary under test alone.

The bench's relay role serves both meeting points on its one listener
(`podssh relay serve --relay-roads iroh,derp`, T-720): iroh's relay
protocol at /relay and DERP at /derp, each for any key (`--mint anyone`).
Two nodes with no pair sit in front of the bench's sshd, each with its own
road: `podssh node NAME --iroh --iroh-relay https://relay-a.test:PORT/`
and `podssh node NAME --derp --derp-server relay-a.test:PORT`, each with an
allowlist that holds a throwaway client key of the run. Each prints its
ticket, and a cell measures `podssh ping USER@iroh:TICKET` and `podssh ssh
USER@iroh:TICKET true` as each other row of podssh (`ping` reaches a
ticket's node over its road since T-782, through `node_roads::reach_any`).

The rows iroh-lease and iroh-apart (T-666) reach the same iroh node as
`node://NAME --iroh-ticket TICKET`, whose session takes a lease of an iroh
connection that the sessions of one process share. iroh-lease keeps the
keys and the download on one SSH connection, as each other row does;
iroh-apart adds `ping --load-apart`, which puts the download on a second
SSH connection, a second QUIC stream of the same iroh connection below the
keys' stream. The two rows side by side are the echo beside a copy on its
own stream against one stream. The note of iroh-apart says whether the
second connection shared the first's (`apart` of ping's JSON).

What is shaped: the client's first hop alone, as on the rows role and
node. The client reaches the role through the stand-in proxy of the shape;
each node reaches it straight, unshaped. With `PODSSH_IROH_UDP=off` at both
ends, iroh's relay carries each byte, as on a host whose only way out is
HTTPS: no direct UDP path on the loopback goes around the shaped hop.

Each road that a node with no pair would take unasked goes off (OFF), and
the client's proxy refuses each name but the bench's, so no byte leaves
the host. No key is printed: the client's seed goes into a private file of
the run's scratch directory, which the bench removes.

`--self-test` checks the reading of a key and of a ticket's line with
ssh-keygen alone, and needs no podssh.
"""

import base64
import os
import re
import shutil
import struct
import subprocess
import sys
import tempfile
import time
from pathlib import Path

# The nodes of the rows, and the rows: each row takes the node of its road's
# first word.
NODES = ("iroh", "derp")
ROADS = NODES + ("iroh-lease", "iroh-apart")
SETUP_LIMIT = 60
PROBE_LIMIT = 30
# The roads that a node with no pair takes unasked, and each service of
# another party: off, as the Rust tests of each road turn them off
# (crates/podssh-cli/tests/derp_road.rs).
OFF = {name: "no" for name in (
    "PODSSH_TRANSIT", "PODSSH_CROC", "PODSSH_ZEROTIER", "PODSSH_TOX", "PODSSH_YGGDRASIL", "PODSSH_HYPERDHT",
    "PODSSH_SYNCTHING_RELAY", "PODSSH_ONION", "PODSSH_LOCALHOST_RUN", "PODSSH_SANDHOLE", "PODSSH_SRV_US",
    "PODSSH_TUNNL_GG", "PODSSH_LOCALTUNNEL", "PODSSH_HOSTC", "PODSSH_SMEE", "PODSSH_BORE", "PODSSH_OPENTUNNEL",
    "PODSSH_PINGGY", "PODSSH_SERVEO", "PODSSH_SSH_J", "PODSSH_PIPING", "PODSSH_DERP_MAIN")}
OFF.update(PODSSH_IROH_PKARR="off", PODSSH_SETTINGS="none")
# The words of a build with no iroh road (crates/podssh-cli/src/ssh/iroh.rs).
NOT_BUILT_WORDS = "the iroh road is not in this build"
TICKET = re.compile(r"ticket ((?:iroh|derp):\S+)")
# The roads that this binary cannot run, and why; filled by probe().
NOT_BUILT = {}
# Why the rows do not run with --links netem: the client's leg and each
# node's leg end at the role's one port, so a filter by port would shape
# both, and each node's leg to the sshd's shaped port as well.
NOT_WITH_NETEM = {road: "the client's leg and the node's meet at the role's one port on the loopback, so a filter "
                        "by port would shape the node's legs beside the client's: it runs with --links proxy"
                  for road in ROADS}


class Setup(Exception):
    """A part of the rows that could not start, and why."""


def node_of(road):
    """The node that a row of `road` reaches."""
    return road.split("-", 1)[0]


def probe(podssh, env, roads):
    """Whether the binary has the iroh road, when `roads` names a row of it:
    a ticket that is no ticket is refused before anything connects, with the
    words of a build without it. A proxy that is closed stops any connection
    that a defect would open."""
    if not any(road in ROADS and node_of(road) == "iroh" for road in roads):
        return
    env = {**env, "HTTPS_PROXY": "http://127.0.0.1:9", **OFF}
    try:
        done = subprocess.run([podssh, "ssh", "iroh:0", "true"], stdin=subprocess.DEVNULL, capture_output=True,
                              text=True, env=env, timeout=PROBE_LIMIT, check=False)
        said = done.stderr
    except subprocess.TimeoutExpired:
        said = ""
    if NOT_BUILT_WORDS in said:
        for road in ROADS:
            if node_of(road) == "iroh":
                NOT_BUILT[road] = "this build has no iroh road (cargo build --features iroh, as each release has)"


def nodes_for(roads):
    """The nodes that the rows of `roads` reach, in the order of NODES."""
    wanted = {node_of(road) for road in roads if road in ROADS and road not in NOT_BUILT}
    return [node for node in NODES if node in wanted]


def role_flags(roads):
    """The flag of the role's meeting points for `roads`, or none."""
    words = nodes_for(roads)
    return ["--relay-roads", ",".join(words)] if words else []


class Reader:
    """The fields of OpenSSH's key format, each length checked."""

    def __init__(self, data):
        self.data, self.at = data, 0

    def u32(self):
        if self.at + 4 > len(self.data):
            raise Setup("the client key ends early")
        (value,) = struct.unpack(">I", self.data[self.at:self.at + 4])
        self.at += 4
        return value

    def string(self):
        size = self.u32()
        if self.at + size > len(self.data):
            raise Setup("the client key ends early")
        value = self.data[self.at:self.at + size]
        self.at += size
        return value


def seed_of(text):
    """The 32 secret bytes of an unencrypted OpenSSH Ed25519 key, in hex: the
    form of podssh's key files (pod-identity's `file`)."""
    body = "".join(line.strip() for line in text.splitlines() if line.strip() and not line.startswith("-----"))
    try:
        blob = base64.b64decode(body, validate=True)
    except ValueError:
        raise Setup("the client key is not base64") from None
    magic = b"openssh-key-v1\0"
    if not blob.startswith(magic):
        raise Setup("the client key is not of OpenSSH's format")
    outer = Reader(blob[len(magic):])
    cipher, _kdf, _options = outer.string(), outer.string(), outer.string()
    if cipher != b"none":
        raise Setup("the client key is encrypted")
    if outer.u32() != 1:
        raise Setup("the client key file holds more than one key")
    outer.string()
    inner = Reader(outer.string())
    if inner.u32() != inner.u32():
        raise Setup("the client key's check words differ")
    if inner.string() != b"ssh-ed25519":
        raise Setup("the client key is not Ed25519")
    public, secret = inner.string(), inner.string()
    if len(public) != 32 or len(secret) != 64 or secret[32:] != public:
        raise Setup("the client key's parts do not agree")
    return secret[:32].hex()


def write_private(path, text):
    """A new file that only this user reads, as podssh's key files are."""
    fd = os.open(path, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
    with os.fdopen(fd, "w", encoding="ascii") as f:
        f.write(text)


def client_key(podssh, work):
    """A throwaway Ed25519 key of the run: its seed as the client's key file
    in a private cache, its public line as the nodes' allowlist."""
    path = work / "meet-client"
    argv = ["ssh-keygen", "-q", "-t", "ed25519", "-N", "", "-C", "feel-meet", "-f", str(path)]
    if shutil.which("ssh-keygen") is None:
        argv = [podssh, "keygen"] + argv[1:]
    made = subprocess.run(argv, stdin=subprocess.DEVNULL, capture_output=True, timeout=SETUP_LIMIT, check=False)
    if made.returncode != 0:
        raise Setup("no client key for the iroh and DERP rows was made")
    cache = work / "meet-cache"
    cache.mkdir(mode=0o700)
    write_private(cache / "client.key", seed_of(path.read_text(encoding="ascii")) + "\n")
    write_private(work / "meet-allow", path.with_suffix(".pub").read_text(encoding="ascii"))
    return cache


def ticket_in(text, road):
    """The ticket of `road` that a node's log says, or None."""
    for found in TICKET.finditer(text):
        if found.group(1).startswith(road + ":"):
            return found.group(1)
    return None


def places(bench):
    """The role's iroh relay URL and DERP server, by the name of its leaf."""
    return f"https://relay-a.test:{bench.role_port}/", f"relay-a.test:{bench.role_port}"


def start(bench, roads):
    """The client key and a node for each node that the rows of `roads`
    reach and this binary has; each node's ticket goes to bench.tickets, and
    its name to bench.meet_names."""
    roads = nodes_for(roads)
    bench.tickets, bench.meet_names = {}, {}
    if not roads:
        return
    bench.meet_cache = client_key(bench.podssh, bench.work)
    url, server = places(bench)
    ca, allow = str(bench.work / "certs" / "ca.pem"), str(bench.work / "meet-allow")
    env = bench.env(PODSSH_RELAY=server, PODSSH_RELAY_ADDR="relay-a.test=127.0.0.1", PODSSH_DERP_SERVER=server,
                    PODSSH_IROH_RELAY=url, PODSSH_IROH_UDP="off", **OFF)
    target = f"127.0.0.1:{bench.sshd_port}"
    argvs = {
        "iroh": ["--iroh", "--iroh-relay", url, "--iroh-allow", allow,
                 "--iroh-key", str(bench.work / "iroh-node.key")],
        "derp": ["--derp", "--derp-server", server, "--allow", allow, "--key", str(bench.work / "derp-node.key")],
    }
    for road in roads:
        log = bench.work / f"{road}-node.log"
        # The iroh node serves iroh alone: no DERP that it would take unasked.
        more = {"PODSSH_DERP": "no"} if road == "iroh" else {}
        name = f"feel{road}{os.getpid()}"
        bench.spawn([bench.podssh, "node", name, target] + argvs[road] + ["--ca-file", ca], log, {**env, **more})
        deadline = time.monotonic() + SETUP_LIMIT
        while (ticket := ticket_in(log.read_text(errors="replace"), road)) is None:
            if time.monotonic() > deadline:
                raise Setup(f"the {road} node said no ticket within {SETUP_LIMIT} s ({log.name})")
            time.sleep(0.1)
        bench.tickets[road], bench.meet_names[road] = ticket, name


def road(bench, road):
    """A row's flags and destination for ping and ssh, and ping's own: a
    ticket's node; or, for the rows of a lease, the iroh node as
    node://NAME with its ticket, and the download apart for iroh-apart."""
    ca = ["--ca-file", str(bench.work / "certs" / "ca.pem")]
    node = node_of(road)
    if road == node:
        return ca, f"{bench.user}@{bench.tickets[node]}", []
    flags = ca + ["--iroh-ticket", bench.tickets[node]]
    return flags, f"node://{bench.user}@{bench.meet_names[node]}", ["--load-apart"] if road == "iroh-apart" else []


def note(under):
    """The words of a cell's download apart (ping's `apart`), or ''."""
    apart = (under or {}).get("apart")
    if not apart:
        return ""
    if apart.get("shares_iroh"):
        return "download apart: a second stream of the keys' iroh connection"
    return "download apart: a connection of its own, not the keys' iroh connection"


def env(bench, road):
    """The variables of a client cell of `road`: the run's client key, the
    role as the only iroh relay and DERP server, the relay carrying each
    byte; nothing for another road."""
    if road not in ROADS or node_of(road) not in getattr(bench, "tickets", {}):
        return {}
    url, server = places(bench)
    return {"PODSSH_CACHE_DIR": str(bench.meet_cache), "PODSSH_IROH_RELAY": url, "PODSSH_IROH_UDP": "off",
            "PODSSH_DERP_SERVER": server, **OFF}


def packed(seed, public, cipher=b"none", tail=None):
    """An OpenSSH Ed25519 key file of these parts, in its layout, with no
    comment; the parts need not be a real pair (for the self-test)."""
    def string(b):
        return struct.pack(">I", len(b)) + b
    key = string(b"ssh-ed25519") + string(public)
    inner = struct.pack(">II", 7, 7) + key + string(seed + (public if tail is None else tail)) + string(b"")
    inner += bytes(range(1, 1 + (-len(inner)) % 8))
    blob = b"openssh-key-v1\0" + string(cipher) + string(b"none") + string(b"") + struct.pack(">I", 1)
    blob += string(key) + string(inner)
    armour = "OPENSSH PRIVATE KEY-----\n"
    return "-----BEGIN " + armour + base64.b64encode(blob).decode() + "\n-----END " + armour


def self_test():
    """The reading of a key, built here and made by ssh-keygen where there is
    one, and of a ticket's line."""
    failed = []
    line = "lab: serving; ticket iroh:abc2def a ticket; ticket derp:node@relay-a.test:443"
    if (ticket_in(line, "iroh"), ticket_in(line, "derp"), ticket_in("serving", "iroh")) != (
            "iroh:abc2def", "derp:node@relay-a.test:443", None):
        failed.append("the tickets of a line")
    if [node_of(r) for r in ROADS] != ["iroh", "derp", "iroh", "iroh"] or nodes_for(["iroh-apart"]) != ["iroh"]:
        failed.append("the node of each row")
    if nodes_for(["derp", "iroh-lease", "openssh"]) != ["iroh", "derp"]:
        failed.append("the nodes of the rows, in their order")
    shared, own = {"apart": {"shares_iroh": True}}, {"apart": {"shares_iroh": False}}
    if (note(None), note({"apart": None}), "second stream" in note(shared), "of its own" in note(own)) != (
            "", "", True, True):
        failed.append("the note of a download apart")
    seed, public = bytes(range(32)), bytes(range(100, 132))
    if seed_of(packed(seed, public)) != seed.hex():
        failed.append("the seed of a key built here")
    bad = ["", "-----BEGIN-----\nnot base64!\n", base64.b64encode(b"openssh-key-v1\0\0\0").decode(),
           packed(seed, public, cipher=b"aes256-ctr"), packed(seed, public)[:-60] + "\n",
           # The secret's copy of the public key differs from the key's.
           packed(seed, public, tail=public[:-1] + b"\0")]
    for text in bad:
        try:
            seed_of(text)
            failed.append(f"a key that is no key was read: {text[:30]!r}")
        except Setup:
            pass
    if shutil.which("ssh-keygen") is None:
        print("feel_meet self-test: no ssh-keygen here; the keys built here were read")
    else:
        with tempfile.TemporaryDirectory(prefix="feel-meet-") as work:
            path = Path(work) / "k"
            subprocess.run(["ssh-keygen", "-q", "-t", "ed25519", "-N", "", "-C", "", "-f", str(path)],
                           stdin=subprocess.DEVNULL, capture_output=True, timeout=SETUP_LIMIT, check=True)
            if not re.fullmatch(r"[0-9a-f]{64}", seed_of(path.read_text(encoding="ascii"))):
                failed.append("the seed of ssh-keygen's key is not 64 hex digits")
    for why in failed:
        print(f"feel_meet self-test: FAIL {why}")
    print(f"feel_meet self-test: {'FAIL' if failed else 'ok'}")
    return 1 if failed else 0


if __name__ == "__main__":
    if sys.argv[1:] == ["--self-test"]:
        sys.exit(self_test())
    print("usage: feel_meet.py --self-test; the rows run from feel-matrix.py --roads iroh,derp", file=sys.stderr)
    sys.exit(64)
