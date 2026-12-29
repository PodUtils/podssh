# Node road-loss acceptance test

Run from the directory where you want the JSON and its sibling log.

```sh
python3 ~/podssh/scripts/ways-rig/run.py --mode short --case ssh --output ssh-1.json
python3 ~/podssh/scripts/ways-rig/run.py --case ssh --output full.json
```

Use a Linux Docker daemon on this host, permission to run privileged containers,
and a local glibc image (`docker pull debian:stable-slim`). The default takes
the first local rust, debian or ubuntu image. Set `--image ID` and `--binary PATH` as needed.
The host supplies Python 3, OpenSSH client and server, OpenSSL, iptables,
ip6tables, tc, setpriv and coreutils through read-only mounts. Allow at least
twice the payload size in Docker storage. The three public endpoints must
resolve to distinct addresses and accept connections.

Choose `ssh`, `cp`, `mux-ssh` or `mux-scp`. Each invocation gets a fresh node,
client, pair and keys. The two native cases run the same simultaneous podssh
command and copy, with separate results for each. The two stock cases run both
OpenSSH programs through the Host block from a single named mux. Both streams
must pass in every case. Use `--case iroh` separately to check node startup.

Short mode sends 60 numbered lines and 5,000,000 bytes. It drops pair, DERP
and transit at 10, 25 and 40 seconds, then restores DERP at 100 seconds.
Full mode sends 600 lines and 1,000,000,000 bytes. Its cuts are at 60, 180 and
300 seconds. It requests restoration at 598 seconds to leave time for the
firewall calls before the 600-second limit. Setup is outside this schedule.
Use `--size 100000000`, `--times 10,25,40,100`, or `--roads pair,derp,transit`
to override the payload, offsets or road order. The second road returns.
`--grace` bounds the final wait after the later of return and nominal command
completion. Defaults are 65 seconds in short mode and 1800 seconds in full.

The clock starts at receipt of line 1. Each container schedules its own DROP
rules for input and output. Rule completion, client output arrival and probe
durations use monotonic seconds. The client sends random bytes with egress
paced through the outage to keep the copy active. Separate group IDs restrict
fresh SSH probes to one road's addresses. TLS probes also test each address.
Baseline and restoration need a successful remote echo. A failed or timed-out
isolated SSH dial and failed TLS dials are required while a road is cut.

The JSON holds the processor count and the load average at the start and at
each cut; times taken under a load above the processor count are suspect.

Exit 0 requires every recorded check to pass, including cleanup. A null exit
code means the client was still running at the observation deadline. A pause
is the gap between received lines bracketing a cut. One outage may bracket
several cuts. A null pause has no bracketing pair. The node independently
counts command starts and hashes the destination. Raw diagnostics and private
files live in disposable containers. The retained log includes selected
diagnostic phrases and timings, the node's
DERP lines with their second of the run, and the last error line of a failed
SSH probe, long tokens cut to 8 characters.

Use `--mode short --fault` to discard line 3 at the receiver. The numbered
output check must fail even when the remote command finishes with status 7.

The login over the returned road is tried again for up to 90 s. Nobody
promised one at once: the node sees its road again only after the connect in
flight (20 s limit) and a wait that grows to 45 s. `duration` and `tries` say
how long it took. Before the cuts and during them, one try counts.

Short mode cannot show that `podssh ssh` changes roads: an idle link is
declared lost after 30 s, and the next road is cut 15 s after the first. A
short pass says that both streams outlive the outage. Full mode shows the change.
