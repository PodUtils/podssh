# Index

Every entry of the work record, one line each, sorted by id. The entry lives
in the file that its row links. It closes there, with its Prove run and the
result written down.

What to do next is not on this page: `TODO/PROGRESS.md` holds the only work
order. `TODO/RULES.md` tells how the record is kept. `TODO/issues.md` maps
each GitHub issue to its entries.

`cargo todo set` and `cargo todo counts` derive the counts from the rows.
`cargo todo check` asserts that the counts, the rows and the entries agree.
The gate runs it on each push.

## Values

**Priority.**

- **P0**: breaks correctness, loses data, or stops the process.
- **P1**: a documented capability does not work, or a flag does nothing.
- **P2**: worth doing; nothing is wrong without it.
- **P3**: worth recording, so that nobody has to find it again.

A defect in code that no command of the default build uses is P2 at most.

**Effort.** S is under a day. M is a few days. L is a week. There is no XL:
an entry of that size is two entries.

**Status.** `open`, `partial`, `blocked` or `done`. A blocked entry names
who must act, and what unblocks it. Parked work stays `open`; its start
condition is in the entry and in `TODO/PROGRESS.md`.

**Milestone.** `M3` to `M10`, as in `docs/ROADMAP.md`; M9 is `v1.0.0`, and
M10 is the mesh of the operator's ruling Q63 (`docs/mesh.md`).
`backlog`: in no milestone; the operator scheduled each one after M8
(2026-10-08). `none`: not milestone work (the
repository and CI).

**Category.** `defect`, `feature`, `measurement`, `release`, `chore`,
`research` or `docs`.

## The order, and the argument for it

1. The milestones went in the decided order up to M9 (`v1.0.0`). M10 is
   current; the entries of M5 and of `backlog` that are not done go beside
   it, by priority (`TODO/PROGRESS.md`, "Work order").
2. In a milestone: P0, then P1, then P2, then P3. At one priority, an S entry
   goes first when it does not depend on a larger one.
3. An entry that another entry depends on goes first: the transport defects
   T-071 to T-076 before the node runner T-079, and the line discipline
   defects T-125 to T-129 before T-111.
4. The operator scheduled each `backlog` entry after M8, and the surface
   for agents (T-049, T-050, T-012, T-052 and T-051) after M3 and
   before M4 (`docs/decisions.md`, 2026-10-08): those entries are small, and
   the testers asked for them.
5. `none` entries (the repository and CI) go between milestone entries, the
   highest priority first. They do not wait for a milestone.
6. An entry that waits for a measurement in a real sandbox is done in one
   session with the other entries of that kind.
7. No entry waits for the relay's operator since Q63 (2026-11-02): the
   entries that did are M10's, done in podssh's own relay role.

## Counts

**1389 entries: 86 open, 33 partial, 26 blocked, 1244 done.**

| Priority | open | partial | blocked | done | total |
| --- | --- | --- | --- | --- | --- |
| P0 | 0 | 0 | 0 | 8 | 8 |
| P1 | 12 | 9 | 6 | 193 | 220 |
| P2 | 49 | 21 | 9 | 486 | 565 |
| P3 | 25 | 3 | 11 | 557 | 596 |
| **All** | 86 | 33 | 26 | 1244 | 1389 |

## Entries

| ID | Priority | Effort | Milestone | Category | Status | Item |
| --- | --- | --- | --- | --- | --- | --- |
| [T-001](beta.md) | P1 | M | M3 | measurement | done | Measure podssh in the operator's real sandbox |
| [T-003](beta.md) | P2 | S | M3 | research | done | Decide how the compiled-in root certificates get updates in released binaries |
| [T-004](beta.md) | P2 | S | M3 | measurement | done | Interactive use over `-tt` from a box like the sandbox: vi, less, top and Ctrl-C |
| [T-005](beta.md) | P1 | S | M3 | defect | done | A prompt never waits for ever on a `/dev/tty` with nobody behind it (GitHub #15) |
| [T-006](beta.md) | P1 | S | M3 | defect | done | `scripts/sandbox-check.sh` exits 0 when its steps fail, and ignores `CARGO_TARGET_DIR` (GitHub #28) |
| [T-007](cli.md) | P1 | S | M3 | defect | done | Bracketed IPv6 literal destinations are refused (GitHub #2) |
| [T-008](cli.md) | P2 | S | M3 | defect | done | The `--timeout` refusal with no terminal names `chat` for each command, and contradicts itself (GitHub #6) |
| [T-009](cli.md) | P2 | S | M3 | defect | done | A missing flag value is reported as an unknown flag (GitHub #8) |
| [T-010](cli.md) | P2 | S | M3 | defect | done | `podssh --help` with other words prints the help and drops the words silently (GitHub #10) |
| [T-011](cli.md) | P2 | S | M3 | defect | done | A host or target that starts with `-` can be read as a flag |
| [T-012](cli.md) | P2 | S | backlog | feature | done | `PODSSH_TIMEOUT` gives the default of `--timeout` (GitHub #12) |
| [T-013](cli.md) | P3 | S | backlog | feature | done | The help groups the commands by purpose |
| [T-014](cli.md) | P2 | M | M3 | feature | done | `podssh man` writes the whole manual from the binary (GitHub #1) |
| [T-015](cli.md) | P1 | S | M3 | defect | done | The manual showed blank flag names under groff and mandoc (GitHub #4, audit C7) |
| [T-016](cli.md) | P1 | S | M3 | defect | done | Each flag of OpenSSH 10.3p1 answers by name (GitHub #5, audit C10) |
| [T-017](cli.md) | P0 | S | M3 | defect | done | A repeated flag follows OpenSSH; `-J` and `-W` only once (GitHub #16) |
| [T-018](cli.md) | P3 | M | backlog | feature | done | `podssh keygen -p` and `-c`: change the passphrase and the comment of a key |
| [T-019](cli.md) | P3 | M | backlog | feature | done | `podssh keygen -F`, `-R` and `-H`: find, remove and hash `known_hosts` entries |
| [T-020](cli.md) | P3 | M | backlog | feature | done | `podssh keygen -Y`: SSH signatures |
| [T-021](cli.md) | P3 | M | backlog | feature | done | `podssh keygen -s`: user and host certificates |
| [T-022](cli.md) | P3 | M | backlog | feature | done | `podssh keygen -e`, `-i` and `-m`: convert key formats |
| [T-023](ssh.md) | P2 | S | M3 | defect | done | With `PubkeyAuthentication=no`, the denial still says "no key was offered; use -i FILE" (GitHub #7) |
| [T-024](ssh.md) | P2 | S | M3 | defect | done | The first line about a dropped session is generic; name the hop that broke (GitHub #17) |
| [T-025](ssh.md) | P2 | M | backlog | feature | done | Try a dropped forward session again when it is safe, by the relay's close reason (GitHub #17) |
| [T-026](ssh.md) | P2 | S | backlog | defect | done | A session that ends with no exit status never reads as a success |
| [T-027](ssh.md) | P2 | M | backlog | feature | done | Host certificates and `@cert-authority` in `known_hosts` (GitHub #29) |
| [T-028](ssh.md) | P2 | S | backlog | defect | done | `accept-new` when `known_hosts` cannot be written: verify, and say that the key was not recorded |
| [T-029](ssh.md) | P2 | S | backlog | defect | done | Two processes that record the same new host key at the same time |
| [T-030](ssh.md) | P3 | S | backlog | chore | done | Each hop of a `-J` chain checks its own host key |
| [T-031](ssh.md) | P2 | S | backlog | feature | done | Accept only the host key that a fingerprint names, for scripts with no `known_hosts` |
| [T-032](ssh.md) | P3 | S | backlog | feature | done | Run a remote command under `sudo` or `su`, with the password from `SSH_ASKPASS` |
| [T-033](ssh.md) | P3 | M | backlog | feature | done | Record a session as asciicast v2, and play it again |
| [T-034](ssh.md) | P2 | L | backlog | feature | done | `podssh agent`: an SSH agent inside podssh, with no separate binary |
| [T-035](forwarding.md) | P2 | M | M8 | feature | done | `-R`: remote forwarding, each connection made out through the proxy |
| [T-036](forwarding.md) | P2 | M | backlog | feature | done | `-A`: agent forwarding, off by default as in OpenSSH |
| [T-037](forwarding.md) | P3 | M | backlog | feature | done | `-X` and `-Y`: X11 forwarding to the display that `DISPLAY` names |
| [T-038](forwarding.md) | P2 | M | backlog | feature | done | `-L` and `-D` when a probe shows that a local bind is allowed |
| [T-039](forwarding.md) | P2 | M | backlog | feature | done | Connection sharing: `ControlMaster`, `ControlPath`, `-O` and `-S` over an AF_UNIX socket |
| [T-040](forwarding.md) | P3 | S | backlog | feature | done | `-W` to a Unix socket on the server (streamlocal) |
| [T-041](forwarding.md) | P3 | S | backlog | feature | done | The forwards of a session: a list and byte counts |
| [T-042](forwarding.md) | P3 | S | backlog | feature | done | `-R` forwards come back after a drop |
| [T-043](config.md) | P2 | M | M8 | feature | done | Read `ssh_config`: `~/.ssh/config`, `-F FILE`, `Host` patterns, and `Match` refused by name (GitHub #14, #22) |
| [T-044](config.md) | P2 | M | M8 | feature | done | `Include` in `ssh_config`, expanded as OpenSSH expands it |
| [T-045](config.md) | P3 | M | backlog | feature | done | `Match` in `ssh_config` |
| [T-046](config.md) | P2 | S | M8 | feature | done | `podssh ssh -G`: print the settings in effect (GitHub #14, #22) |
| [T-047](config.md) | P3 | M | backlog | feature | done | Import host lists from other clients into `ssh_config` |
| [T-048](config.md) | P3 | M | backlog | feature | done | A podssh settings file for its own defaults, below flags and variables |
| [T-049](machine.md) | P2 | S | backlog | feature | done | `podssh doctor --json` (GitHub #9) |
| [T-050](machine.md) | P2 | S | backlog | feature | done | `podssh man --json`: the commands, flags, keywords, variables and exit codes as data (GitHub #10) |
| [T-051](machine.md) | P2 | M | backlog | feature | done | `podssh status`: one line of JSON about the state of this host (GitHub #11) |
| [T-052](machine.md) | P2 | M | backlog | feature | done | `podssh doctor --full`: the end-to-end checks of `sandbox-check.sh`, in the binary (GitHub #13) |
| [T-053](machine.md) | P2 | M | backlog | feature | done | `podssh ping`: a short check of the path, with latency and throughput |
| [T-054](machine.md) | P3 | M | backlog | feature | done | A machine-readable result for `podssh ssh`: exit status, signal and byte counts |
| [T-055](machine.md) | P3 | M | backlog | feature | done | `podssh mcp`: the commands as tools for an agent, over stdin and stdout |
| [T-056](machine.md) | P3 | S | backlog | feature | done | A log of the sessions of this host, when the user asks for it |
| [T-057](relay.md) | P1 | S | M3 | defect | done | The relay token is cached under the first configured host, not the host that minted it (GitHub #3) |
| [T-058](relay.md) | P2 | M | backlog | feature | done | `podssh relay status`, `info`, `spec` and `trace` |
| [T-059](relay.md) | P3 | S | backlog | feature | done | A relay host that failed recently is tried last, also in the next run |
| [T-060](relay.md) | P3 | S | none | chore | done | P1: no command uses `podssh-probe` |
| [T-061](relay.md) | P3 | S | M4 | measurement | done | Measure whether the relay's idle cut applies to reverse sockets |
| [T-062](relay.md) | P3 | S | backlog | measurement | done | Measure whether the relay's backpressure close (1013) operates |
| [T-063](ws.md) | P2 | S | M4 | defect | done | W10: the frame decoder does not check a received control frame |
| [T-064](ws.md) | P3 | S | M4 | defect | done | W13: `OsRng::fill_bytes` panics when the system gives no random bytes |
| [T-065](ws.md) | P2 | S | M4 | defect | done | W14: `probe::PrintChain` accepts each certificate, and is a public export |
| [T-066](ws.md) | P2 | M | M4 | feature | done | A `rustls::ClientConfig` that the caller supplies, for podbox |
| [T-067](ws.md) | P2 | M | backlog | feature | done | TLS 1.2, for intercepting proxies |
| [T-068](ws.md) | P3 | S | M4 | feature | done | Plain `ws://` to loopback, for tests only |
| [T-069](ws.md) | P2 | S | M4 | feature | done | Typed session errors in `podssh-ws` |
| [T-070](ws.md) | P2 | M | backlog | feature | done | A SOCKS5 proxy for the egress |
| [T-071](transport.md) | P2 | S | M4 | defect | done | T1: `send_text` sends a binary frame, so the node leg cannot work |
| [T-072](transport.md) | P2 | S | M4 | defect | done | T2: a received Close frame loses its code and reason |
| [T-073](transport.md) | P2 | S | M4 | defect | done | T5: the `ready` gate is not enforced |
| [T-074](transport.md) | P3 | S | M4 | chore | done | T7: the backpressure module is not used |
| [T-075](transport.md) | P2 | S | M4 | defect | done | T8: a 403 is not retried with a new token, and a 503 is retried |
| [T-076](transport.md) | P2 | S | M4 | defect | done | T9: host and node names are not validated or escaped |
| [T-077](transport.md) | P3 | S | M4 | chore | done | T10: the `Transport` trait has no implementation, and `Backoff` is used only by tests |
| [T-078](reverse.md) | P2 | M | M4 | feature | done | Pairing in `podssh-relay`: pair, stop and status |
| [T-079](reverse.md) | P2 | L | M4 | feature | done | The node runner |
| [T-080](reverse.md) | P2 | M | M4 | feature | done | The operator runner |
| [T-081](reverse.md) | P2 | M | M4 | feature | done | A blocking facade of `podssh-relay`, for podbox |
| [T-082](reverse.md) | P2 | M | M4 | chore | done | Move the codecs of `podssh-transport` into `podssh-relay` |
| [T-083](reverse.md) | P2 | M | M4 | feature | done | `podssh node NAME TARGET` |
| [T-084](reverse.md) | P2 | M | M4 | feature | done | `podssh operator NAME` and `podssh ssh NODE` |
| [T-085](reverse.md) | P2 | M | M4 | measurement | done | M4 exit: two sessions at once into a node in another sandbox, and the facade for podbox |
| [T-086](reverse.md) | P3 | M | M10 | feature | done | Pairing by a short one-time code, given out of band |
| [T-087](reverse.md) | P2 | M | backlog | feature | done | Node identity and access: a node key, an allowlist, an expected fingerprint, revocation |
| [T-088](reverse.md) | P2 | L | backlog | feature | done | End-to-end encryption between two podssh ends |
| [T-089](reverse.md) | P3 | M | backlog | feature | done | A node offers several named targets, each with its own grant |
| [T-090](reverse.md) | P3 | M | backlog | feature | done | Find a node by name with no payload leak |
| [T-091](irc.md) | P2 | S | M8 | defect | done | I1: `CAP END` is sent only after 001 |
| [T-092](irc.md) | P2 | M | M8 | defect | done | I2: the client asks for each offered capability |
| [T-093](irc.md) | P2 | S | M8 | defect | done | I3: text is not checked for CR, LF and NUL |
| [T-094](irc.md) | P2 | S | M8 | defect | done | I4: trailing forms of JOIN, NICK and PRIVMSG are dropped |
| [T-095](irc.md) | P2 | M | M8 | defect | done | I5: PART, KICK, 005, a new connection and 433 are handled incorrectly |
| [T-096](irc.md) | P2 | S | M8 | defect | done | I6: the line framing loses lines, and its buffer has no limit |
| [T-097](irc.md) | P2 | M | M8 | defect | done | I7: file chunks are too long with the server's prefix, and the last acknowledgement is wrong |
| [T-098](irc.md) | P3 | S | M8 | defect | done | I8: the keepalive sends a visible channel message |
| [T-099](irc.md) | P2 | L | M8 | feature | done | `podssh chat` on the roads between two podssh ends, end-to-end encrypted |
| [T-100](ts.md) | P2 | S | M8 | defect | done | C2: `podssh ts` waits for ever when no network map arrives |
| [T-101](ts.md) | P2 | S | M8 | defect | done | C3: a local end of input cuts the reply in the `podssh-ts` pipe |
| [T-102](ts.md) | P2 | M | M8 | defect | done | C9: the automatic mode always selects tcp, and ephemeral nodes are not logged out |
| [T-103](ts.md) | P2 | M | M8 | defect | done | The DERP dial of the Tailscale fork does not use the proxy |
| [T-104](ts.md) | P2 | M | M8 | feature | done | `podssh ts` connects again after a drop |
| [T-105](ts.md) | P2 | M | M8 | defect | done | The fork shows the relay's `1008 not authorized` as a missing network map |
| [T-106](ts.md) | P2 | M | M10 | measurement | partial | The live test of `podssh ts` with two nodes |
| [T-107](serve.md) | P2 | M | M5 | feature | done | `podssh serve`: the russh server, its host key in a state file, and authorized keys |
| [T-108](serve.md) | P2 | M | M5 | feature | done | `podssh serve`: exec, a shell and the environment, as the sandbox's user |
| [T-109](serve.md) | P2 | S | M5 | feature | done | `podssh serve`: direct-tcpip into the cage |
| [T-110](serve.md) | P2 | M | M5 | feature | partial | `podssh serve`: a real pty when `/dev/ptmx` exists |
| [T-111](serve.md) | P2 | L | M5 | feature | done | `podssh serve` with no `/dev/ptmx`: the line discipline, and Ctrl-C to the child's process group |
| [T-112](serve.md) | P2 | M | M5 | feature | done | An SFTP server in `podssh serve` |
| [T-113](serve.md) | P2 | M | M5 | measurement | blocked | M5 exit: a usable shell and 200 MiB each way from a sealed sandbox |
| [T-114](serve.md) | P2 | M | backlog | feature | done | `podssh serve`: access rules for each key and command |
| [T-115](serve.md) | P3 | M | backlog | feature | done | `podssh serve`: a TOTP second factor |
| [T-116](serve.md) | P3 | S | backlog | feature | done | `podssh serve`: an audit log |
| [T-117](serve.md) | P2 | S | M5 | feature | done | `podssh serve`: a clean stop, and SIGHUP reads the settings again |
| [T-118](serve.md) | P2 | S | M5 | feature | done | `podssh serve`: a slow client cannot stall a pty or fill the memory |
| [T-119](serve.md) | P3 | S | backlog | feature | done | `podssh serve`: the MOTD and `~/.hushlogin` |
| [T-120](serve.md) | P3 | M | backlog | feature | done | `podssh serve`: shell integration marks, when asked |
| [T-121](serve.md) | P3 | M | backlog | feature | done | Install `podssh serve` or `podssh node` as a service with no privileges |
| [T-122](serve.md) | P3 | S | backlog | feature | done | `podssh serve`: each pty child in its own transient scope when systemd is there |
| [T-123](serve.md) | P3 | M | backlog | feature | done | `podssh serve` accepts `tcpip-forward` from a standard `ssh -R` |
| [T-124](serve.md) | P3 | M | backlog | feature | done | `podssh serve --listen`: SSH on a TCP port on a host that allows it |
| [T-125](terminal.md) | P2 | S | M5 | defect | done | L1: the mode selection of the line discipline is the wrong way round |
| [T-126](terminal.md) | P2 | M | M5 | defect | done | L2: the line discipline has no raw mode and no window size |
| [T-127](terminal.md) | P2 | S | M5 | defect | done | L3: the cursor counts bytes, not characters |
| [T-128](terminal.md) | P2 | S | M5 | defect | done | L4: `ESC O x` keys ring the bell, and a single Escape removes the next key |
| [T-129](terminal.md) | P2 | M | M5 | defect | done | L5: Delete, Home and End, Ctrl-Z, Ctrl-S, Ctrl-Q, and remote output over the edited line |
| [T-130](terminal.md) | P3 | S | backlog | docs | done | State which terminal sequences podssh reads and which it passes unchanged |
| [T-131](terminal.md) | P3 | S | backlog | measurement | done | Which servers honour the `signal` request for Ctrl-C with no remote pty |
| [T-132](terminal.md) | P3 | S | backlog | research | done | Compare the Windows console handling with csshw's |
| [T-133](copy.md) | P2 | M | M5 | feature | done | An SFTP client in the process, the base of `cp` |
| [T-134](copy.md) | P2 | M | M5 | feature | done | `podssh cp` over SFTP: a temporary name, the digest, then a rename |
| [T-135](copy.md) | P2 | M | M5 | feature | done | `podssh cp` by exec when the server has no SFTP |
| [T-136](copy.md) | P2 | M | M5 | feature | done | `podssh cp` continues from an offset after a drop |
| [T-137](copy.md) | P2 | M | M5 | feature | done | `podssh cp` opens a new relay session before the relay's limits |
| [T-138](copy.md) | P2 | S | M5 | feature | done | `podssh mv`: copy, verify, delete, and say first that it is not atomic |
| [T-139](copy.md) | P2 | L | M5 | feature | done | `podssh scp` and `podssh sftp` with the command lines of OpenSSH |
| [T-140](copy.md) | P3 | M | backlog | feature | done | Pipelined SFTP |
| [T-141](copy.md) | P3 | M | backlog | feature | done | Parallel transfer in chunks |
| [T-142](copy.md) | P3 | L | backlog | feature | done | Delta copy: only the blocks that changed |
| [T-143](copy.md) | P3 | M | backlog | feature | done | Copy directories: `-r`, `--exclude`, an ignore file, `--dry-run` |
| [T-144](copy.md) | P3 | S | backlog | feature | done | `podssh cp --delete`: make the target a mirror |
| [T-145](copy.md) | P3 | S | backlog | feature | done | Progress, cancellation and a bandwidth limit for copies |
| [T-146](copy.md) | P3 | M | backlog | feature | done | Keep the metadata of a copy |
| [T-147](copy.md) | P3 | S | backlog | feature | done | `podssh cp --inplace` |
| [T-148](copy.md) | P3 | M | backlog | feature | done | ZMODEM in a terminal session |
| [T-149](copy.md) | P3 | M | backlog | feature | done | `podssh edit HOST:PATH` |
| [T-150](copy.md) | P3 | M | backlog | feature | done | A copy protocol between two podssh ends |
| [T-151](resume.md) | P2 | L | M6 | feature | done | The resumable layer: its handshake and the byte offsets |
| [T-152](resume.md) | P2 | M | M6 | feature | done | The replay buffer, limited, with backpressure |
| [T-153](resume.md) | P2 | L | M6 | feature | done | Resume through any road and relay host, with a session secret and a capped backoff |
| [T-154](resume.md) | P2 | S | M6 | feature | done | Heartbeats that also prevent the relay's idle cut |
| [T-155](resume.md) | P2 | S | M6 | feature | done | Move a session to a new relay connection before the relay's limits |
| [T-156](resume.md) | P2 | M | M6 | measurement | done | M6 exit: a session survives a stopped relay host, a new address and a stall of 3 minutes |
| [T-157](resume.md) | P2 | M | M6 | measurement | done | Throughput on each road and relay, by a committed method |
| [T-158](resume.md) | P3 | M | backlog | feature | done | Detach and attach again |
| [T-159](resume.md) | P3 | M | backlog | feature | done | Sessions on the far end that outlive the client |
| [T-160](resume.md) | P3 | L | backlog | feature | done | Local echo and prediction for high latency |
| [T-161](resume.md) | P3 | L | backlog | research | done | Screen state and scrollback when a client attaches |
| [T-162](roads.md) | P2 | L | M6 | feature | done | The iroh road behind the cargo feature `iroh` |
| [T-163](roads.md) | P2 | S | M6 | feature | done | iroh tickets and node keys |
| [T-164](roads.md) | P2 | M | M6 | feature | done | Race the iroh road and the reverse road |
| [T-165](roads.md) | P2 | S | M6 | feature | done | Configurable iroh relays, the operator's relay first |
| [T-166](roads.md) | P3 | M | backlog | feature | done | A roost: a podssh next to a standard sshd |
| [T-167](roads.md) | P3 | M | backlog | feature | done | Start from a standard sshd, then move the session to a better road |
| [T-168](roads.md) | P3 | M | backlog | feature | done | UDP over the relay |
| [T-169](roads.md) | P3 | L | M10 | feature | done | A self-hosted relay that speaks the relay's contract |
| [T-170](roads.md) | P3 | M | backlog | research | done | A Cloudflare quick tunnel made by podssh itself, with no `cloudflared`: the protocol and its ports |
| [T-171](roads.md) | P3 | M | backlog | research | done | The functions of Mosh that M6 and T-160 do not give, made in podssh itself |
| [T-172](roads.md) | P3 | S | backlog | research | done | Multipath TCP on the direct road |
| [T-173](roads.md) | P3 | L | M10 | feature | done | Resumption in the relay for a standard sshd |
| [T-174](pipe.md) | P2 | M | M7 | feature | done | `podssh pipe A B` with local addresses |
| [T-175](pipe.md) | P2 | M | M7 | feature | done | `podssh pipe` with remote addresses |
| [T-176](pipe.md) | P2 | S | M7 | feature | done | `podssh pipe` with `unix-connect:PATH` |
| [T-177](pipe.md) | P3 | M | M7 | feature | done | `podssh pipe` with a local listener after a probe |
| [T-178](pipe.md) | P2 | M | M7 | feature | done | `--persist`: connect again and attach `tmux` again |
| [T-179](pipe.md) | P3 | S | backlog | docs | done | Desktop streams and Telnet through `proxy` and `pipe` |
| [T-180](pipe.md) | P3 | L | M10 | feature | done | Publish a local HTTP service at `https://NAME` through the relay |
| [T-181](pipe.md) | P3 | S | backlog | feature | done | A `serial:` address for a local serial device |
| [T-182](pipe.md) | P3 | S | backlog | docs | done | USB/IP devices through `podssh pipe`: a tested recipe, with no driver in podssh |
| [T-183](multi.md) | P3 | M | backlog | feature | done | Run one command on many hosts |
| [T-184](multi.md) | P3 | S | backlog | feature | done | Host groups and brace expansion of host names |
| [T-185](multi.md) | P3 | L | backlog | feature | done | Interactive broadcast to several sessions, with an emergency stop |
| [T-186](multi.md) | P3 | L | backlog | feature | done | A control surface for agents on live sessions |
| [T-187](multi.md) | P3 | M | backlog | feature | done | Snippets and argument templates, shown before they run |
| [T-188](multi.md) | P3 | S | backlog | feature | done | A host picker when `podssh ssh` gets no destination |
| [T-189](multi.md) | P3 | M | backlog | feature | done | The health of the far host over the session |
| [T-190](multi.md) | P3 | M | backlog | feature | done | Containers and pods as destinations |
| [T-191](multi.md) | P3 | M | backlog | feature | done | Expect rules, and tasks before and after a connection |
| [T-192](multi.md) | P3 | S | backlog | feature | done | Copy, then run: `podssh run` |
| [T-193](multi.md) | P3 | M | backlog | feature | done | Jobs on the far host: start, list, stop |
| [T-195](multi.md) | P3 | S | backlog | feature | done | Hand an error report to a program that the user names, for triage by an AI or a script |
| [T-197](multi.md) | P3 | M | backlog | feature | done | A queue of detached remote jobs: submit, list, wait and fetch the output, with no GPU logic |
| [T-198](robustness.md) | P2 | M | backlog | chore | done | Fuzz each parser |
| [T-199](robustness.md) | P2 | M | backlog | chore | done | A scored interop harness |
| [T-200](robustness.md) | P3 | M | backlog | chore | done | A terminal oracle |
| [T-201](robustness.md) | P2 | M | backlog | chore | done | Resource limits, stated and tested |
| [T-202](robustness.md) | P3 | S | backlog | chore | done | Property tests for the state machines |
| [T-203](robustness.md) | P2 | M | M6 | chore | done | The fault-injection harness: latency, jitter, bandwidth, a new address |
| [T-204](repo.md) | P2 | M | none | chore | done | Adopt the todo model, with a Rust checker in the gate |
| [T-205](repo.md) | P2 | S | none | chore | done | Dependabot for cargo, GitHub Actions and the build image (GitHub #27) |
| [T-206](repo.md) | P2 | S | none | chore | done | B7: the build image is not pinned to a digest |
| [T-207](repo.md) | P3 | S | none | chore | done | B8: `scripts/dev.sh` has about 600 lines |
| [T-208](repo.md) | P2 | S | none | chore | done | A changelog from the commits, and release notes from it (GitHub #27) |
| [T-209](repo.md) | P2 | S | none | chore | done | Secret scanning with TruffleHog in CI (GitHub #27) |
| [T-210](repo.md) | P2 | S | M9 | release | done | Build provenance for each release binary |
| [T-211](repo.md) | P2 | S | M9 | release | done | Signed checksums for each release |
| [T-212](repo.md) | P2 | M | none | chore | done | Parallel CI, with the gate as the one source |
| [T-213](repo.md) | P2 | M | none | chore | done | CI runs the box like the target sandbox |
| [T-214](repo.md) | P2 | M | none | chore | done | CI on Windows |
| [T-215](repo.md) | P2 | M | none | chore | done | rustfmt and clippy in the gate |
| [T-216](repo.md) | P2 | S | none | chore | done | Advisories and licenses of the dependencies, checked in CI |
| [T-217](repo.md) | P3 | S | none | chore | done | The declared minimum Rust versions, checked in CI |
| [T-218](repo.md) | P2 | M | M9 | release | done | More release targets: macOS, Linux armv7 and riscv64, and Windows aarch64 |
| [T-219](repo.md) | P2 | S | none | chore | done | The no-C gate also stops C++ |
| [T-220](relay.md) | P2 | M | backlog | feature | done | A silent first relay host costs a full dial before the next host is tried (GitHub #30) |
| [T-221](resume.md) | P3 | M | backlog | feature | done | Replayed output after dropped bytes starts at a boundary of the terminal grammar (GitHub #31) |
| [T-222](serve.md) | P2 | S | M5 | feature | done | `podssh serve` finds a shell with no passwd entry and no `/etc/shells`, and names each candidate that failed (GitHub #32) |
| [T-223](repo.md) | P3 | S | none | defect | done | `scripts/check-repo.py` passes when it finds nothing to check (GitHub #33) |
| [T-224](repo.md) | P2 | S | none | chore | done | The gate finds a listener in the source: a scan with an allow-list (GitHub #33) |
| [T-225](robustness.md) | P3 | M | backlog | chore | done | The interop gate takes each expected exit code from stock OpenSSH, beside the literal (GitHub #34) |
| [T-226](reverse.md) | P2 | M | M10 | feature | done | Pairing grants that are signed and used once, not bearer tokens that can be replayed (GitHub #35) |
| [T-227](ssh.md) | P2 | S | backlog | defect | done | `--direct` has no limit on a stuck write, but the relay leg fails after 60 s (GitHub #36) |
| [T-228](ssh.md) | P2 | M | backlog | feature | done | A credential helper inside podssh, for passphrases and passwords |
| [T-229](ssh.md) | P3 | L | backlog | feature | done | Hardware keys (FIDO2 `sk-` keys) in `podssh keygen`, the client and `podssh agent` |
| [T-230](cli.md) | P2 | S | M3 | defect | done | The help and the manual say that `-R` is refused because podssh never binds |
| [T-231](cli.md) | P2 | S | M3 | defect | done | A bad `PODSSH_RELAY` or `PODSSH_RELAY_ADDR` exits 64, not 78 |
| [T-232](cli.md) | P3 | S | backlog | chore | done | `gate_prompt` and `PromptSite` are used only by tests, and name flags that do not exist |
| [T-233](cli.md) | P2 | S | M3 | defect | done | The help of a command that is not implemented does not say so |
| [T-234](cli.md) | P2 | S | M3 | defect | done | `podssh man relay` shows the command and not the topic THE RELAY, and the list of sections names `relay` twice |
| [T-235](cli.md) | P3 | S | backlog | defect | done | The help puts `--help` at a different indent from the other options |
| [T-236](ssh.md) | P2 | S | M3 | defect | done | Authentication has no time limit, but the comment of `connect_timeout` says that it has |
| [T-237](ssh.md) | P2 | S | M3 | defect | done | The client accepts each channel that the server opens; OpenSSH refuses a channel that it did not ask for |
| [T-238](ssh.md) | P2 | S | M3 | defect | done | `%` tokens differ from OpenSSH: some stay literal, `%u` gives the remote user, and an unknown token is kept |
| [T-239](forwarding.md) | P2 | S | M3 | defect | done | `-W` with a path, or with no port, is read as a TCP host on port 22 |
| [T-240](ts.md) | P2 | S | M8 | defect | done | `podssh ts --jsonl` writes no JSON |
| [T-241](ts.md) | P2 | S | M8 | defect | done | The tailnet auth key is not cleared from memory |
| [T-242](ws.md) | P3 | S | backlog | defect | done | The frame decoder accepts a length that is not in the minimal form |
| [T-243](relay.md) | P2 | S | backlog | feature | done | The user can choose the cache directory, and no directory is fixed in the code |
| [T-244](repo.md) | P3 | M | none | chore | done | Code comments break `AGENTS.md` rule 6, and some name files and facts that are wrong |
| [T-245](repo.md) | P2 | S | none | chore | done | The box refuses each bind, but sandbox A allows an AF_UNIX bind |
| [T-246](repo.md) | P3 | S | none | chore | done | `scripts/dev.sh` excludes each file named `agents.md` from the container copy, with no reason given |
| [T-247](repo.md) | P3 | S | none | chore | done | `podssh-cli` declares dependencies that it does not use |
| [T-248](serve.md) | P2 | M | M5 | research | partial | A tty for `podssh serve` where `/dev/ptmx` is missing: a new devpts instance, or a tty in user space |
| [T-249](repo.md) | P2 | M | none | chore | done | A cited line that moved still exists, so the checker does not see a stale citation |
| [T-250](release.md) | P1 | M | M9 | release | done | Publish v1.0.0, the first stable release |
| [T-251](release.md) | P1 | M | M9 | measurement | done | The check of a release from end to end, with no human |
| [T-252](irc.md) | P2 | M | M8 | feature | done | `podssh chat --irc`: IRC as a second transport for chat |
| [T-253](relay.md) | P2 | M | M10 | defect | done | The relay's egress reaches no IPv6 host |
| [T-254](repo.md) | P2 | S | none | defect | done | `cargo todo check` passes when a cited file was edited and `remap` was not run |
| [T-255](relay.md) | P2 | M | M10 | measurement | done | The relay's side drops reverse sockets at random, with no Close |
| [T-256](reverse.md) | P2 | S | M4 | defect | done | A local side that does not read stops every session of the node |
| [T-257](ssh.md) | P2 | M | backlog | defect | done | An RSA user key signs through the `rsa` crate, which is open to a timing attack |
| [T-258](repo.md) | P3 | S | none | defect | done | Line numbers written as plain text in the record are not moved |
| [T-259](repo.md) | P2 | S | none | defect | done | One dropped connection fails a live TLS test, and with it the gate |
| [T-260](repo.md) | P3 | S | none | chore | done | The open pull requests of Dependabot, #37 to #42 |
| [T-261](resume.md) | P2 | S | M6 | feature | done | A node that lost its socket connects again on `409`, until the resume deadline |
| [T-262](resume.md) | P1 | M | M6 | defect | done | A session cut at random points can end before its bytes come through |
| [T-263](resume.md) | P3 | S | M6 | feature | done | A node in plain mode, for a client with no resumable layer |
| [T-264](roads.md) | P2 | M | backlog | feature | done | Reach a service that `cloudflared` publishes, through `HTTPS_PROXY` |
| [T-265](ws.md) | P1 | S | M6 | defect | done | A silent first address holds the whole of a direct dial |
| [T-266](repo.md) | P1 | S | none | defect | done | The vi check of the Windows console job fails at random |
| [T-267](copy.md) | P1 | S | none | defect | done | A copy follows a source that grows, and does not end |
| [T-268](repo.md) | P1 | S | none | defect | done | A pull that Docker Hub refuses fails a job of CI before its check |
| [T-269](ssh.md) | P1 | S | none | defect | done | A session can wait for ever when its link ends while it sends |
| [T-270](resume.md) | P1 | S | none | defect | done | A resume whose far-end task starts late takes the session from a newer one |
| [T-271](reverse.md) | P1 | S | none | defect | done | A client can reach a node before it is online, and a node takes a slow local side of the layer for a stopped one |
| [T-272](repo.md) | P1 | S | none | defect | done | The tests leave their scratch directories in the temporary directory |
| [T-273](config.md) | P2 | S | M8 | defect | done | The `%` tokens of `User` and `RemoteCommand`, as OpenSSH expands them |
| [T-274](relay.md) | P2 | M | backlog | defect | done | On Windows, the owner and the writers of a private file are not checked |
| [T-275](irc.md) | P2 | S | M8 | defect | done | The transfer sends as fast as its acknowledgements come, and a server's rate limit closes it |
| [T-276](repo.md) | P3 | S | none | chore | done | The fork's own clippy warns, and no podssh build shows it |
| [T-277](repo.md) | P3 | S | none | chore | done | The record's check sees no citation that a commit left unmoved |
| [T-278](repo.md) | P2 | S | none | chore | done | CI's `ubuntu-latest` moves to Ubuntu 26 from 2026-10-19: name the runners' systems through `v1.0.0` |
| [T-279](forwarding.md) | P3 | M | backlog | defect | done | `-A` binds the forwarded agent to the server's host key, as OpenSSH does |
| [T-280](roads.md) | P3 | M | backlog | feature | done | The iroh road through a SOCKS5 proxy |
| [T-281](ts.md) | P3 | M | backlog | feature | done | `podssh ts` through a SOCKS5 proxy |
| [T-282](pipe.md) | P1 | S | none | defect | done | On Windows a session that `--persist` attaches again waits for a key |
| [T-283](repo.md) | P1 | S | none | defect | done | The console checks type into `less` and `top` before they have drawn |
| [T-284](ssh.md) | P1 | S | none | defect | done | `podssh agent` signs with a key added for a confirmation of each use |
| [T-285](ssh.md) | P2 | S | none | defect | done | A login waits out its limit after the agent fails to sign |
| [T-286](repo.md) | P1 | S | none | defect | done | Two tests of the record's interop share one scratch tree, and one removes it under the other |
| [T-287](ssh.md) | P2 | S | none | defect | done | An encrypted key of PKCS#8 or of PuTTY is never asked for, and an encrypted ECDSA key in PEM is refused with its passphrase |
| [T-288](cli.md) | P1 | S | none | defect | done | On Windows, `podssh keygen` writes a private key with the access list of its directory |
| [T-289](cli.md) | P3 | M | backlog | feature | done | `podssh keygen -Y` with certificates: a signature made with a certificate, and `cert-authority` lines |
| [T-290](config.md) | P2 | M | none | defect | done | A `-J` hop takes the `ssh_config` block of its own name, as OpenSSH's jump host does |
| [T-291](forwarding.md) | P3 | M | backlog | feature | done | The escape `~C`: add and stop the forwards of a running session |
| [T-292](config.md) | P3 | M | backlog | feature | done | `podssh config import` from PuTTY, MobaXterm, Remmina, FinalShell, mRemoteNG and Termius |
| [T-293](terminal.md) | P3 | M | backlog | feature | done | Ctrl-C with no remote pty sends `signal INT` to the command |
| [T-294](terminal.md) | P1 | S | none | defect | done | Output that is not UTF-8 stops the session's output in a Windows console |
| [T-295](terminal.md) | P2 | S | none | defect | done | Ctrl-Break leaves the Windows console raw |
| [T-296](copy.md) | P3 | M | backlog | feature | done | `cp`, `scp` and `sftp` to a node |
| [T-297](copy.md) | P3 | M | backlog | feature | done | `cp --parallel K` copies several small files at once |
| [T-298](copy.md) | P3 | S | backlog | feature | done | `sftp`'s `-r`: `get -r` and `put -r` of a directory |
| [T-299](roads.md) | P3 | S | backlog | measurement | done | The quick tunnel's edge, measured: its ports through a proxy and the relay, and a captured registration |
| [T-300](roads.md) | P3 | L | backlog | feature | done | `podssh node` publishes a quick tunnel over HTTP/2, with no `cloudflared` |
| [T-301](roads.md) | P3 | M | backlog | feature | done | The quick tunnel over QUIC, where a probe finds UDP |
| [T-302](resume.md) | P3 | M | backlog | feature | done | A notice in the terminal while the far end is silent |
| [T-303](resume.md) | P3 | L | backlog | feature | done | The latest screen on request: frames that let Ctrl-C show within a round trip |
| [T-304](resume.md) | P3 | L | backlog | feature | blocked | Keys and screen frames as QUIC datagrams on the iroh road |
| [T-305](resume.md) | P3 | M | backlog | feature | done | Roam at once: a new link beside a silent one |
| [T-306](resume.md) | P3 | S | backlog | feature | done | A resume deadline that the user sets, for a host that sleeps |
| [T-307](resume.md) | P3 | M | backlog | feature | done | A notice of silence on the forward road |
| [T-308](repo.md) | P3 | S | none | defect | done | Dependabot's updates of the images fail: GitHub refuses each pull request it makes |
| [T-309](release.md) | P1 | M | none | release | done | Publish the rolling betas `v1.0.0-beta.N` |
| [T-310](repo.md) | P2 | M | none | chore | done | The gate on a Linux host with no wsl-toolkit, and a cloud session made ready |
| [T-311](ws.md) | P2 | S | none | measurement | done | podssh in a Claude Code cloud container: an agent proxy, and an egress that intercepts TLS |
| [T-312](repo.md) | P1 | S | none | defect | done | The job `deny` fails from 2026-10-15: advisories against rustls, rustls-webpki, webpki-roots, tokio, crypto-bigint and ctutils |
| [T-313](robustness.md) | P2 | S | none | defect | done | The tests of the stand-in relay take the machine's proxy |
| [T-314](robustness.md) | P2 | S | none | defect | done | The test of the man page waits for ever on a real groff |
| [T-315](ws.md) | P3 | S | none | defect | done | The live handshake tests dial the relay directly, past `HTTPS_PROXY` |
| [T-316](ws.md) | P2 | S | backlog | defect | done | `no_proxy` with CIDR blocks: an address inside a listed block goes through the proxy |
| [T-317](ws.md) | P2 | S | backlog | defect | done | A proxy that answers `200` to CONNECT and then carries no SSH: `doctor` says that plain ssh can leave, and `--direct` ends with a bare reset |
| [T-318](ws.md) | P3 | S | backlog | defect | done | A relay's name pinned to a loopback address goes to the proxy |
| [T-319](roads.md) | P2 | L | M10 | feature | done | An HTTP road for a proxy that refuses the WebSocket upgrade |
| [T-320](ws.md) | P3 | S | backlog | defect | done | A `407` names the proxy's authentication scheme |
| [T-321](roads.md) | P3 | L | M10 | feature | done | An HTTP/2 road: the WebSocket over extended CONNECT (RFC 8441) |
| [T-322](multi.md) | P3 | S | backlog | feature | done | The emergency stop of the broadcast has a key that the user chooses |
| [T-323](relay.md) | P3 | S | backlog | chore | done | A frame that `podssh ssh` sends to the relay stays under 64 KiB with room to spare |
| [T-324](ws.md) | P3 | M | backlog | feature | done | `doctor` tells the three failures of the upgrade apart, and samples each probe |
| [T-325](ws.md) | P3 | M | M10 | feature | done | `doctor` measures what the path does to a stream: buffering, a cap on bodies, an idle limit |
| [T-326](ws.md) | P3 | M | M10 | feature | done | A cleartext road on port 443, probed after the TLS road fails |
| [T-327](config.md) | P3 | M | backlog | feature | done | `podssh config import` from mRemoteNG |
| [T-328](config.md) | P3 | M | backlog | feature | blocked | `podssh config import` from FinalShell and Termius |
| [T-329](roads.md) | P2 | S | none | defect | done | Carry the patch of iroh-relay to iroh 1.4.1 (Azathothas/podssh#53) |
| [T-330](repo.md) | P3 | M | none | chore | done | Dependabot's major updates: sha1 0.11, vt100 0.16, x25519-dalek 3, aes-gcm 0.11 |
| [T-331](roads.md) | P3 | S | backlog | defect | done | The layer's `CLOSE` before the exit of `job`, `pipe`, `health`, `containers` and `--upgrade` on `cf://` |
| [T-332](resume.md) | P3 | M | backlog | feature | done | A notice of silence with `--direct` |
| [T-333](repo.md) | P3 | S | none | chore | done | aes-gcm 0.11 and chacha20poly1305 0.11 in `podssh-ws` |
| [T-334](ts.md) | P2 | M | M9 | measurement | done | A headscale stand-in for the live runs of `podssh ts` |
| [T-335](resume.md) | P2 | S | M9 | defect | done | The iroh cells of the throughput run may not cross a relay |
| [T-336](relay.md) | P2 | M | M10 | defect | done | The relay holds a slow client's bytes with no bound, and closes nothing |
| [T-337](repo.md) | P1 | M | none | defect | done | The publish job runs actions by tags that can move, before it attests the binaries |
| [T-338](relay.md) | P2 | M | none | chore | done | The relay's facts are read by their line, and only a push checks the live relay |
| [T-339](roads.md) | P2 | M | backlog | chore | done | Nothing watches the quick tunnel's pin of cloudflared, and its edge names are fixed |
| [T-340](ws.md) | P2 | M | backlog | defect | done | On Windows and macOS podssh reads no store of the system, and `UnknownIssuer` comes with no hint |
| [T-341](repo.md) | P2 | M | none | chore | done | Nothing watches the upstreams of the vendored crates |
| [T-342](relay.md) | P2 | M | backlog | defect | done | The relay's limits are compiled in, and nothing compares them with `/relays.json` |
| [T-343](repo.md) | P3 | S | none | chore | done | The release takes Zig from one site, builds armv7 with an unchecked rust, and runs an unpinned schema check |
| [T-344](ws.md) | P3 | M | backlog | feature | done | DNS over HTTPS: two operators, one encoding, and no memory of the addresses that worked |
| [T-345](ws.md) | P3 | S | backlog | defect | done | Only `doctor` names the clock when a certificate has expired or is not valid yet |
| [T-346](relay.md) | P2 | M | M10 | feature | done | Relay hosts outside the default domain from a signed `/relays.json`, and a list of deployments |
| [T-347](roads.md) | P2 | S | backlog | feature | done | `-J cf://HOST`: a Cloudflare tunnel as the first hop of a jump chain |
| [T-348](roads.md) | P2 | M | backlog | feature | done | The iroh road in the release binaries, and a notice when n0 refuses an old iroh |
| [T-349](roads.md) | P2 | L | backlog | feature | done | A DERP link through Tailscale's tailcat relays, a second carrier of the reverse road |
| [T-350](roads.md) | P3 | M | backlog | feature | done | A pkarr record that finds a node whose home relay changed |
| [T-351](roads.md) | P3 | L | backlog | feature | done | Roads through a cloud's own tunnel: GCP IAP TCP forwarding, then EC2 Instance Connect Endpoint |
| [T-352](roads.md) | P3 | L | backlog | feature | done | WARP's MASQUE road over HTTP/2 |
| [T-353](roads.md) | P3 | L | backlog | feature | done | Tor through Arti, in a feature crate |
| [T-354](resume.md) | P2 | S | backlog | defect | done | A session that closes while it moves can say a loss that was none |
| [T-355](repo.md) | P2 | M | none | chore | done | Dependabot's updates of 2026-10-30 and 2026-10-31, and the curves' 0.14 |
| [T-356](ssh.md) | P1 | M | none | defect | done | russh 0.65.0 fixes six advisories, three of them in the client, and gives the session binding |
| [T-357](cli.md) | P1 | S | backlog | defect | done | `doctor` names `pipe` alone as a listener, and its module says that it alone calls `bind()` |
| [T-358](cli.md) | P1 | S | backlog | defect | done | `doctor` measures a bind and never a listen, so a host that refuses `listen()` reads as one that listens |
| [T-359](roads.md) | P2 | M | backlog | defect | done | The iroh road takes UDP on a bind alone, and `doctor` says that it may go direct with nothing sent |
| [T-360](repo.md) | P2 | M | none | defect | done | Nothing reads `TODO/issues.md`: issues #59 to #63 have no row, and no check compares the map with GitHub |
| [T-361](repo.md) | P2 | S | none | defect | done | A Prove may name a test target or a script that no longer exists, and the record's check passes |
| [T-362](repo.md) | P3 | S | none | chore | done | A claim that something is not built yet carries no date or entry, and a status beside an id is not checked |
| [T-363](roads.md) | P3 | M | backlog | feature | done | The direct road is never tried after the relay hosts fail, though the road table says that a probe chooses it |
| [T-365](forwarding.md) | P2 | M | backlog | feature | done | `-R` with a socket path on either side, and the remote SOCKS form, as OpenSSH carries them |
| [T-366](ws.md) | P3 | S | backlog | feature | done | `doctor` asks the proxy for an address as well as for names, and says which of the two it takes |
| [T-367](pipe.md) | P3 | M | backlog | feature | done | `http-listen:`: `podssh pipe` as an HTTP CONNECT proxy, for programs that know only `HTTPS_PROXY` |
| [T-368](pipe.md) | P3 | M | backlog | feature | done | `ws:`, `wss:` and `ws-listen:` as addresses of `podssh pipe` |
| [T-369](roads.md) | P3 | M | backlog | feature | done | `--forwarder TEMPLATE`: a road through a WebSocket forwarder that takes the target from its URL |
| [T-370](roads.md) | P3 | S | backlog | feature | done | Built-in templates of other products' public forwarders, and a fallback to them |
| [T-371](roads.md) | P3 | M | backlog | measurement | done | A `-J` hop on port 443 through the proxy, measured, and a `doctor` line for a hop |
| [T-372](roads.md) | P3 | M | backlog | feature | done | A hop or a destination whose SSH is wrapped in TLS: `ssh+tls://` |
| [T-373](roads.md) | P3 | M | backlog | feature | done | A Shadowsocks road, from a file of `ss://` lines that a subscription can refresh |
| [T-374](roads.md) | P3 | M | backlog | feature | done | The quick tunnel's edge through WARP's tunnel, for a node whose cage reaches port 443 only |
| [T-375](release.md) | P2 | M | none | feature | done | `podssh update`: the release for its own target, checked, in place of the binary |
| [T-376](roads.md) | P3 | S | backlog | chore | blocked | The live run of the roads through a cloud's own tunnel (T-351) |
| [T-377](ws.md) | P1 | S | none | defect | done | The keys of podssh's own AEAD ciphers outlive their use, since chacha20poly1305 0.11 |
| [T-378](roads.md) | P3 | S | backlog | defect | done | The quick tunnel's loop over HTTP/2 may read the connection's end as its control stream's |
| [T-379](roads.md) | P2 | L | backlog | feature | done | The DERP road in the command line, in the race of T-164, and as the fallback that Q50 allows |
| [T-380](cli.md) | P2 | L | backlog | feature | done | `--detach`: a run of podssh sent into the background by podssh itself |
| [T-381](cli.md) | P3 | M | backlog | feature | done | `--detach` on Linux leaves the session's scope of systemd, as tmux does |
| [T-382](cli.md) | P2 | M | backlog | defect | done | `podssh session start` asks no prompt, and on Windows stays in the caller's job |
| [T-383](cli.md) | P2 | S | backlog | measurement | done | `--detach` on Windows and macOS, measured in GitHub Actions |
| [T-384](ts.md) | P3 | S | backlog | defect | done | A panic of kameo 0.21.1 in the fork's dialer when the control server refuses the node |
| [T-385](roads.md) | P3 | L | backlog | feature | done | meek and WebTunnel inside the Tor road's process, for a cage that reaches no Tor relay |
| [T-386](repo.md) | P2 | M | none | chore | done | Dependabot's updates of 2026-11-01: the digest 0.11 line, rand 0.10 and Tailscale 1.104 |
| [T-387](resume.md) | P1 | M | none | defect | done | A bulk session through a node loses its link each 35 s, and never moves |
| [T-388](resume.md) | P1 | M | none | defect | done | A move through a node on the live relay ends the node's socket with 1003 |
| [T-389](cli.md) | P1 | S | none | defect | done | A failed write of a line on stderr aborts podssh: a detached node ends when its log's disk is full |
| [T-390](cli.md) | P1 | L | none | feature | done | `--detach --restart`: a resident supervisor that starts the detached run again when it ends |
| [T-391](ssh.md) | P1 | S | none | feature | done | `--persist` that never gives up, for a tunnel of `-N` |
| [T-392](cli.md) | P2 | M | none | feature | done | A lock for each detached run, with its list, its status and its stop |
| [T-393](serve.md) | P1 | M | none | feature | done | `--install` that always restarts: systemd without a start limit, a cron watchdog, a LaunchAgent; and `ssh -N -R --persist` |
| [T-394](cli.md) | P2 | M | none | feature | done | A heartbeat of the detached run, which its supervisor watches |
| [T-395](reverse.md) | P2 | M | none | feature | done | A pair's expiry ends a node for good: warn before it, and pair again where the relay allows |
| [T-396](release.md) | P2 | S | none | feature | done | `podssh update` keeps the binary before it, and runs the new one once before it takes its place |
| [T-397](cli.md) | P3 | S | none | defect | done | `--detach`'s smaller gaps: no `/dev/null`, a rotation that loses lines, old files, the working directory |
| [T-398](roads.md) | P2 | M | none | defect | done | WARP's tunnel under volume: h2's budget of small frames, the inbound read while a packet waits, and a live copy of 16 MiB |
| [T-399](roads.md) | P2 | M | none | defect | done | WARP: a front door's key that is not the device record's is taken for a proxy, for the whole run |
| [T-400](roads.md) | P2 | M | none | feature | done | The quick tunnel's legs raced with a stagger, and a probe of UDP before QUIC |
| [T-401](roads.md) | P2 | S | none | defect | done | The quick tunnel's provisioning: Retry-After honoured, and the edge's text cleaned before it is shown |
| [T-402](roads.md) | P3 | M | none | feature | done | The quick tunnel on GOAWAY: the next connection at once, the old one drained, and a second connection |
| [T-403](robustness.md) | P3 | S | none | defect | done | The Cap'n Proto reader allocates for each element of a list before it reads one; fuzz targets for the quick tunnel's parsers |
| [T-404](roads.md) | P3 | S | none | chore | done | The quick tunnel's registration: the features of cloudflared 2026.10.7, and an answer to a push of configuration |
| [T-405](ws.md) | P3 | S | none | defect | done | DoH asks by an address, which a proxy that refuses addresses refuses |
| [T-406](roads.md) | P3 | S | none | docs | done | The edge's facts that cfrs's testers measured, in the design as a third party's |
| [T-407](relay.md) | P3 | S | none | defect | done | A relay's Retry-After reaches a line as it came, with its terminal controls |
| [T-408](roads.md) | P3 | S | none | defect | done | The quick tunnel's server keeps h2's own budget of small frames |
| [T-409](reverse.md) | P1 | S | none | defect | done | A node that the relay closes for a fault (1003, 1009) ends for good |
| [T-410](resume.md) | P1 | M | none | defect | done | From GitHub's network, the first move through a node still meets a frame for a forgotten id |
| [T-411](roads.md) | P3 | M | none | defect | done | The quick tunnel over QUIC resets a push of configuration |
| [T-412](reverse.md) | P2 | S | none | defect | done | The stand-in relay drops a frame of an unknown session, which the live relay answers with 1003 |
| [T-413](ws.md) | P1 | S | none | defect | done | The test of DoH over HTTP/2 failed in CI: two equal bounds raced |
| [T-414](roads.md) | P3 | S | none | feature | done | The quick tunnel keeps a second connection to the edge, to its other region |
| [T-415](release.md) | P2 | S | none | defect | done | On GitHub's runner the box's /dev/tty probe waits 40 minutes, so box.yml measures nothing |
| [T-416](reverse.md) | P1 | S | none | defect | done | A node that starts right after the pair's last node ended meets 409 and exits |
| [T-417](copy.md) | P2 | M | none | defect | done | `cp` spends some 14 round trips on each small file, so a tree of small files crawls through the relay |
| [T-418](ws.md) | P1 | S | none | defect | done | The test of DoH over HTTP/2 spun on h2's repeated error, and the client tore its socket |
| [T-419](roads.md) | P1 | S | none | defect | done | WARP's front door showed another certificate once, and the road gave up at the first |
| [T-420](reverse.md) | P1 | S | none | defect | done | The strict stand-in failed the test of a stopped relay host at random: a frame in flight |
| [T-421](relay.md) | P3 | S | M10 | defect | done | A client's lost link during a node's bulk closes the node's whole socket on the relay |
| [T-422](release.md) | P1 | S | M9 | defect | done | railway.new refuses anonymous visitors for hours, and two checks of the release fail on it |
| [T-423](release.md) | P1 | S | none | defect | done | The test of a session's lock found it still held on macOS just after its holder went |
| [T-424](release.md) | P1 | S | none | defect | done | `-M` leaves its control socket when its connection fails before the master serves |
| [T-425](release.md) | P1 | S | M9 | defect | done | The public IRC networks turn the relay's address away, and the release check's row irc.live fails on it |
| [T-426](release.md) | P1 | S | none | defect | done | `podssh update` of a build of a release, before the first release, says that it found no list |
| [T-427](mesh.md) | P1 | L | M10 | feature | done | The relay's reverse road in podssh's relay role |
| [T-428](mesh.md) | P1 | M | M10 | feature | done | The relay role behind a node's quick tunnel, with no listener |
| [T-429](mesh.md) | P1 | L | M10 | feature | done | The net: an owner's signed list of its nodes, and their names |
| [T-430](mesh.md) | P2 | M | M10 | feature | done | The net's policy: who may reach which node, share and exit |
| [T-431](mesh.md) | P1 | L | M10 | feature | done | Exit mode: a node's egress for its owner's forward road |
| [T-432](mesh.md) | P2 | M | M10 | feature | done | Routes: a node reaches its private networks for the net |
| [T-433](mesh.md) | P2 | M | M10 | feature | done | `podssh share`: a node's local services by name, for the net |
| [T-434](mesh.md) | P2 | M | M10 | feature | done | A member that relays between two other members |
| [T-435](mesh.md) | P2 | M | M10 | feature | done | `status`, `ping` and `doctor` for the net |
| [T-436](mesh.md) | P2 | M | M10 | feature | done | The magic-wormhole transit relay as a carrier of a pair's road |
| [T-437](mesh.md) | P2 | M | M10 | feature | done | Piping Server, a road for a proxy that refuses the WebSocket upgrade |
| [T-438](mesh.md) | P3 | M | M10 | feature | done | Wisp: the demo server as a forwarder, and the Wisp protocol |
| [T-439](mesh.md) | P2 | M | M10 | feature | done | HTTP CONNECT to a second proxy over TLS, HTTP/1.1 and HTTP/2 |
| [T-440](mesh.md) | P2 | L | M10 | feature | done | VLESS over a WebSocket and over XHTTP |
| [T-441](mesh.md) | P3 | M | M10 | feature | done | wstunnel's protocol |
| [T-442](mesh.md) | P3 | M | M10 | research | done | More public services and standard protocols that fit |
| [T-443](mesh.md) | P2 | S | M10 | defect | done | The resumable layer's window on the pair's road is above the relay's bound |
| [T-444](mesh.md) | P3 | S | M10 | feature | done | One TLS configuration for each trust in a process, so that TLS resumes |
| [T-445](mesh.md) | P2 | S | M10 | feature | done | A node's record names each of its roads |
| [T-446](mesh.md) | P2 | M | M10 | release | partial | The release of milestone M10: betas `v1.1.0-beta.N`, then `v1.1.0` |
| [T-447](mesh.md) | P2 | M | M10 | feature | done | `podssh relay serve` takes its certificate from ACME, and reads it again on SIGHUP |
| [T-448](mesh.md) | P2 | M | M10 | feature | done | The relay role mints tokens for the keys of an allowlist or of the net |
| [T-449](mesh.md) | P2 | S | M10 | defect | done | A test of the podssh-relay suite failed once in 11 runs, unnamed |
| [T-450](mesh.md) | P3 | S | M10 | defect | done | Three live runs of the transit road met nobody within 20 s |
| [T-451](mesh.md) | P2 | M | M10 | measurement | done | The Piping Server road from end to end: `podssh node` and `ssh node://` behind a proxy that refuses the upgrade |
| [T-452](mesh.md) | P3 | S | M10 | feature | done | A node of the DERP road whose key is a member of the net starts with no `--allow` |
| [T-453](mesh.md) | P3 | S | M10 | feature | done | `podssh cp` and `podssh sftp` reach a member of the net by its name alone |
| [T-454](mesh.md) | P2 | S | M10 | feature | done | The relay role brakes `/v1/mint` and `/v1/pair` for each address |
| [T-455](mesh.md) | P2 | S | M10 | feature | done | The relay role mints for the members of the net |
| [T-456](mesh.md) | P3 | M | M10 | feature | done | XHTTP over HTTP/1.1, on a second connection |
| [T-457](mesh.md) | P2 | M | M10 | feature | done | The relay role dials its targets through the host's `HTTPS_PROXY` |
| [T-458](mesh.md) | P2 | S | M10 | feature | done | `podssh doctor --exit NAME`: the exit, its verdict and the road that reached it |
| [T-459](mesh.md) | P3 | M | M10 | feature | done | The quick tunnel's node lends its egress (`--exit` with `--quick-tunnel`) |
| [T-460](ssh.md) | P1 | M | none | defect | done | A reply to a global request that carries data ends the connection: a quiet minute with keepalives, and a refused `-R` |
| [T-461](ssh.md) | P1 | S | none | defect | done | A link that ends after the exit status and before the output's end gives that status: output cut at the relay's 64 MiB exits 0 |
| [T-462](ssh.md) | P2 | S | none | defect | done | A `-J` hop whose channel opens and then carries nothing ends in a bare handshake timeout, and the open has no limit |
| [T-463](ssh.md) | P2 | M | none | feature | done | A warning before the relay's idle cut, while the user can still act |
| [T-464](ssh.md) | P2 | S | none | defect | done | A connection that ends right after the login reads as a refused session, or as a loss with no cause |
| [T-465](robustness.md) | P1 | S | none | defect | done | `pipe`'s test of `unix-connect` waited past its 10 s once on macOS |
| [T-470](copy.md) | P2 | S | none | defect | done | `cp --delta` sends the whole file with no word when the server cannot take a delta |
| [T-471](copy.md) | P1 | M | none | defect | done | `sftp`'s `ls -l` is not OpenSSH's long form, and five switches of its `ls` do nothing |
| [T-472](copy.md) | P2 | M | none | feature | done | `cp`, `mv` and `run` say nothing of what they did without `-v`, and nothing in a pipe while a copy runs |
| [T-473](copy.md) | P3 | M | none | feature | done | `cp` and `mv` have no `--no-clobber`, `--update` or `--backup` |
| [T-474](copy.md) | P2 | S | none | feature | done | `cp` copies many small files one at a time unless `--parallel` is given |
| [T-475](multi.md) | P3 | S | none | feature | done | `podssh run` has no `--dry-run`, and its help names neither `.podsshignore` nor the paths that never go |
| [T-476](copy.md) | P2 | S | none | defect | done | `cp -r` says its first failure twice, and exits 66 for a device, FIFO or socket that it skips by design |
| [T-480](multi.md) | P2 | M | none | defect | done | `health` gives the host's CPUs and memory where a container's cgroup allows fewer |
| [T-481](multi.md) | P2 | M | none | feature | done | `job` and `--persist` on a host with no tmux: the command that installs it, and jobs with no tmux when asked |
| [T-482](multi.md) | P2 | L | none | feature | done | `health --preflight`: what the far host allows, from one login, before a long command needs it |
| [T-483](pipe.md) | P3 | S | none | feature | done | `http-listen:` takes `ssh:[USER@]HOP` with no target, and `pipe --help` shows the proxy of an SSH server with its client |
| [T-484](multi.md) | P3 | M | none | feature | done | `each --json` and `each --result-file`: each host's status, failure and streams in one object |
| [T-485](multi.md) | P3 | S | none | feature | done | `job log --follow`: a job's output as it comes, on one connection, then its status |
| [T-486](machine.md) | P3 | M | none | feature | done | `--result-file` for `cp`, `mv`, `scp`, `run` and `sftp`, in the schema of `ssh --result-file` |
| [T-487](ws.md) | P3 | S | none | feature | done | `doctor` says once that each TLS handshake was reset, and tells a reset from a timeout |
| [T-488](machine.md) | P3 | L | none | feature | done | `podssh mcp` offers `cp`, `job`, `health` and `session` as tools, behind the gate of `ssh_exec` |
| [T-489](irc.md) | P3 | S | none | feature | done | `chat --listen --linger`: a listener that stays for each peer after its input ended |
| [T-490](mesh.md) | P2 | M | M10 | feature | done | chisel's protocol: a chisel server as the road |
| [T-491](mesh.md) | P3 | M | M10 | feature | done | Trojan over TLS and over a WebSocket |
| [T-492](mesh.md) | P3 | M | M10 | feature | done | Shadowsocks 2022 (SIP022) for `--shadowsocks` |
| [T-493](mesh.md) | P2 | M | M10 | feature | done | Shadowsocks in a WebSocket, as Outline's servers serve it, and `ssconf://` keys |
| [T-494](mesh.md) | P3 | S | M10 | measurement | done | `--via` against NaiveProxy's server, and the words of a probe-resistant proxy |
| [T-495](mesh.md) | P3 | M | M10 | feature | done | `-J upterm://SESSION@HOST`: a session of upterm's host as the first hop |
| [T-496](mesh.md) | P3 | S | M10 | feature | done | ntfy.sh, a meeting point of the pairing where a proxy refuses the WebSocket upgrade |
| [T-497](mesh.md) | P3 | S | M10 | feature | done | A second public Piping Server, `piping.onrender.com` |
| [T-498](mesh.md) | P3 | L | M10 | feature | done | frp's protocol: a podssh node behind the user's frps, and its visitor |
| [T-499](mesh.md) | P3 | M | M10 | feature | open | IETF's connect-tcp, once it is an RFC |
| [T-500](ssh.md) | P1 | S | none | defect | done | A destination with no user name is refused when `USER`, `LOGNAME` and `USERNAME` are unset, where OpenSSH reads the user database |
| [T-501](ssh.md) | P1 | S | none | defect | done | `--su` waits for ever when its password cannot be given: a cancelled `SSH_ASKPASS` leaves su waiting, and podssh with it |
| [T-502](config.md) | P2 | S | none | defect | done | `-o ProxyCommand=none` does not beat a file's `ProxyCommand`, and the first `ProxyCommand` of a file does not hold |
| [T-503](ssh.md) | P2 | S | none | defect | done | The direct road dials a host name that the relay road refuses, and refuses a blank only at the dial, with 255 |
| [T-504](multi.md) | P1 | S | none | defect | done | `each` splits a host of the command line at a blank, and runs the command on hosts that nobody named |
| [T-505](config.md) | P2 | M | none | defect | done | Keywords that restrict a connection (`Ciphers`, `HostKeyAlgorithms`, `RequiredRSASize` and others) are accepted with no effect and no word, and the manual says that they change nothing |
| [T-506](multi.md) | P3 | S | none | defect | done | `session list` and `detached list` print nothing when there is nothing to list, and `session list` drops a session that does not answer |
| [T-507](release.md) | P3 | S | none | defect | done | `update` to a release with no `--rollback` names `--rollback` as the way back |
| [T-508](copy.md) | P3 | S | none | feature | done | `scp` and `sftp` take no `--timeout`, where `cp` and `mv` need one with no terminal, and no manual says why |
| [T-509](roads.md) | P2 | S | none | defect | done | The fallback to other products' forwarders follows a failure at the target, which no forwarder mends, and `doctor` counts it as checked |
| [T-510](copy.md) | P3 | S | none | feature | done | `edit` with no terminal refuses an editor that needs none, and a copy kept after a conflict stays for ever |
| [T-511](machine.md) | P3 | M | none | feature | done | `doctor` checks each road one after another, 22 to 40 s, roads that the run did not ask for among them |
| [T-512](cli.md) | P3 | S | none | docs | done | The help and the manual leave out eight facts that the report of 2026-11-02 found by trial or after a refusal |
| [T-530](mesh.md) | P2 | L | M10 | feature | done | OpenTunnel, a blind TLS tunnel with no account, as a carrier of the reverse road |
| [T-531](mesh.md) | P2 | M | M10 | feature | done | The OpenTunnel road in the command line: `podssh node --opentunnel` and `ssh node://` |
| [T-532](mesh.md) | P3 | M | M10 | feature | done | `podssh funnel` through OpenTunnel, with TLS that ends at the node |
| [T-533](mesh.md) | P3 | S | M10 | docs | done | The manual says which public services podssh tries last, and which it never names |
| [T-534](mesh.md) | P2 | M | M10 | feature | done | Tailscale's main DERP fleet after tailcat's: a short test that it lets podssh in, then the fallback |
| [T-535](mesh.md) | P2 | M | M10 | feature | done | The public Wisp servers that their operators run for that use, as forwarders after the demo server |
| [T-536](mesh.md) | P3 | S | M10 | research | done | NetBird: whether its relays or its signal server carry a podssh session with no account |
| [T-537](mesh.md) | P3 | S | M10 | research | done | Firezone: whether its relays or its portal carry a podssh session with no account |
| [T-538](mesh.md) | P3 | M | M10 | research | done | ZeroTier: whether its roots and its TCP relay on 443 carry a podssh session |
| [T-539](mesh.md) | P3 | M | M10 | research | done | Tox: whether its TCP relays on 443 carry a podssh session between two keys |
| [T-540](mesh.md) | P3 | M | M10 | research | done | Yggdrasil again, under Q77: a port of its links and routing, over its peers on 443 |
| [T-541](mesh.md) | P3 | S | M10 | research | done | croc: whether a public croc relay carries a podssh session from a host with 443 alone |
| [T-542](mesh.md) | P3 | M | M10 | research | done | HyperDHT: whether Holepunch's DHT and its relays reach a podssh end by its key |
| [T-543](mesh.md) | P3 | S | M10 | research | done | Cabal: whether it adds a carrier or a meeting point beyond HyperDHT |
| [T-544](mesh.md) | P3 | S | M10 | research | done | Hyphanet: whether a podssh end can use it with no node of its own |
| [T-545](mesh.md) | P3 | M | M10 | feature | done | Nostr's ephemeral events as a meeting point of the pairing by a short code |
| [T-546](mesh.md) | P3 | S | M10 | research | done | Trackers as meeting points: whether a BitTorrent or WebTorrent tracker passes the pairing's messages |
| [T-547](mesh.md) | P3 | M | M10 | research | done | The pub/sub networks and the public MQTT brokers, as carriers or meeting points |
| [T-548](mesh.md) | P2 | L | M10 | feature | done | Pinggy as a last fallback of the reverse road: SSH inside TLS on 443, and a TLS tunnel that ends at the node |
| [T-549](mesh.md) | P3 | M | M10 | feature | done | Serveo as a last fallback: a node's alias by SSH, and a client's hop through it |
| [T-550](mesh.md) | P3 | S | M10 | feature | done | The quick tunnel's node takes its net's members as its door, with no `--allow` |
| [T-551](mesh.md) | P3 | M | M10 | feature | done | A copy to a node races the roads that `podssh ssh` races, not the pair's road alone |
| [T-560](roads.md) | P2 | S | none | defect | done | WARP's road opens on TLS to the front door, and never proves that the tunnel carries a packet |
| [T-561](roads.md) | P2 | M | none | feature | done | WARP's road dials one constant address, not the peers that WARP's API gave |
| [T-562](roads.md) | P3 | S | none | feature | done | WARP's registration dials one name of the API, with no second route |
| [T-563](relay.md) | P2 | S | none | defect | done | The relay's record forgets a host that opens, and one road's failure moves the host on each road |
| [T-564](robustness.md) | P3 | S | none | feature | done | podssh never raises its soft limit of open files, so a wide `cp --parallel` or `each` meets `EMFILE` |
| [T-565](mesh.md) | P3 | M | M10 | feature | done | localhost.run as a last fallback: the relay role behind a tunnel of HTTP made by `ssh -R` |
| [T-566](mesh.md) | P3 | S | M10 | feature | done | srv.us as a last fallback: an HTTPS name derived from the node's SSH key |
| [T-567](mesh.md) | P3 | S | M10 | feature | done | tunnl.gg as a last fallback, a word of the tunnel of HTTP made by `ssh -R` |
| [T-568](mesh.md) | P3 | M | M10 | feature | done | localtunnel as a last fallback: the relay role behind `localtunnel.me` |
| [T-569](mesh.md) | P3 | M | M10 | feature | done | bore.pub as a last fallback: a raw TCP port for the node, reached by the client's other roads |
| [T-570](mesh.md) | P3 | S | M10 | feature | done | `ssh-j.com` as a last fallback: a public SSH jump and forward by name |
| [T-571](mesh.md) | P3 | M | M10 | feature | done | Syncthing's relays on 443 as a last fallback of the reverse road |
| [T-572](mesh.md) | P3 | M | M10 | research | done | File hosts and paste sites as a carrier that stores and forwards: the research |
| [T-573](mesh.md) | P3 | S | M10 | research | done | VMess's protocol: the research, for the public proxy nodes that speak it alone |
| [T-574](mesh.md) | P2 | M | M10 | feature | done | The public proxy nodes of aggregator lists (VLESS, Trojan) as a last fallback of the forward road |
| [T-575](mesh.md) | P3 | S | M10 | feature | done | serv00's public Piping Server as the third server of the Piping Server road |
| [T-576](mesh.md) | P3 | S | M10 | feature | done | HTTP Relay's demo server as a last fallback, in the Piping Server road's pieces |
| [T-577](mesh.md) | P3 | S | M10 | research | done | Bare servers as a hop to a WebSocket road: the research |
| [T-578](mesh.md) | P3 | L | M10 | feature | done | Tor's onion services: a node reached by its onion address, through the Tor road |
| [T-579](mesh.md) | P3 | S | M10 | research | done | libp2p's public circuit relays: whether links of 128 KiB and 2 minutes carry a session |
| [T-580](mesh.md) | P3 | L | M10 | feature | done | Hysteria 2 as a client road over QUIC, where a probe found that UDP passes |
| [T-581](mesh.md) | P3 | M | M10 | feature | done | TUIC version 5 as a client road over QUIC, where a probe found that UDP passes |
| [T-582](mesh.md) | P3 | L | M10 | feature | done | MASQUE over HTTP/3: WARP's connect-ip on UDP, where a probe found that UDP passes |
| [T-583](ssh.md) | P3 | S | none | feature | done | The warning before the relay's idle cut with `--persist` and `--upgrade` |
| [T-584](release.md) | P1 | M | none | release | done | Publish `v1.0.1`, the repairs of the testers' defects |
| [T-585](roads.md) | P3 | S | none | defect | done | WARP's road names a proxy that re-terminates TLS on a road with no proxy |
| [T-586](resume.md) | P1 | M | none | defect | done | A node holds each session whose OpenSSH client ended its `operator`, so 16 short logins in 10 minutes fill its budget and it refuses each new one |
| [T-587](reverse.md) | P2 | S | none | feature | done | `podssh proxy` takes no `node://NAME`, and its help never names `operator`, the ProxyCommand form of a node |
| [T-588](ssh.md) | P1 | M | none | defect | done | `ssh node://` waits ConnectTimeout for an SSH handshake that OpenSSH through `operator` finishes on the same node, and says nothing of what came |
| [T-589](reverse.md) | P2 | S | none | feature | done | `operator` and `proxy` take no `--ConnectTimeout`, so a ProxyCommand has no bound of its own on reaching its far end |
| [T-590](roads.md) | P2 | S | none | feature | done | A roost on a host with no sshd says `Connection refused`, not that no sshd is installed, and `doctor` has no line for a roost |
| [T-591](reverse.md) | P2 | S | none | feature | done | An operator's host cannot see its pair's expiry: `relay status` reads the store alone, and `relay pair` does not say the way past the expiry |
| [T-592](mesh.md) | P3 | M | M10 | feature | done | A pair that its owner renews in podssh's relay role, so that a node of the role outlives 72 h with its operators' file unchanged |
| [T-593](relay.md) | P2 | S | none | defect | done | The cache follows `HOME` into another user's home: root's node key goes under that user's `.cache`, which podssh can make root's own |
| [T-594](repo.md) | P2 | S | none | docs | done | `docs/STATUS.md` reads `main` and never says so: the exit node reads as working, and the release has none |
| [T-595](mesh.md) | P2 | L | M10 | feature | done | A carrier of the node's road over a byte stream that exists already (`stdio`, `fd:N`, `exec:CMD`), for a host whose every road out is closed |
| [T-596](mesh.md) | P3 | S | M10 | feature | done | The exit over a carrier: a host that grants an exec channel alone gets egress through its other end |
| [T-597](repo.md) | P3 | S | none | chore | done | Dependabot's updates of 2026-11-02: Python 3.15 for the box's proxy, the build image's digest, sha2 0.11.1 and simple-dns 0.13 |
| [T-598](ssh.md) | P3 | S | none | defect | done | On a cloud container's host, a peer that stops reading below SSH with `--direct` ends the session after 240 s on the keepalives, not after 60 s on the stuck write |
| [T-599](roads.md) | P2 | M | none | defect | done | The stand-in edge's echo of 1 MiB inside WARP's tunnel stalls at random |
| [T-600](resume.md) | P2 | S | none | defect | done | A resume that comes before the first link's task carries its session ends the session, as while a node opens its target |
| [T-601](reverse.md) | P2 | S | none | defect | done | A node's `serve` that is dropped leaves its writer holding the socket, so the far side never sees the node go while a session of it lives |
| [T-602](mesh.md) | P2 | S | M10 | defect | done | The relay role's test of two sessions of 2 MiB each way fails under load, on the limits of a road with no flow control |
| [T-603](multi.md) | P2 | S | none | defect | done | On the macOS runner, `job log --follow` once ended with exit 0 after a job's first line, the second never given |
| [T-604](ws.md) | P3 | S | none | feature | done | `doctor`'s diagnosis of the TLS handshakes counts no resolver of DNS over HTTPS and no relay of n0's |
| [T-605](relay.md) | P2 | M | none | measurement | done | A harness that measures the relay hosts and the roads through podssh's own binary, adapted from the operator's archive of relay research |
| [T-606](relay.md) | P2 | M | M10 | feature | done | `podssh relay rank`: each relay host measured on demand, and the rank kept in the cache beside the record of failures |
| [T-607](relay.md) | P2 | M | M10 | feature | done | The default list of relay hosts takes the rank: the best three of the pool in the rank's order, and samples of each session's own race |
| [T-608](relay.md) | P3 | S | M10 | feature | done | A rank that podssh makes unasked, in the background of a session, once a day for an egress |
| [T-609](ssh.md) | P1 | S | none | defect | done | An ECDSA key of P-256 whose scalar OpenSSH writes in 31 bytes is refused: "SshKey: length invalid" |
| [T-610](relay.md) | P2 | S | M10 | defect | done | `relay info` shows the relay's `rank` and `score_ms`, which change with the edge that answered, as an order |
| [T-611](mesh.md) | P3 | S | M10 | feature | done | A node's record of pkarr names its OpenTunnel name, and a member's client races it |
| [T-612](resume.md) | P2 | S | M10 | feature | done | A client of a node can turn the resumable layer off: `--no-resume` |
| [T-613](reverse.md) | P3 | S | M10 | feature | done | `operator`, `proxy` and `pipe`'s remote sides take `--timeout` and `PODSSH_TIMEOUT` as other names of `--ConnectTimeout` |
| [T-614](mesh.md) | P2 | M | M10 | feature | done | `ssh`, `proxy` and `pipe` take `--exit` beside `--carrier`, as `exit --listen` does |
| [T-615](reverse.md) | P3 | M | M10 | feature | done | A connect token for each session, and a stop token that the node rotates, in podssh's relay role |
| [T-616](mesh.md) | P3 | M | M10 | feature | done | `podssh net invite`: a new device joins the net by a short code |
| [T-617](mesh.md) | P3 | S | M10 | feature | done | The net's document names each relay member's hosts, for its signed list |
| [T-618](relay.md) | P2 | S | M10 | defect | done | `relay info` names neither `podssh relay rank` nor the order that this host's runs take, which T-610 left for T-606 and T-607 |
| [T-619](relay.md) | P3 | S | M10 | docs | done | The note to the relay's operator asks nothing of `/relays.json`'s rank, which changes with the edge that answered |
| [T-620](reverse.md) | P3 | S | M10 | defect | done | The stop token's rotation and the renewal follow the node's next pair at expiry |
| [T-621](mesh.md) | P3 | M | M10 | feature | done | TURN with RFC 6062: a TURN server that the user runs, as a road with no relay |
| [T-622](roads.md) | P3 | M | M10 | feature | done | The HTTP road's one-POST form: one request carries both ways, where the way streams a body |
| [T-623](mesh.md) | P3 | S | M10 | research | done | smee.io, a POST in and server-sent events out, as a carrier where a proxy refuses the upgrade: the research |
| [T-624](mesh.md) | P3 | S | M10 | research | done | hostc, Tunnelmole and Sandhole's public server as last fallbacks of the reverse road: the research |
| [T-625](mesh.md) | P3 | S | M10 | measurement | done | The rates of the Piping Server road through `ppng.io` and of the Wisp demo server, measured through podssh |
| [T-626](mesh.md) | P3 | S | M10 | research | done | I2P, Nym and cjdns: whether an overlay of peer addresses carries a podssh pair: the research |
| [T-627](robustness.md) | P1 | S | M10 | defect | done | The relay role's test of a resume by the next token of one leg timed out once in the relay crate's suite |
| [T-628](mesh.md) | P1 | S | M10 | defect | done | The relay role's refusal of a target names the address that its name resolved to, so a holder of a token maps the role's network |
| [T-629](relay.md) | P2 | S | M10 | feature | done | `podssh relay serve` keeps each capability of its start after the bind, while it serves each client |
| [T-630](reverse.md) | P2 | S | M10 | feature | done | The relay role's table of 4096 pairs keeps no share for each key, so one key of a list can take each place |
| [T-631](serve.md) | P3 | S | backlog | feature | done | `podssh serve --listen`: a deadline from the accept for a client that never logs in, and a cap on those that have not |
| [T-632](resume.md) | P2 | S | none | feature | done | The resumable layer has no record that ends one direction, so a half-close ends the whole session where no channel runs above it |
| [T-633](reverse.md) | P3 | S | M10 | feature | done | No rule, written once, for a member of an answer that is absent where it carries a guarantee, and no helper that reads `None` and `false` alike |
| [T-634](cli.md) | P3 | S | none | feature | done | A `PODSSH_*` variable that a release stopped reading is ignored in silence; there is no table of retired names |
| [T-635](relay.md) | P2 | S | M10 | feature | done | `podssh relay serve` has no list of private targets between public ones alone and `--allow-private` |
| [T-636](relay.md) | P3 | M | M10 | feature | done | The relay role counts no bytes for each key across its sessions, and keeps no count across a restart |
| [T-637](relay.md) | P3 | M | M10 | feature | done | Sessions of one process that open at once against a failing relay host each dial it, and each waits out its own deadline |
| [T-638](mesh.md) | P3 | M | M10 | feature | done | A node's admission has no question to a person, no cover while a device is present, and no line of who came in by which door |
| [T-639](pipe.md) | P3 | S | none | feature | done | `ws-listen:` answers a request that is no upgrade with a `426` alone; no page from a directory |
| [T-640](robustness.md) | P3 | M | none | feature | done | A service's lines reach the journal at one priority, so `journalctl -p warning` shows none of them |
| [T-641](roads.md) | P3 | M | M10 | feature | done | `doctor` does not say whether this host's NAT keeps one mapping across destinations |
| [T-642](ws.md) | P3 | L | none | feature | done | TLS sends each name in the clear: no Encrypted Client Hello from the name's HTTPS record |
| [T-643](reverse.md) | P3 | M | M10 | feature | done | Neither end of the reverse road compares the `version` of the role's `hello`, and an operator's offer of the net answered plainly says nothing |
| [T-644](relay.md) | P3 | M | M10 | feature | done | `podssh relay serve` cannot share its port with a local sshd: an SSH client on its listener meets the cleartext road |
| [T-645](pipe.md) | P3 | M | none | feature | done | `ws-listen:` refuses an upgrade with no `Sec-WebSocket-Key`, which is the request that podssh's own WebTunnel client sends |
| [T-646](relay.md) | P3 | M | M10 | feature | done | `--mint keys:` takes a file alone, so a role in a read-only image changes whom it mints for only by a rebuild |
| [T-647](reverse.md) | P3 | M | M10 | feature | done | A pair of the relay role is served or ended; no halt that keeps its name and its node's socket |
| [T-648](reverse.md) | P2 | M | none | feature | done | A node's socket queues each session's bytes in one line of 256 places, so one session's backlog delays each other session's |
| [T-649](relay.md) | P3 | L | M10 | feature | done | The relay role ends TLS for each name on its listener, so a node's own HTTPS service cannot be published by its name |
| [T-650](reverse.md) | P3 | L | M10 | feature | done | Each operator's leg waits for its node's `ready` before its first byte: no session opened ahead for a node that asks for spares |
| [T-660](machine.md) | P2 | M | M10 | measurement | done | What a user feels, measured on each road: a key's echo while a download runs, a cold connect and its first command, a bulk copy while one types |
| [T-661](ssh.md) | P2 | M | M10 | feature | done | Typing-aware flow control in podssh's SSH client: a bulk channel's window held to a round trip and 40 ms while a key waits |
| [T-662](ssh.md) | P2 | S | M10 | feature | done | SSH windows that grow to the path where nobody types, to a cap of each road |
| [T-663](resume.md) | P2 | S | M10 | feature | done | Liveness in round trips: a spare link after the larger of three round trips and 1 s, and a check when the host wakes |
| [T-664](ssh.md) | P3 | M | M10 | feature | done | A faster cold connect: TLS tickets kept across runs, a key's signature sent with no query first, and fewer waits before the first command |
| [T-665](roads.md) | P3 | S | M10 | measurement | done | QUIC on the iroh road, tuned and measured on a wide-area path |
| [T-666](roads.md) | P3 | M | M10 | feature | partial | Bulk off the interactive stream: a copy beside a terminal on its own QUIC stream of the same iroh connection |
| [T-667](mesh.md) | P3 | L | M10 | feature | done | QUIC on UDP 443 to podssh's relay role, raced with its TCP roads where a probe found that UDP passes |
| [T-668](reverse.md) | P3 | L | M10 | feature | done | A node that keeps its sessions across its own upgrade: the new binary takes the sockets and the layer's state |
| [T-669](ssh.md) | P3 | S | M10 | measurement | done | Compression of a terminal's output on the relay roads, measured against the session's 64 MiB |
| [T-670](ssh.md) | P3 | M | M10 | feature | done | The download's rate while a key waits on a slow path: win back what T-661 gives up |
| [T-671](relay.md) | P2 | S | M10 | defect | done | The relay role's forward road drops a target's bytes after the client's Close, where the contract keeps them |
| [T-672](ssh.md) | P3 | M | backlog | feature | blocked | TLS tickets kept across runs, once a release of rustls lets a client write one |
| [T-673](ssh.md) | P3 | S | M10 | defect | done | The rate's best on a lossy link: a burst after a loss's stall read as the path's rate |
| [T-674](robustness.md) | P3 | S | none | feature | done | The SSH client's own lines keep one priority in the journal |
| [T-675](ssh.md) | P1 | S | M10 | defect | done | The gate red since T-664: the record of the keys that hosts took loses a change, and the stall's check names the old first request |
| [T-676](roads.md) | P2 | S | M10 | defect | done | A WARP test inherits an earlier test's memory of a re-terminated TLS at a reused port |
| [T-677](relay.md) | P2 | S | M10 | defect | done | A role with some 200 pairs or more does not start again: its file of pairs is read as a file of the cache |
| [T-678](reverse.md) | P3 | M | M10 | feature | done | A node on Windows ends its sessions at its upgrade: no handover of its sockets and its state |
| [T-679](reverse.md) | P3 | M | M10 | feature | done | A node of the iroh, DERP, quick tunnel, Piping Server or OpenTunnel road ends its sessions at its upgrade |
| [T-680](machine.md) | P3 | M | M10 | measurement | done | A cold connect on a long path takes nine round trips, where osewa's takes three |
| [T-681](machine.md) | P3 | M | M10 | measurement | done | The echo beside a download on cellular, wifi and the slow link is 1.5 to 3.5 times osewa's |
| [T-682](resume.md) | P2 | M | M10 | defect | done | M6's check of a stall of 3 minutes on the iroh road hung after its resume, once in CI |
| [T-683](repo.md) | P2 | S | M10 | chore | done | The move to PodUtils/podssh: the repository's name in the code, the manual, the workflows and the documents |
| [T-684](repo.md) | P2 | L | M10 | feature | partial | podcrates: the crates that podssh, podnet and podvm share, in PodUtils/podcrates |
| [T-685](repo.md) | P1 | M | M10 | chore | done | The checks of the retired rules: the gate's `CC=/nonexistent` and its steps at a minimum Rust, edition 2021 |
| [T-686](repo.md) | P2 | S | M10 | chore | done | The publish of the crates to crates.io: `.github/workflows/publish.yml`, apart from the release |
| [T-687](repo.md) | P2 | M | M10 | feature | blocked | The first crates of podssh on crates.io: which crates, under which names, and with what in the place of the vendored patches and the git sources |
| [T-688](repo.md) | P2 | S | M10 | defect | done | Three tests failed once on CI's macOS runner at `67c0768`: the pipe's end of input on a Unix socket, and two of `doh_wire` timed out resolving |
| [T-689](repo.md) | P2 | S | M10 | defect | done | `cargo test -p podssh-relay --test pair_code` overflows its stack on Rust 1.97 in a debug build |
| [T-690](repo.md) | P1 | S | M10 | defect | done | Two regressions of the adoption of `pod-proxy`: an upload through a relay that cuts lost each answer, and `podssh ts` got `socks5://` for its SOCKS5 proxy |
| [T-691](repo.md) | P3 | S | none | chore | done | Dependabot's updates of 2026-11-06: taiki-e/install-action 2.90.0 and aes 0.9.4 |
| [T-692](robustness.md) | P1 | S | none | defect | done | Two background probes of the relay rank met the relay 439 ms apart on Windows, under a gap of 1.2 s |
| [T-693](mesh.md) | P3 | S | M10 | feature | done | `--trojan` against trojan-gfw's and trojan-go's own servers |
| [T-694](mesh.md) | P3 | M | M10 | feature | done | croc's relay through `wss://getcroc.com/ws` as a road and a meeting point of a podssh pair |
| [T-695](mesh.md) | P3 | M | M10 | feature | done | WebTorrent's trackers as a meeting point of the pairing, after Nostr's |
| [T-696](robustness.md) | P1 | S | none | defect | done | A change of a node's shares that waited behind other changes, each of which ended, was refused after 5 s on Windows |
| [T-697](reverse.md) | P2 | S | M10 | defect | done | `podssh ssh node://NAME` and `--exit NAME` refuse `--relay-host`, `--relay-failover` and `PODSSH_RELAY`, as `podssh proxy node://NAME` does |
| [T-698](serve.md) | P2 | S | M5 | feature | done | `podssh serve` drops each capability of its start, with the relay role's drop in a module that both share |
| [T-699](roads.md) | P2 | M | backlog | chore | done | One end-of-input helper for the forwarder roads, with an invariant test for each |
| [T-700](copy.md) | P3 | S | none | defect | done | `podssh sftp` prints a line before the relay's byte cap stops a transfer |
| [T-701](reverse.md) | P3 | S | M10 | defect | done | The reverse node's journal names the cause when the relay closes a session |
| [T-702](roads.md) | P3 | M | backlog | defect | done | One rule for "this peer is an SSH server", read by the direct road, the doctor probes, the roost and the shared port |
| [T-703](resume.md) | P3 | S | none | defect | done | A `cf://HOST` node that greets with the resumable layer warns about the SSH keepalives that the user set |
| [T-704](relay.md) | P3 | S | M10 | feature | done | `podssh relay serve` has flags for the idle cut, the session time, the byte cap and the connect time |
| [T-705](machine.md) | P3 | S | none | defect | done | `doctor --full` names a QUIC handshake and stream probes that `--quick` does not run, in the help, the manual and the MCP schema |
| [T-706](cli.md) | P3 | M | M5 | feature | done | `podssh doctor --tier`: one verdict of the host's capabilities and what each closes |
| [T-707](roads.md) | P3 | L | backlog | feature | done | A road of the GSRN relay network, by a shared secret |
| [T-708](multi.md) | P1 | M | M10 | feature | done | `each`, `run` and `job` reach a node, a net name, an `iroh:` or a `derp:` destination |
| [T-709](serve.md) | P1 | M | M10 | feature | done | A node as a hardened system service of a named user: `--print-unit`, `--install --system --run-as` |
| [T-710](reverse.md) | P1 | M | M10 | measurement | partial | A node stays reachable for months: pair renewal and legs by key, proven over 90 days and in a beta |
| [T-711](mesh.md) | P1 | M | M10 | feature | blocked | One switch `PODSSH_PUBLIC` over each third-party service, and `status --json` gives the set |
| [T-712](reverse.md) | P2 | M | M10 | feature | done | Liveness that lets a Durable Object relay hibernate: the `hello` offer, a ping each 60 s |
| [T-713](relay.md) | P2 | M | M10 | feature | done | `podssh relay conform --relay-host HOST [--reverse] --json` |
| [T-714](reverse.md) | P2 | M | M10 | feature | done | A node route to a Unix socket, with a first line that names the caller's key and route |
| [T-715](mesh.md) | P2 | M | M10 | feature | done | A node's door from a signed net document at an HTTPS URL, with a TTL and a stale limit |
| [T-716](machine.md) | P2 | S | M10 | feature | done | The public parts of each key of this host as JSON, offline: `podssh status --keys` |
| [T-717](mesh.md) | P2 | M | M10 | feature | done | Probe each road to a list of nodes as JSON: `podssh ping --nodes` |
| [T-718](roads.md) | P2 | M | M10 | feature | partial | Access service-token headers from files on each WebSocket road |
| [T-719](ws.md) | P1 | M | M10 | feature | blocked | `podssh link`: the held link of the node agent |
| [T-720](mesh.md) | P3 | L | M10 | feature | done | `podssh relay serve` serves the iroh relay protocol and DERP on its one 443 listener |
| [T-721](relay.md) | P3 | M | M10 | feature | done | An exit on the reverse road that a Worker calls, with fixed denies and counters |
| [T-722](relay.md) | P3 | M | M10 | feature | blocked | A lease header `X-Relay-Lease` on the forward and reverse roads |
| [T-723](relay.md) | P3 | M | M10 | docs | done | The versioned wire document of the relay and the reverse road, with test vectors |
| [T-724](mesh.md) | P3 | M | M10 | feature | done | `-J node://NAME` and `mcp` destinations that name a node |
| [T-725](mesh.md) | P3 | L | M10 | feature | done | A one-way carrier through an object store (an S3-compatible bucket) |
| [T-726](machine.md) | P3 | M | M10 | feature | done | A local forward as a service, and the measured rate of the relay role |
| [T-727](roads.md) | P3 | M | backlog | feature | blocked | SSH login with a short-lived Access certificate over `cf://` |
| [T-728](repo.md) | P1 | L | M10 | measurement | done | Windows (x86_64, aarch64) and macOS smoke tests of each operator command, and `ProxyCommand` with Windows OpenSSH |
| [T-729](roads.md) | P1 | M | M10 | feature | blocked | The Access TCP client on `cf://`: the login of a user, on Windows, macOS and Linux |
| [T-730](machine.md) | P3 | S | none | feature | done | `llms.txt`, `llms-full.txt` and `--help --json` |
| [T-731](machine.md) | P3 | M | none | feature | done | `podssh mcp` for fleet work: a read-only mode and a command allowlist |
| [T-732](relay.md) | P2 | S | M10 | defect | done | The relay role's byte cap let a fast target carry any amount past it, until the next tick |
| [T-733](mesh.md) | P3 | L | M10 | feature | done | ZeroTier's TCP relay and an ad-hoc network as a last road of a podssh pair |
| [T-734](mesh.md) | P3 | M | M10 | feature | done | Tox's TCP relays on 443 as a last road and a meeting point of a podssh pair |
| [T-735](mesh.md) | P3 | L | M10 | feature | done | Yggdrasil's `wss://` peers on 443 as a last road of a podssh pair |
| [T-736](mesh.md) | P3 | L | M10 | feature | done | HyperDHT as a road by key where UDP passes, after podssh's own |
| [T-737](mesh.md) | P3 | M | M10 | feature | done | Public MQTT brokers on 443 as a meeting point of the pairing, after Nostr's and the trackers' |
| [T-738](mesh.md) | P3 | L | M10 | feature | done | File hosts as the last carrier of the resumable layer: one sealed upload for each piece |
| [T-739](mesh.md) | P3 | M | M10 | feature | done | VMess's AEAD form over a WebSocket and TLS: the third line form of the public proxy nodes |
| [T-740](mesh.md) | P3 | S | M10 | feature | blocked | Bare servers as a hop of the WebSocket roads, tried last |
| [T-741](mesh.md) | P3 | M | M10 | feature | done | smee.io as a last fallback: a link of two channels, a POST for each frame and server-sent events back |
| [T-742](mesh.md) | P3 | M | M10 | feature | done | hostc as a last fallback of the reverse road: the relay role behind a tunnel of `hostc.app` |
| [T-743](mesh.md) | P3 | S | M10 | feature | done | Sandhole's public server as a host of T-565's module: a tunnel of HTTP made by `ssh -R` |
| [T-744](robustness.md) | P2 | S | M10 | defect | done | Two tests failed at random in the gate on 2026-11-10: a stand-in's count of DERP logins, and Python's server of the funnel's test on macOS |
| [T-745](robustness.md) | P1 | S | M10 | defect | done | The gate at the pause was red on four causes that the record did not know: clippy 1.99, an advisory of SQLite, a test's URL, and bore's stand-in on Windows |
| [T-746](robustness.md) | P2 | S | M10 | defect | done | Two tests failed at random in the gate at `6f78a7c7`: a datagram echo of `pipe` on Linux, and OpenTunnel's resume on macOS |
| [T-747](cli.md) | P3 | S | M10 | feature | done | `podssh doctor`: a probe of concurrent handshakes that tells a per-connection limit from a lone failure |
| [T-748](relay.md) | P2 | S | M10 | defect | done | `relay serve`: a cap on the open connections of an address and in all, and a pause after a failed accept |
| [T-749](mesh.md) | P3 | M | M10 | feature | done | `podssh net policy`: `test` against an expectation file, `diff` by behaviour, and both before `set` signs |
| [T-750](mesh.md) | P3 | M | M10 | feature | done | A destination `tag:NAME`: one live member of the tag, the next on a failure, and a line that names it |
| [T-751](machine.md) | P3 | S | M10 | feature | done | `podssh mcp --client-config CLIENT`: the client's configuration for the flags typed, and a test that runs it |
| [T-752](machine.md) | P3 | M | M10 | feature | done | The key exchange's guess, and a channel behind the auth: two round trips more off a cold connect |
| [T-753](robustness.md) | P2 | M | M10 | defect | done | On Windows, an operator over a carrier loses the echo's last bytes at the end of its input |
| [T-754](repo.md) | P3 | S | none | chore | done | Dependabot's updates of 2026-11-12: trufflehog, two actions, four crates of the minor and patch group, Arti's tor-rtcompat and tor-error 0.48, and num-bigint 0.5 |
| [T-755](ws.md) | P3 | L | none | feature | done | A Dev Tunnels forward road: `direct-tcpip` to a port of a Microsoft Dev Tunnels host, through its relay on 443 |
| [T-756](robustness.md) | P2 | S | M10 | defect | done | `reverse_carrier`'s two sessions of 2 MiB were closed as stalled once, in the whole suite |
| [T-757](ws.md) | P3 | M | M10 | feature | done | VLESS's first write coalesced to one write of 3,333 bytes, padded when short |
| [T-758](ws.md) | P3 | M | M10 | feature | done | A replay window for early data: each 0-RTT nonce kept 10 minutes, a repeat refused and the session at 1-RTT |
| [T-759](ws.md) | P3 | S | M10 | feature | done | XHTTP's split behind a proxy that buffers responses, its two-request shape asserted, and `doctor`'s word on stream-one over HTTP/1.1 |
| [T-760](ws.md) | P3 | M | M10 | feature | done | Conformance vectors of Shadowsocks, Trojan and VMess in `pod-testkit`, run the same way for each road |
| [T-761](ws.md) | P3 | S | M10 | feature | done | Trojan's UDP associate: `doctor` states the refusal |
| [T-762](ws.md) | P3 | M | M10 | feature | done | The HTTP/2 road's extended CONNECT behind a proxy that refuses `Upgrade`, its fallback within 1 s |
| [T-763](ws.md) | P3 | L | M10 | feature | done | The HTTP/2 client's shape as a browser's: SETTINGS and their order, header order, PRIORITY and padding, as data |
| [T-764](relay.md) | P3 | M | M10 | feature | done | `relay serve` serves a static cover site for each cover name, and an unknown name gets the site's own 404 |
| [T-765](relay.md) | P3 | L | M10 | feature | done | The delegated handshake, server side: a temporary credential under the name's own chain for an authenticated client |
| [T-766](relay.md) | P3 | M | M10 | feature | done | The delegated handshake, client side: podssh verifies the temporary credential against the same chain and name |
| [T-767](relay.md) | P3 | M | M10 | feature | done | `relay serve --cover` takes the unauthenticated documents off the public listener, and a test lists each public route |
| [T-768](relay.md) | P3 | S | M10 | feature | done | One name for each relay deployment: no wildcard shared across deployments, and a lapsed name fails closed |
| [T-769](robustness.md) | P1 | S | M10 | defect | done | The gate's onion test failed when it ran on a private Tor network younger than about 9 minutes |
| [T-770](robustness.md) | P1 | S | M10 | defect | done | A push of the record cancelled the gate of a push of code, which then was never built |
| [T-771](repo.md) | P3 | M | M10 | chore | done | 38 of the 307 planted defects no longer apply to the tree |
| [T-772](robustness.md) | P3 | M | M10 | defect | done | Two russh session loops over a pipe of 64 KiB stop each other with bytes in flight |
| [T-773](mesh.md) | P2 | M | M10 | defect | done | The file-host road carries small writes in its note, so the end-to-end handshake ends within 30 s |
| [T-774](serve.md) | P2 | S | M5 | defect | done | `podssh serve` checks the user-presence flag of a security key's signature, as sshd does by default |
| [T-775](serve.md) | P2 | M | M5 | feature | done | `podssh serve` gives a pty from a new devpts instance where `/dev/ptmx` is missing and `unshare` is allowed |
| [T-776](serve.md) | P2 | L | M5 | feature | done | `podssh serve` answers a child's tty calls by seccomp user notification where no pty opens |
| [T-777](serve.md) | P3 | M | M5 | feature | done | `podssh serve` answers a child's tty calls by ptrace where user notification is refused |
| [T-778](repo.md) | P2 | S | M5 | chore | done | The box has a profile that refuses `unshare`, `mount` and `ptrace`, as the real sandboxes do |
| [T-779](copy.md) | P2 | S | M5 | defect | done | A copy of 200 MiB through `podssh serve NAME` failed once after 796 s, from a cloud container |
| [T-780](robustness.md) | P1 | M | M6 | defect | done | m6's session with no fault hung past 600 s in the gate |
| [T-781](robustness.md) | P2 | S | M10 | defect | done | A session through a tunnel of HTTP alone made no progress at localhost.run, as each spare link replayed the same bytes |
| [T-782](multi.md) | P3 | M | M10 | feature | done | `each`, `run` and `job` reach an `iroh:` or a `derp:` destination |
| [T-783](robustness.md) | P1 | S | M10 | defect | done | `pipe exec:` beside `udp:node:` lost a program's last answer when a send to it failed after its exit |
| [T-784](robustness.md) | P1 | S | M10 | defect | done | On macOS, `pipe_listen`'s stale socket was still served by a child of another test |
| [T-785](ws.md) | P3 | S | M10 | feature | done | The Dev Tunnels road with a tunnel's access token, or none for an anonymous tunnel |
| [T-786](machine.md) | P2 | M | M10 | measurement | done | An outage and its catch-up, measured beside osewa and OpenSSH |
| [T-787](machine.md) | P3 | S | M10 | defect | done | A QUIC socket whose reads keep failing must not spin a core |
| [T-788](robustness.md) | P1 | S | M10 | defect | done | On macOS, `node_cut`'s strict stand-in sent no 1003 once |
| [T-789](resume.md) | P2 | S | M10 | defect | done | The resumable layer comes back about 12.5 s after a cut of 15 s ends, where TCP alone can in under 1 s |
| [T-790](repo.md) | P1 | M | M10 | chore | done | The help and the manual from `pod-manual`, mechanically free of drift |
| [T-791](repo.md) | P1 | M | M10 | chore | partial | Each release run first in `pod-lab`'s profiles of podssh's host classes |
| [T-792](repo.md) | P1 | S | M10 | chore | done | The state of each GitHub issue written from the record by podcrates' workflow |
| [T-793](repo.md) | P1 | S | M10 | feature | partial | One POSIX installer for podssh, hermetic, idempotent and fast, on podcrates' shared core |
| [T-794](ssh.md) | P1 | S | M10 | defect | done | `cold_connect`'s test of the auth request failed at random on a busy runner |
| [T-795](serve.md) | P1 | S | M10 | defect | done | `podssh serve` as root refused to start in a release build: a thread of ZeroTier's static constructor held its capabilities |
| [T-796](robustness.md) | P1 | S | M10 | defect | done | The gate's OpenSSH and Dropbear interop hung past the job's 45 min, and left no line of where |
| [T-797](robustness.md) | P2 | S | M10 | defect | done | The weekly fuzz run stopped before its first target, two weeks running, on a count of seeds that had moved |
| [T-798](relay.md) | P2 | M | M10 | feature | done | The resumable layer over the HTTP road, where the way refuses the WebSocket upgrade |
| [T-799](ssh.md) | P1 | M | M10 | defect | done | russh 0.65.2 and ssh-key 0.7.0-rc.12 in the place of the copies; tailscale-rs v0.7.1 read and held |
| [T-800](robustness.md) | P1 | S | M10 | defect | done | `node_cut`'s test of podssh's role failed at random: a relay session's id held the digits 1003 |
| [T-801](relay.md) | P2 | S | M10 | defect | done | The relay role drops a node's socket at once after a reset or a failed write, and says why a node does not open |
| [T-802](repo.md) | P2 | S | none | chore | done | Dependabot's updates of 2026-11-17: the minor and patch group, and rsa 0.10 |
| [T-803](relay.md) | P2 | S | M10 | measurement | done | `podssh relay serve` moved 16 MiB at two speeds on the loopback, 75 or 330 MiB/s |
| [T-804](relay.md) | P3 | S | M10 | research | done | The ideas of the dig study for the relay server: a ban, PROXY's ranges, STUN, deadlines, an address check |
| [T-805](repo.md) | P3 | S | M10 | chore | done | podssh's private files written by `pod_core::files::replace_private` |
| [T-806](relay.md) | P3 | S | M10 | feature | done | An upgrade of the relay role with a wrong token counts against its address |
| [T-807](relay.md) | P3 | M | M10 | feature | done | The relay role reads the client's address from PROXY protocol's header of a trusted balancer |
| [T-808](repo.md) | P3 | S | none | chore | done | podssh-ssh's dates without chrono, which RUSTSEC-2026-0543 calls unmaintained |
| [T-809](repo.md) | P2 | M | M10 | chore | partial | What the release gate proves, and the gaps that podnet's QA round found: examples, error paths, a black-box pass |
| [T-810](robustness.md) | P1 | S | M10 | defect | done | `PODSSH_OFFLINE` does not stop `podssh update --check` |
| [T-811](robustness.md) | P1 | M | M10 | defect | done | `podssh each` on the layer's road: concurrent sessions of one process fail but one |
| [T-812](robustness.md) | P2 | S | M10 | defect | done | With `PODSSH_RELAY_LAYER` unset, a named relay's offer is never read, so `proxy` never half-closes on a first run |
| [T-813](robustness.md) | P2 | S | M10 | defect | done | `health --preflight` says `direct` of a session that went through the relay |
| [T-814](robustness.md) | P2 | S | M10 | defect | done | The hint of an idle cut names 180 s where the relay published another limit |
| [T-815](robustness.md) | P2 | S | M10 | defect | done | `config import ansible` takes a port that is no number and writes it |
| [T-816](robustness.md) | P3 | S | M10 | defect | done | `relay serve` does not write the lines that the manual promises: a client's Close, and a refusal's cause |
| [T-817](robustness.md) | P3 | M | M10 | defect | done | More causes said twice, beside COORD-112 |
| [T-818](robustness.md) | P3 | M | M10 | defect | done | The black-box pass's small findings: the manual and the messages |
| [T-819](robustness.md) | P2 | S | M10 | defect | done | podvm's lessons checked in podssh: temp files named by a pid, hostile input at the edges |
| [T-820](repo.md) | P2 | M | M10 | chore | partial | podssh's copies of shared code, as podcrates named them (COORD-131) |
| [T-821](robustness.md) | P2 | M | M10 | defect | done | A target that a proxy took and kept silent: the end's line says so |
| [T-822](robustness.md) | P2 | S | M10 | defect | done | `cp`, `scp` and `sftp` write `relay: null` in `--result-file` for a copy that the relay carried |
| [T-823](robustness.md) | P2 | S | M10 | defect | done | `transferred.up` of a resumed copy counts the whole file |
| [T-824](robustness.md) | P2 | S | M10 | defect | done | A refused target says a second, wrong line in `each`, `scp`, `sftp` and `health` |
| [T-825](robustness.md) | P3 | S | M10 | defect | done | Two exit codes that EXIT STATUS does not name: a port in use for `relay serve`, and a route refused |
| [T-826](robustness.md) | P2 | M | M10 | defect | done | At a low `--max-session-mib` the relay's Close is lost as a reset, and the client moves no link first |
| [T-827](robustness.md) | P3 | S | M10 | defect | done | `relay serve --key` in a file that others may read starts with no word |
| [T-828](robustness.md) | P3 | M | M10 | defect | done | The second black-box pass's smaller findings: the documents and the lines |
| [T-829](robustness.md) | P1 | S | M10 | defect | done | A port that a test lets go is taken by a test beside it: the gate's `ping` offline test counted a dial |
| [T-830](robustness.md) | P1 | S | M10 | defect | done | `podssh operator` loses the tail of a session's bytes on Windows: a write to stdout left in its thread |
| [T-831](copy.md) | P3 | M | backlog | research | done | A 7-bit transfer envelope for a session whose pty damages ZMODEM |
| [T-832](multi.md) | P3 | M | backlog | feature | done | `podssh ssh --list-hosts`: one record for each Host alias, and the picker over it |
| [T-833](resume.md) | P3 | M | backlog | feature | done | An attach ticket for a kept shell: who may attach, and replay or reset |
| [T-834](serve.md) | P3 | M | backlog | research | done | A bearer identity in the session's OPEN, bound to the session and its carrier |
| [T-835](mesh.md) | P3 | M | backlog | research | done | A carrier in DNS: whether a poll-driven TXT road is worth its deployment, for a host that reaches a resolver and nothing else |
| [T-836](serve.md) | P3 | M | backlog | research | done | A gateway role: a user name chooses the upstream, and the client's own key proves the second hop |
| [T-837](serve.md) | P3 | M | backlog | feature | done | A live shell shared by name: a read-only name, and one writer at a time |
| [T-838](ssh.md) | P3 | M | backlog | feature | done | An algorithm policy as a pure verdict: the same check on a server's KEXINIT and on a client's, with a named policy file |
| [T-839](ssh.md) | P3 | L | backlog | feature | done | A key sealed to the machine: a TPM 2.0 key that signs only while the measured boot state is the recorded one |
| [T-840](forwarding.md) | P3 | S | backlog | feature | done | A state word for each forward: bound, waiting for the link, up, refused |
| [T-841](serve.md) | P3 | S | backlog | feature | done | `podssh serve` offers one stated set of algorithms, and a table test refuses the rest |
| [T-842](serve.md) | P3 | S | backlog | feature | done | `podssh serve`: a key that a reload removes ends its open sessions when asked |
| [T-843](robustness.md) | P2 | S | M10 | defect | done | A refusal of the relay's policy no longer says the relay's cause |
| [T-844](robustness.md) | P1 | S | M10 | defect | done | `doctor` fails a host when croc's public bridge, a third party's last fallback, does not open |
| [T-845](robustness.md) | P1 | S | M10 | defect | done | Over the HTTP road, `ssh` says `broken pipe` in place of the role's close where it writes before it reads |
| [T-846](robustness.md) | P1 | S | M10 | defect | done | `serve_pressure`: `yes` on a pty ran on 5 s after its channel closed, once, in the gate |
| [T-847](release.md) | P2 | M | M10 | release | partial | Each release of podssh also on ghcr.io, by digest, beside its GitHub assets |
| [T-848](terminal.md) | P3 | S | M10 | defect | done | `podssh serve`'s line discipline draws its prompt `$ ` around the output of an exec'd command |
| [T-849](robustness.md) | P1 | S | M10 | defect | done | `cp::resume`'s test of a copy that another runs: no side file after the lock was freed, once on macOS |
| [T-850](release.md) | P2 | M | M10 | chore | done | `podssh update` on `pod-release` of PodUtils/podcrates; podssh's copy of the update goes |
| [T-851](robustness.md) | P1 | S | M10 | defect | done | `shadowsocks_cli`: the second `ssserver` of a subscription's test lost its free port to another test |
| [T-852](reverse.md) | P3 | S | M10 | measurement | done | An upgrade in place of a node on Windows with a session through a Unix route |
| [T-853](robustness.md) | P1 | S | M10 | defect | done | `serve_shell`: a data file of the test met "Text file busy" at its start, once |
| [T-854](serve.md) | P3 | S | backlog | defect | done | `podssh serve` answers a message that it does not know with `UNIMPLEMENTED` |
| [T-855](serve.md) | P3 | S | backlog | feature | done | `podssh serve NAME` reads its keys again on SIGHUP, as `--stdio` does |
| [T-856](serve.md) | P3 | S | backlog | defect | done | `podssh serve` with an RSA host key signs through the `rsa` crate |
| [T-857](relay.md) | P1 | S | M10 | defect | done | `relay serve --cover` on macOS refuses its control socket's long path, and `cover_credential` waits 30 s on the refusal unread |
| [T-858](robustness.md) | P1 | S | M10 | defect | partial | `attach`: on Windows, the keys typed after `[shell] ready` brought no `~d`, once |
| [T-859](robustness.md) | P1 | S | M10 | defect | done | A ZMODEM send stalled after its question and ignored its 40 s limit, Ctrl-C and CAN |
| [T-860](serve.md) | P3 | S | backlog | feature | done | `podssh serve --share`: the owner deletes or rotates a name from the session |
| [T-861](serve.md) | P3 | M | backlog | feature | done | `podssh serve --share` for a shell on serve's own tty (`--pty line`, `notify`) |
| [T-862](serve.md) | P3 | S | backlog | measurement | done | A measure of `serve --share`'s writer lease with two people typing |
| [T-863](ssh.md) | P1 | M | M10 | defect | done | russh 0.65.4 read: carried in the place of the copy, for six advisories on podssh's paths |
| [T-864](cli.md) | P2 | S | M10 | defect | done | The host picker's several hosts: the manual promises a command that no form can give |
| [T-865](cli.md) | P2 | S | M10 | defect | done | `podssh ping` to a destination that refuses its connection exits 69 with a dangling line, where the table says 255 |
| [T-866](cli.md) | P2 | S | M10 | defect | done | `--result-file` with `-N` at Ctrl-C: no file, or `failed` where the manual says interrupted |
| [T-867](cli.md) | P3 | S | M10 | defect | done | `--list-hosts`: an `-F` file that others may change is not refused, and one bad line stops the whole list |
| [T-868](cli.md) | P3 | M | M10 | defect | done | Words of the black-box pass: lines that are not true or not clear, and gaps in the manual |
| [T-869](serve.md) | P3 | S | M10 | defect | done | `podssh serve`'s lines at a client's normal end, a host key file of text, `serve NAME`'s warning, and the policy's line |
| [T-875](mesh.md) | P3 | S | backlog | measurement | done | `podssh doctor` asks a resolver whether a TXT query for the user's own zone gets through |
| [T-876](mesh.md) | P3 | S | backlog | chore | partial | Four findings on pod-link's DNS carrier, written to podcrates |
| [T-877](mesh.md) | P3 | M | backlog | feature | done | The DNS road: `--carrier dns:FILE` over pod-link, and the node that answers it |
| [T-895](resume.md) | P3 | S | backlog | feature | done | `podssh ssh --attach` gives the offset that it has after a lost link |
| [T-896](resume.md) | P3 | M | backlog | feature | done | Local echo from end to end, for kept and shared shells, and on the Windows console |
| [T-897](robustness.md) | P1 | S | M10 | defect | done | The gate at `25ac08f`: the kept shells built for Windows without `pod-term`, and macOS's bash read `!_END` |
| [T-898](roads.md) | P3 | M | M10 | measurement | done | The live runs of the HTTP road and the HTTP/2 road: a real proxy's path, and Apache's `H2WebSockets` |
| [T-899](ws.md) | P3 | S | M10 | measurement | blocked | The live run of the Dev Tunnels road through a tester's tunnel |
| [T-900](mesh.md) | P3 | S | backlog | feature | done | The DNS road over DNS over HTTPS, through `HTTPS_PROXY` |
| [T-901](resume.md) | P3 | M | backlog | feature | done | A fresh attach to a shell at a still prompt, and a seat of `--share`, find their screen |
| [T-902](serve.md) | P3 | M | backlog | feature | done | The gateway's routes in the net's signed policy |
| [T-903](serve.md) | P3 | S | backlog | chore | done | The gateway's certificate by `pod-relay`'s `Mint`, once it takes extensions |
| [T-904](robustness.md) | P2 | S | backlog | defect | done | A test that dials a port it freed can reach a server of a test beside it |
| [T-905](robustness.md) | P3 | S | backlog | defect | done | A carrier's stream that ended says "the relay refused the session: HTTP 410" where no relay is |
| [T-906](mesh.md) | P2 | S | backlog | defect | done | A private key pasted as `key-file` of `--carrier dns:FILE` becomes the name of a new key file |
| [T-907](mesh.md) | P2 | S | backlog | defect | done | A `--carrier dns:FILE` that others can change is read, though it lists the node's allowlist |
| [T-908](mesh.md) | P2 | S | backlog | defect | done | A node of the DNS road says that it serves before its listener is bound, and its failed bind is undocumented |
| [T-909](mesh.md) | P3 | S | backlog | defect | done | The bounds of `--carrier dns:FILE`'s numbers: undocumented, an internal id, and a number shown in another form |
| [T-910](mesh.md) | P3 | S | backlog | defect | done | The lines of `--carrier dns:FILE`: words that mislead, no line number, a BOM, a NUL, a trailing comment |
| [T-911](mesh.md) | P3 | S | backlog | defect | done | A setting of the other end in `--carrier dns:FILE` is accepted and ignored |
| [T-912](mesh.md) | P3 | S | backlog | defect | done | The zone of `--carrier dns:FILE` takes one label and a label at `-`, and its refusals use pod-link's words |
| [T-913](pipe.md) | P2 | S | backlog | defect | done | `podssh pipe` with an `exec:` side dies of SIGTERM, SIGINT or SIGHUP and leaves its program running |
| [T-914](pipe.md) | P2 | S | backlog | defect | done | A channel that the server did not open is said by the name of russh's variant (`ConnectFailed`) |
| [T-915](pipe.md) | P3 | S | backlog | defect | done | The manual says `http-listen:` refuses a request that is not HTTP/1.1, and it takes `CONNECT` in HTTP/1.0 |
| [T-916](pipe.md) | P3 | S | backlog | defect | done | `podssh pipe --help` names no A and B, and its arguments list three kinds of address |
| [T-917](pipe.md) | P3 | S | backlog | defect | done | Lines of `podssh pipe` that garble an empty `node:`, drop `udp:` and a quote's name, and a manual's range of BAUD that the parser refuses |
| [T-919](copy.md) | P3 | S | backlog | defect | done | `podssh tx`: the manual names the rule of each end for a name that exists, and its usage shows one argument |
| [T-920](copy.md) | P3 | S | backlog | defect | done | `podssh tx`: the lines that a transfer the near end never took leaves on the screen are documented |
| [T-921](copy.md) | P3 | S | backlog | defect | done | `podssh tx receive` into a directory that takes no file says that a file could not be created in it |
| [T-922](copy.md) | P3 | S | backlog | defect | done | `podssh help` is a documented word, as `podssh help COMMAND` is |
| [T-923](robustness.md) | P2 | S | none | defect | done | Six waits of a session's write with no read of its channel beside it, the shape of T-780's hang |
| [T-924](copy.md) | P1 | S | backlog | defect | done | `cp -r --dry-run` and `mv -r --dry-run` with a source that is one file change nothing |
| [T-925](copy.md) | P2 | S | backlog | defect | done | `mv -r DIR host:x --result-file R` names what it removed in `removed` |
| [T-926](copy.md) | P2 | S | backlog | defect | done | `scp -r` copies a directory reached twice, and a loop is only a directory that is its own ancestor |
| [T-927](copy.md) | P2 | S | backlog | defect | done | `podssh edit` names the server's partial copy only when the server made one |
| [T-928](copy.md) | P2 | S | backlog | defect | done | `--result-file` in a missing directory is refused first, and the record is a new private file |
| [T-929](copy.md) | P2 | S | backlog | defect | done | The lines of the file commands give the system's words without `(os error N)`, and a side file has a stable form |
| [T-930](copy.md) | P2 | S | backlog | defect | done | A copy that failed before its first byte leaves no `.resume` record and no lock file |
| [T-931](copy.md) | P2 | S | backlog | defect | done | The line of `--timeout` names the partial copy that stays, and a bound under a second in ms |
| [T-932](copy.md) | P2 | S | backlog | defect | done | `cp --inplace FILE host:DIR` copies into DIR, and the manual says what `--inplace` refuses |
| [T-933](copy.md) | P3 | S | backlog | defect | done | `mv -r` renames a directory within one server, and a rename says renamed |
| [T-934](copy.md) | P3 | S | backlog | defect | done | A dry run plans only what would change, with one key for each meaning |
| [T-935](copy.md) | P3 | S | backlog | defect | done | A destination that cannot take several sources, or a tree, is said once with its true reason |
| [T-936](copy.md) | P3 | S | backlog | defect | done | `cp -r` to a server with no SFTP, and `sftp df` with no `statvfs@openssh.com`, exit 69 |
| [T-937](copy.md) | P3 | S | backlog | defect | done | `sftp put` expands a local pattern, `DIR/.` copies what DIR holds, and the small words of the pass |
| [T-938](reverse.md) | P2 | S | backlog | defect | done | An allowlist and a relay's key list refuse the line that `podssh keygen -y` prints, and `--grant-to` takes a private key file |
| [T-939](reverse.md) | P2 | S | backlog | defect | done | A refused new pair is said as a stopped one, and a spent token of `--once` as an expired pair |
| [T-940](reverse.md) | P2 | S | backlog | defect | done | `podssh proxy` exits 69 when the relay refuses to mint for its key, though a refusal of the relay is 77 |
| [T-941](reverse.md) | P2 | S | backlog | defect | done | A node of a net with no `--allow` says that each operator with the pair's connect token may come in |
| [T-942](serve.md) | P2 | S | backlog | defect | done | A bearer that the node refuses is said to the operator as a grant, and its session as one "by a grant" |
| [T-943](reverse.md) | P3 | S | backlog | defect | done | `relay serve`: a malformed `--listen` exits 69, a missing `--derp-keys` file 64, and a key that others read only warns |
| [T-944](reverse.md) | P3 | S | backlog | defect | done | A refused certificate is said in rustls's `Debug` names ("Other(OtherError(CaUsedAsEndEntity))") |
| [T-945](reverse.md) | P3 | S | backlog | defect | done | A key whose allowlist line names `routes=` also reaches the node's TARGET with no route |
| [T-946](mesh.md) | P3 | S | backlog | defect | done | EXIT STATUS omits the codes of `podssh net` (65, 66) and of `ping --nodes` (1) |
| [T-947](mesh.md) | P3 | S | backlog | defect | done | The help and the manual of `podssh net` omit `policy test` and `policy diff` |
| [T-948](reverse.md) | P3 | S | backlog | defect | done | `ping --nodes` says a road "said nothing within 30 s" that failed after 24.7 ms |
| [T-949](reverse.md) | P3 | S | backlog | defect | done | Lines that garble: "the label the pair name is empty", "--sshd goes not with --cover", and ping's ".;" |
| [T-950](reverse.md) | P3 | S | backlog | defect | done | The manual says croc's bridge and smee.io's server are none in this release, and a default node dials both |
| [T-951](reverse.md) | P3 | S | backlog | defect | done | `relay serve --idle` reads as the end of a session, and it ends a link that the resumable layer resumes |
| [T-952](robustness.md) | P3 | M | none | defect | done | `(os error N)` leaves each user line, not only the file commands' |
| [T-953](ssh.md) | P2 | S | backlog | defect | done | A value in double quotes keeps its quotes for most keywords of `-o` and of ssh_config |
| [T-954](ssh.md) | P2 | S | backlog | defect | done | `-G` prints no line for X11, the fork, `TCPKeepAlive` or `RekeyLimit` |
| [T-955](ssh.md) | P2 | S | backlog | defect | done | `--direct` with `-4` or `-6` is refused "not supported yet", though the fallback honours the family |
| [T-956](ssh.md) | P2 | S | backlog | defect | done | `-N` or `SessionType none` with a command drops the command and waits |
| [T-957](ssh.md) | P3 | S | backlog | defect | done | `-v` says that a quiet session's wait is held, after 20 s with nothing to read |
| [T-958](ssh.md) | P3 | S | backlog | defect | done | A skipped encrypted key, and a failed SSH_ASKPASS, are said with the wrong reason or none |
| [T-959](ssh.md) | P3 | S | backlog | defect | done | A key file that is a directory or not text, and a failed negotiation, are said in the runtime's words |
| [T-960](ssh.md) | P3 | S | backlog | defect | done | A refusal of a file's value names `-o` with 64; `HostName` quotes the option text; a bad `Host` or `Include` line passes |
| [T-961](ssh.md) | P3 | S | backlog | defect | done | `podssh ssh --result-file` in a missing directory runs, then says the file could not be written |
| [T-962](ssh.md) | P3 | S | backlog | defect | done | A stale socket of `-L PATH` is replaced, though StreamLocalBindUnlink is said to have no effect |
| [T-963](ssh.md) | P1 | S | backlog | defect | done | A key added with its certificate breaks each listing of podssh's agent |
| [T-964](ssh.md) | P2 | S | backlog | defect | done | A locked agent lists no key and says that all keys were removed |
| [T-965](cli.md) | P2 | S | backlog | defect | done | A write of the output that fails is passed over with exit 0 |
| [T-966](cli.md) | P2 | S | backlog | defect | done | A key, a certificate or a signature file is read with no bound |
| [T-967](cli.md) | P2 | S | backlog | defect | done | `update --version` of a release before the move fails with the hint of Sigstore's roots |
| [T-968](cli.md) | P3 | S | backlog | defect | done | `update` takes a stray word |
| [T-969](ssh.md) | P3 | S | backlog | defect | done | `podssh agent`'s exit codes, its refusal of RSA, and an empty `--socket` |
| [T-970](cli.md) | P3 | S | backlog | defect | done | `keygen`'s files: an empty `-f`, a lone `FILE.pub` replaced, and `.pub` under a umask |
| [T-971](cli.md) | P3 | S | backlog | defect | done | `keygen`'s lines: `-U` with no agent, `-p`'s hint, and `-q` with `-R` and `-H` |
| [T-972](cli.md) | P3 | S | backlog | defect | done | `doctor`'s flags: `--tier` passes others over, `--h2-shape` names the variable, a bad `--hop` runs |
| [T-973](cli.md) | P3 | S | backlog | defect | done | `config import`'s formats: the help names one, and MobaXterm's reader takes any file |
| [T-974](cli.md) | P3 | S | backlog | defect | done | A library's words in a line of `keygen`, `agent` and `status` |
| [T-975](cli.md) | P3 | S | backlog | defect | done | A pager that fails leaves `podssh man` with no output and exit 0 |
| [T-976](multi.md) | P2 | S | backlog | defect | done | `podssh each -p PORT` takes the place of a port that the host names |
| [T-977](multi.md) | P2 | S | backlog | defect | done | `each` and `run` do their work, then cannot write `--result-file`, and exit 0 |
| [T-978](multi.md) | P2 | S | backlog | defect | done | `job stop` says "it did not run" of a job that ran to its end |
| [T-979](cli.md) | P2 | S | backlog | defect | done | `ssh -f`: a command's first output reaches the caller's stdout, not the log |
| [T-980](cli.md) | P3 | S | backlog | defect | done | `podssh mcp` gives no answer to a message with an id and no method |
| [T-981](multi.md) | P3 | S | backlog | defect | done | Lines of `each`, `run`, `session`, `containers`, `play` and `mcp` that are not one true line |
| [T-982](multi.md) | P3 | S | backlog | defect | done | `each --json`: a host that did not start has no streams in its record |
| [T-983](multi.md) | P3 | S | backlog | defect | done | `run --dry-run` with stdout closed exits 0, and the plan is lost |
| [T-984](cli.md) | P3 | S | backlog | defect | done | `podssh play` takes a time below 0, and says nothing of a time that goes back |
| [T-985](cli.md) | P3 | S | backlog | defect | done | `mcp --client-config` does not keep the flags in the order typed |
| [T-986](multi.md) | P3 | S | backlog | defect | done | `job fetch` of a lost job exits 0 and says nothing |
| [T-987](cli.md) | P3 | S | backlog | defect | done | `node --print-unit` exits 73 when its stdout write fails, where an output that cannot be written is 74 |
| [T-988](cli.md) | P3 | S | backlog | defect | done | A bad word of `--early-data` is said with the variable's name |
| [T-989](robustness.md) | P3 | M | none | defect | done | `(os error N)` leaves each user line of `podssh-ssh`, as T-952 did for `podssh-cli` |
| [T-990](serve.md) | P3 | S | backlog | defect | done | `serve`'s file flags say a missing file each in its own words, and `--audit-log` names a lock file |
| [T-991](serve.md) | P3 | S | backlog | defect | done | A forward that `serve` cannot dial reaches the client with "(os error N)" |
| [T-992](serve.md) | P3 | S | backlog | defect | done | `serve --listen localhost:PORT` listens though the manual says no name is resolved, and a bad host is called a bad port |
| [T-993](serve.md) | P3 | S | backlog | defect | done | A command or shell that `serve` refuses reaches OpenSSH's client with no reason |
| [T-994](serve.md) | P3 | S | backlog | defect | done | A key that no line lists is said nowhere but the audit log |
| [T-995](copy.md) | P3 | S | backlog | defect | done | `sftp`'s `rm` and `rename` of a missing path exit 73, where a missing path is 66 |
| [T-996](copy.md) | P3 | S | backlog | defect | done | A write that fails on the server names no file, and a full disk is said as "Failure" |
| [T-997](copy.md) | P3 | S | backlog | defect | done | A batch file of `sftp -b` that is not text is 66 with the library's words |
| [T-998](copy.md) | P3 | S | backlog | defect | done | `edit --no-terminal` with no editor variable runs `vi` with no terminal |
| [T-999](irc.md) | P3 | S | backlog | defect | done | A file that `--accept-dir` declines reaches the sender with no reason |
| [T-1000](irc.md) | P3 | S | backlog | defect | done | `chat --accept-dir` of a path that does not exist says "not a directory" |
| [T-1001](irc.md) | P3 | S | backlog | defect | done | A refused certificate of `chat --irc`, `ping` and `doctor` is said in rustls's Debug words |
| [T-1002](multi.md) | P2 | S | backlog | defect | done | `health` with a refused login names the destination twice |
| [T-1003](multi.md) | P3 | S | backlog | defect | done | `containers --exec NAME` that no list has says the tools as if they were the reason |
| [T-1004](multi.md) | P3 | S | backlog | defect | done | `containers` checks the environment before the destination, and a road not built is 64 there |
| [T-1005](cli.md) | P3 | S | backlog | defect | done | `config import mremoteng` of a file that is not XML says the parser's words |
| [T-1006](cli.md) | P3 | S | backlog | defect | done | A record of `detached` that cannot be read is listed as ended, and its status says it is not known |
| [T-1007](cli.md) | P3 | S | backlog | defect | done | `detached status` and `list` do not say how an ended run ended |
| [T-1008](cli.md) | P2 | S | backlog | defect | done | An empty `PODSSH_RELAY` is read as unset, and the target goes to the default relays |
| [T-1009](cli.md) | P2 | S | backlog | defect | done | A relay that issues no tokens exits 69 for `proxy`, and a mint that a hop reset ends in `(os error 104)` |
| [T-1010](cli.md) | P3 | S | backlog | defect | done | Lines of `proxy` and of `relay serve` that start with `podssh:` or `podssh relay:` |
| [T-1011](cli.md) | P3 | S | backlog | defect | done | `proxy --ca-file` of a file that is not there names its path twice, after a dial |
| [T-1012](cli.md) | P3 | S | backlog | defect | done | The manual gives 78 to each proxy URL but http://, and reads as if `--timeout` past a day were cut to a day |
| [T-1013](cli.md) | P3 | S | backlog | defect | done | `proxy node://NAME` and `proxy --exit NAME` drop `PODSSH_RELAY` with no word, where the manual says they refuse it |
| [T-1014](relay.md) | P2 | S | backlog | defect | done | `relay serve` starts with a `--pairs` file that it cannot write, names no file of a missing certificate, and refuses offline in a client's words |
| [T-1015](relay.md) | P3 | S | backlog | defect | done | `relay serve` says a name that does not resolve in the words of the resolver's library |
| [T-1016](relay.md) | P3 | M | backlog | defect | done | The event lines of `relay serve` name no client, no target and no time |
| [T-1017](relay.md) | P3 | S | backlog | defect | done | `relay rank --forget` says it forgot a rank that was not kept, and `--cached` shows a file with no rank as one of 0 hosts |
| [T-1018](pipe.md) | P2 | S | backlog | defect | done | `pipe - relay:HOST:PORT` never ends when its target waits for the end of its input |
| [T-1019](pipe.md) | P3 | S | backlog | defect | done | `pipe - fd:N` of a closed number ends in `(os error 9)`, and `tx send a b` gives the parser's generic lines |
| [T-1020](cli.md) | P3 | S | backlog | defect | done | `funnel` says a bad TARGET in the words of `pipe`'s kinds, and `funnel` and `update` refuse offline before their usage's faults |
| [T-1021](reverse.md) | P2 | S | backlog | defect | done | A node of a pair at the user's own relay also waits at the public last fallbacks, unasked |
| [T-1022](reverse.md) | P3 | S | backlog | defect | done | `operator --grant` of a missing file and `operator` with the relay down end with Rust's (os error N) |
| [T-1023](reverse.md) | P2 | S | backlog | defect | done | `operator --no-e2e` to a node that runs the channel writes the channel's preamble to stdout and exits 0 |
| [T-1024](cli.md) | P3 | S | backlog | defect | done | `node --print-unit` prints a unit for a pair that is not stored, and for a node with no TARGET |
| [T-1025](reverse.md) | P3 | S | backlog | defect | done | A node's allowlist read again for a session says nothing of its new lines that are not keys |
| [T-1026](reverse.md) | P3 | S | backlog | defect | done | A second node of a pair that one serves can end "stopped", exit 0, after its 30 s of 409 |
| [T-1027](reverse.md) | P3 | S | backlog | defect | done | EXIT STATUS does not say that `ssh node://NAME` of no stored pair is 255, where `operator` and `proxy` give 78 |
| [T-1028](reverse.md) | P3 | S | backlog | defect | done | `ping --nodes` names a node twice in the line of its refusal |
| [T-1029](reverse.md) | P3 | S | backlog | defect | done | A bad `--timeout` of `ping --nodes`, `ssh`, `job` and `session` is said on two lines |
| [T-1030](cli.md) | P3 | S | backlog | defect | done | `doctor` says "TLS with the relay failed" for its handshake with github.com and with a hop |
| [T-1031](cli.md) | P3 | S | backlog | defect | done | `status` does not say how it reads a destination of two @, and its `open_files.refused` ends with (os error N) |
| [T-1032](cli.md) | P3 | S | backlog | defect | done | The refusal of PODSSH_OFFLINE has three wordings across the commands |
| [T-1033](cli.md) | P3 | S | backlog | defect | done | `doctor --json` gives an empty `diagnosis` beside a failed check, and the manual does not say why |
| [T-1034](repo.md) | P3 | M | M10 | defect | done | 40 of the 326 planted defects no longer apply to the tree |
| [T-1035](relay.md) | P3 | S | M10 | defect | done | The relay role's HTTP road and reverse road lines name their client and target, as T-1016 did for the others |
| [T-1036](repo.md) | P1 | S | M10 | defect | done | The gate's step ssh passed its job's limit of 45 min at `2a37826` |
| [T-1037](robustness.md) | P1 | S | M10 | defect | done | On Windows, access_relay's echo ended with a reset, which the operator reads as a cut (69) |
| [T-1038](copy.md) | P1 | M | backlog | defect | done | `cp HOST:FILE /dev/null` as root renames a plain file over the device |
| [T-1039](copy.md) | P3 | S | backlog | defect | done | `cp FILE HOST:/proc/NAME` says "no such directory: /proc/", which is there |
| [T-1040](cli.md) | P2 | S | backlog | defect | done | `keygen -f /missing/dir/k` makes the missing directories, where `ssh-keygen` fails |
| [T-1041](copy.md) | P3 | S | backlog | defect | done | `edit` passes over a `PODSSH_CACHE_DIR` that refuses its copy with no word |
| [T-1042](cli.md) | P3 | S | backlog | defect | done | `podssh play DIRECTORY` says "not an asciicast v2 recording" |
| [T-1043](serve.md) | P3 | S | backlog | defect | done | `serve NAME` with no pair stored makes a host key, then refuses |
| [T-1044](ssh.md) | P3 | S | backlog | defect | done | `ssh -i KEY.pub` warns of the mode of a public key, then says "Could not read key" |
| [T-1046](cli.md) | P2 | S | backlog | defect | done | A write of the output that fails exits 0 for the commands that T-965 did not route |
| [T-1047](ssh.md) | P3 | S | backlog | defect | done | `ssh HOST yes > /dev/full` says that stdout was closed, and exits 255 |
| [T-1048](ssh.md) | P3 | S | backlog | defect | done | `ssh`'s file flags fail with three codes for one missing directory, and `run --from` of none is 64 |
| [T-1049](roads.md) | P3 | S | backlog | defect | done | The line of no forwarder says "(os error 111)" once for each forwarder |
| [T-1050](relay.md) | P3 | S | backlog | defect | done | `relay serve` says no line for a refusal of a port, a token or a halted pair |
| [T-1051](copy.md) | P3 | S | backlog | defect | done | `sftp -b` refuses `symlink`, `chown`, `lls` and the rest with 64, where EXIT STATUS gives 70 |
| [T-1052](config.md) | P3 | S | backlog | defect | done | `config import ansible` of bytes that are no UTF-8 is 66, where each other "not UTF-8" is 65 |
| [T-1053](cli.md) | P3 | S | backlog | defect | done | `--pair-file` names its file twice, and `net add` says "0 words given" for what it needs |
| [T-1054](ws.md) | P3 | S | backlog | defect | done | A name that does not resolve is said with the TLS library's words of each DNS over HTTPS resolver |
| [T-1055](cli.md) | P3 | S | backlog | defect | done | `status` with `PODSSH_RELAY` set and empty exits 0, where each other verb refuses it with 78 |
| [T-1056](resume.md) | P1 | S | backlog | defect | done | Nine lines of a flood neither in the scrollback nor said skipped, on macOS |
| [T-1057](cli.md) | P2 | S | backlog | defect | done | `podssh play --speed 1e-320` panics, where a wait cannot be a Duration |
| [T-1058](cli.md) | P2 | S | backlog | defect | done | `podssh play` of an event at 1e300 seconds panics, where 1e400 is a bad line |
| [T-1059](multi.md) | P3 | S | backlog | defect | done | `run --dry-run` into `head -c0` exits 74 "Broken pipe", where a reader that went away is no failure |
| [T-1060](config.md) | P3 | S | backlog | defect | done | `config import ansible` of a YAML or JSON inventory prints blocks of nonsense, where the manual refuses it |
| [T-1061](multi.md) | P3 | S | backlog | defect | done | `each --output-dir ''` writes the hosts' files into the working directory |
| [T-1062](cli.md) | P3 | S | backlog | docs | done | `mcp --allow-command` limits `ssh_exec` alone, and the manual's risk does not say that `job_start` runs any command |
| [T-1063](cli.md) | P3 | S | backlog | docs | done | The manual of `podssh status` does not name its `settings` field |
| [T-1064](config.md) | P3 | S | backlog | defect | done | `config import remmina DIR` refuses the whole directory when a non-profile file is present |
| [T-1065](multi.md) | P3 | S | backlog | defect | done | `job fetch` into a DIR that cannot be made here exits 255, as a host out of reach |
| [T-1066](multi.md) | P3 | S | backlog | defect | done | `session start --socket` in a directory that is not there says `unix-listen:` and the hint of `-tt`, with 69 |
| [T-1067](multi.md) | P3 | S | backlog | docs | done | `session send`, `capture` and `stop` exit 75 at no answer, which EXIT STATUS gives only to `start` and `wait` |
| [T-1068](multi.md) | P3 | S | backlog | docs | done | The manual says that a session's podssh holds `NAME.sock.lock` for its life, and not that the file stays |
| [T-1069](multi.md) | P3 | S | backlog | defect | done | `-q` is not honoured by `session stop`, `send`, `capture` and `wait` errors |
| [T-1070](multi.md) | P3 | S | backlog | defect | done | `job log --follow` of a lost tmux job says "neither its runner nor its status is there" |
| [T-1071](multi.md) | P3 | S | backlog | docs | done | `session --help` and `--detach-name` help omit "not first a -" that the validators enforce |
| [T-1072](serve.md) | P3 | S | backlog | docs | done | `podssh man serve` says 200 ms for the `--share` writer lease against `LEASE_IDLE`'s 400 ms |
| [T-1073](cli.md) | P1 | S | none | defect | done | The gate is red: the manual's check of variables reads `AF_NETLINK` as one |
| [T-1074](serve.md) | P2 | L | M5 | feature | done | `podssh serve`: privilege separation, so a session's shell runs without NoNewPrivs while the network worker keeps it |
| [T-1075](serve.md) | P2 | L | M5 | feature | done | `serve NAME`: the flags of `podssh node`, and two roads at once |
| [T-1076](serve.md) | P2 | L | M5 | feature | partial | `serve NAME` as a service: `--install`, `--detach --restart`, a reaper as PID 1, and a reload |
| [T-1077](serve.md) | P2 | M | M5 | feature | done | `podssh verify-access`: an end-to-end check of each configured road |
| [T-1078](serve.md) | P2 | L | M5 | feature | done | SSH certificates: user CAs and host certificates in `podssh serve`, and `@cert-authority` at the client |
| [T-1079](mesh.md) | P2 | M | M10 | feature | done | `podssh net mint-token`: a join with no person at both ends |
| [T-1080](relay.md) | P2 | M | M10 | feature | blocked | `podssh relay lease --scope bootstrap-pair` and the renewal of a pair at the relay role |
| [T-1081](config.md) | P2 | S | M10 | feature | done | A secret file is refused when others can read it or it is a link |
| [T-1082](multi.md) | P2 | L | backlog | feature | done | `podssh mux`: one warm session for each host, held by a daemon, on Windows too |
| [T-1083](serve.md) | P2 | L | M5 | feature | done | `podssh serve`: a channel window that grows with the path, and a pipelined SFTP server |
| [T-1084](relay.md) | P2 | M | M10 | feature | done | A client takes a relay role's session budget above 64 MiB, and the role's road window grows to 16 MiB |
| [T-1085](ssh.md) | P3 | M | backlog | feature | done | `vsock://` and `podvm://` as targets of a jump |
| [T-1086](release.md) | P3 | M | backlog | feature | done | A slim build profile for small bootstrap hosts |
| [T-1087](serve.md) | P2 | M | backlog | feature | done | `podssh serve --gateway approve:URL`: logins that an approval service decides |
| [T-1088](robustness.md) | P1 | S | none | defect | done | `deny` is red on two advisories: curve25519-dalek's AVX-512 backend and snow's handshake rollback |
| [T-1089](robustness.md) | P1 | S | M10 | defect | done | The magic-wormhole relays of Least Authority take secp384r1 alone, which pod-tls does not offer |
| [T-1090](robustness.md) | P1 | S | none | defect | done | The gate's `macos` and `windows` read Linux into three tests: a pty's name, a system unit's paths, a way to run at login |
| [T-1091](serve.md) | P1 | M | M5 | defect | done | `podssh serve --gateway`: `ssh -R` is refused after a grant, while `-L` and SFTP pass |
| [T-1092](robustness.md) | P2 | S | M10 | defect | done | The weekly `upstream` workflow is red: a Zig mirror left the community list, and check-jsonschema 0.40.0 |
| [T-1093](mesh.md) | P1 | M | M10 | defect | done | hostc's protocol 6: the hosted server refuses version 5, so podssh's hostc road fails |
| [T-1094](repo.md) | P2 | S | M10 | chore | done | The operator's test machines: podcrates' `test-machine.sh`, pinned and mapped |
| [T-1095](mesh.md) | P3 | M | M10 | feature | done | `podssh node --routes auto`: a node finds the networks that it reaches |
| [T-1096](machine.md) | P3 | M | M10 | measurement | done | DNS and UDP in a stream while a bulk copy runs on the same road: measured, and a lane of their own if slow |
| [T-1097](ws.md) | P2 | S | M10 | feature | done | An `https://` proxy: TLS to the proxy, from podcrates `v0.87.0`'s `pod-proxy` |
| [T-1098](serve.md) | P2 | S | M5 | defect | done | `serve --gateway approve:URL`: a keyless OpenSSH 9.6p1 client is let in without seeing the URL in the test |
| [T-1099](robustness.md) | P1 | S | M10 | defect | done | `deny` is red: pin-project-lite 0.2.18 was yanked |
| [T-1100](ssh.md) | P2 | M | M5 | feature | done | `podssh ssh` offers a user certificate: `CertificateFile`, and `KEY-cert.pub` beside `-i KEY` |
| [T-1101](serve.md) | P3 | M | M5 | feature | done | `serve --revoked-keys`: the binary KRL of `ssh-keygen -k` |
| [T-1102](serve.md) | P3 | M | M5 | feature | done | `serve`'s forwards and its gateway: a window that grows, over a queue bounded in bytes |
| [T-1103](config.md) | P3 | S | M10 | defect | done | `podssh ts --ts-auth-key-file` through the one reader of a secret file |
| [T-1104](ssh.md) | P2 | S | M5 | defect | done | `PubkeyAcceptedAlgorithms` refuses the names of certificates |
| [T-1105](ssh.md) | P3 | S | M5 | feature | done | A certificate of a security key or of a TPM key is offered |
| [T-1106](serve.md) | P1 | S | M5 | defect | done | A detached `serve NAME` ignores SIGHUP: `--detach`'s ready sets it ignored over serve's own handler |
| [T-1107](repo.md) | P2 | S | M10 | defect | done | The black-box pass of 2026-12-03: refuse each input before any side effect |
| [T-1108](repo.md) | P3 | S | M10 | defect | done | The black-box pass of 2026-12-03: each line and exit code true |
| [T-1109](repo.md) | P2 | S | M5 | defect | partial | `podssh ssh -i KEY` once offered the plain key alone, with `KEY-cert.pub` beside it |
| [T-1110](serve.md) | P2 | S | M5 | defect | done | `--run-as nobody` on macOS: "/etc/passwd has no entry of nobody", where the entry's uid is -2 |
| [T-1111](ssh.md) | P3 | S | M5 | defect | done | The words of a refused channel reach a podssh client: serve's own reason in place of its code alone |
| [T-1112](resume.md) | P1 | S | M10 | defect | done | `frames_e2e`'s Ctrl-C under a flood failed at random in a debug build: the terminal model unoptimised |
| [T-1113](mesh.md) | P3 | M | M10 | feature | done | `node://NAME` races a named tunnel of Cloudflare's that the net document names for a member |
| [T-1114](multi.md) | P2 | S | M10 | defect | done | `podssh mux`: a lost connection says nothing, `forward add` listens under `PODSSH_LISTEN=no`, `list` names no host |
| [T-1115](ssh.md) | P2 | S | M10 | defect | done | `-W` to a target that is down is `refused` in the result file, and the refusal lines of `-W` and `-L` differ |
| [T-1116](mesh.md) | P2 | S | M10 | defect | done | `net add` of a member that exists drops its tunnel and tickets; `--tunnel-host` takes names that are no DNS names |
| [T-1117](serve.md) | P3 | S | M5 | defect | done | serve's documents and lines that the outside pass found untrue |
| [T-1118](robustness.md) | P1 | S | M10 | defect | done | interop's `faults.jitter` stalled once in CI: 3,646,435 of 5,000,000 bytes back, then nothing for 300 s |
| [T-1119](ssh.md) | P3 | S | M10 | feature | partial | The node's road on the slow link: a key's echo beside a download, behind podcrates' outbound framing |
| [T-1120](cli.md) | P3 | S | M10 | feature | done | podssh takes the lines of podcrates `v0.88.0`: forwarder and pair-file words, DNS causes as kinds, lower-case node names, and `Class::IoErr` |
| [T-1121](roads.md) | P3 | S | M10 | chore | done | A workflow for T-898's harnesses: the split HTTP road through squid, and the HTTP/2 road through Apache's `H2WebSockets` |
| [T-1122](relay.md) | P3 | S | M10 | feature | done | The relay role's iroh relay at version 3: the challenge bound to the relay's URL |
| [T-1123](mesh.md) | P2 | S | M10 | defect | done | A net member's name takes upper case that no pair label takes, and a bad label says no cause |
| [T-1124](cli.md) | P2 | S | M10 | defect | done | `ping` drops `--iroh-ticket` with no destination, refuses iroh with 64 in a build without it, and five lines that are not true |
| [T-1125](relay.md) | P3 | S | M10 | defect | done | The relay role's words of itself: its certificate's refusal, its own `/llms-full.txt`, its refusal lines, a name in `--listen` |
| [T-1126](robustness.md) | P2 | S | M10 | defect | done | A relay host's failure said twice with "(os error N)", `--direct`'s resolver words, a node's silent retry |
| [T-1127](serve.md) | P3 | S | M10 | defect | done | A refused start of serve says it listens or prints start lines; `net take DIR` is 65; a node with no pair makes `client.key` |
| [T-1128](copy.md) | P1 | M | M10 | defect | done | `host:` as a source, `--dry-run` of one file, a tree between two servers, `mv` onto a file and `-P 0` say what is not true |
| [T-1129](copy.md) | P2 | M | M10 | defect | done | an upload into a missing directory, a far name that is not UTF-8, the order of summary and error, `--exclude-from` of no text and the lock file in the cache |
| [T-1130](robustness.md) | P2 | S | M10 | defect | done | A full stdout exits 0 in cp, scp, mv and each; mux exec never 74; signal and duplicate codes not in EXIT STATUS |
| [T-1131](copy.md) | P2 | S | M10 | defect | done | An interrupted get or put of `sftp` dies by the signal and starts a new part each run; `sftp -b` drops a line's `-` from its echo |
| [T-1132](multi.md) | P2 | S | M10 | defect | done | Starts of one mux at once give 255; `status` reads no Host block; health's flag conflict after its file; three texts |
| [T-1133](relay.md) | P1 | M | M10 | feature | done | The relay role as a deployment's middleware: Worker tokens, several ACME names, DERP's allowlist URL, STUN, QAD, `/health` roads, `/llms.txt`, `--print-unit` |
| [T-1134](ts.md) | P2 | S | M10 | feature | done | `podssh ts` takes several relays, and tries the default relay's middlewares first |
| [T-1135](relay.md) | P2 | M | M10 | feature | blocked | The relay client dials a preferred middleware first, and the iroh road lists the operator's relays with a minted token |
| [T-1136](relay.md) | P1 | S | M10 | defect | done | The relay role takes a forward token in `?token=`, as the contract and the default relay do |
| [T-1137](relay.md) | P1 | S | M10 | defect | done | The relay role's answers as the default relay's live suite reads a middleware: HTTP/2 requests, the path token, the frame cap, the order of checks, `auth` |
| [T-1138](relay.md) | P1 | S | M10 | defect | done | The relay role's sockets send each write at once (`TCP_NODELAY`), as iroh-relay's own server does |
| [T-1139](relay.md) | P1 | S | M10 | defect | done | The relay role's HTTP/2 WebSocket serves undici before 8.12.0 (Node 26.7): an accept in the 200, and a reset where the client keeps its side open |
| [T-1140](relay.md) | P1 | S | M10 | defect | done | The relay role's answers to the default relay's live suite, second list: a bad target by its form, one-segment targets, the mint's 405, the pair's body, a node's close |
| [T-1141](ts.md) | P2 | S | M10 | feature | done | `podssh ts` admits its own node key to the relay before it dials |
| [T-1142](relay.md) | P1 | S | M10 | defect | done | TLS's record layer ran at about 35 MiB/s a core in a release build: the AEADs at `opt-level = "z"` |
| [T-1143](relay.md) | P1 | S | M10 | defect | done | The relay role's answers to the default relay's live suite, third list: a refused upgrade over HTTP/2 for Node 26.7, IPv6 literals and `0x` hosts, the pair's 413, iroh's drop counts |
| [T-1144](repo.md) | P0 | S | M10 | defect | done | The gate after T-1133 to T-1140: the token vectors, the manual's files, a test's temporary files, Windows' paths of a unit, the default relays in a test, and serde_json's advisories |
| [T-1145](relay.md) | P2 | S | M10 | feature | done | The documents of a middleware's names: DERP's at a name of `ts`, iroh's at a name of `iroh`, with the deployment's host of each road |
| [T-1146](ts.md) | P1 | S | M10 | defect | done | A node of `podssh ts` through the relay role never had a home region: the role answered DERP's latency probe in the absolute form 404 |
| [T-1147](ts.md) | P1 | S | M10 | defect | done | DERP's probes closed their connection after one answer, and the fork's measure failed the region at the close |
| [T-1148](ts.md) | P3 | S | M10 | defect | done | Port 80's `/generate_204` closed its connection after one answer, where derper's keeps it |
| [T-1149](ts.md) | P2 | S | M10 | defect | done | `podssh ts -W` ended the whole pipe at the peer's half-close, with stdin still to send |
| [T-1150](ts.md) | P2 | S | M10 | defect | done | `podssh ts -W` carried 0.6 to 0.7 MiB/s over DERP at 60 ms: the netstack's TCP buffers of 64 KiB |
| [T-1151](relay.md) | P1 | S | M10 | defect | done | The relay role's DERP dropped bursts of more than 32 packets, wrote a record a packet, and moved its read buffer a frame at a time |
| [T-1152](resume.md) | P0 | S | M10 | defect | done | A resume of a session that has a configured road stays on that road: the last-resort roads do not carry it |
| [T-1153](resume.md) | P0 | S | M10 | defect | done | A resume attempt must not block the next one: a connect time under the retry interval, and a capped sweep of the fallbacks |
| [T-1154](reverse.md) | P1 | S | M10 | defect | done | A node that meets 409 keeps trying while its pair is valid, and says how long the relay has held the slot |
| [T-1155](reverse.md) | P1 | M | M10 | feature | blocked | A node that presents the pair's node token takes over its own previous socket at the relay |
| [T-1156](multi.md) | P1 | S | M10 | defect | done | `podssh mux start` takes the flags of a node: `--pair-file`, `--client-key`, `--node-key`, `--no-e2e` and `--no-resume` |
| [T-1157](multi.md) | P1 | S | M10 | feature | done | A neutral process title for the child that a detached run leaves, so that a monitor on the process name does not kill it |
| [T-1158](roads.md) | P1 | M | M10 | feature | done | The quick tunnel's relay leg: the edge's HTTP/2 connection inside a WebSocket to the relay, for a host that reaches TCP 80 and 443 alone |
| [T-1159](roads.md) | P1 | S | M10 | defect | done | A quick tunnel's name is printed after an edge registered it; with no edge, the node exits 69 before printing, naming the relay |
| [T-1160](relay.md) | P1 | S | M10 | feature | done | A relay host that does not serve the reverse road is refused early, and said to be one: `relay pair`, `relay status`, `doctor` and the docs |
| [T-1161](ws.md) | P1 | S | M10 | defect | done | A host with no resolver: the first connect takes the pin or the cache at once, and the failure line names `--relay-addr` |
| [T-1162](serve.md) | P1 | M | M10 | feature | done | `podssh up`: one command that makes a host a node of the net, as a service, with no sshd and no tailscaled |
| [T-1163](mesh.md) | P1 | S | M10 | feature | done | A name that the net's document no longer has is refused in one line, and `podssh ssh NAME` needs no config file |
| [T-1164](serve.md) | P1 | S | M10 | measurement | done | The proof of `podssh up` on a fresh Debian host: the service, the reboot and the latency |
| [T-1165](resume.md) | P1 | L | M10 | feature | blocked | Sessions that survive a reboot: a record for each session, restored by `serve` at boot, and `--attach` that replays the missed output |
| [T-1166](resume.md) | P1 | M | M10 | feature | done | One `SSH_AUTH_SOCK` for each session on the host, relayed to the operator's agent, and kept across a reconnect |
| [T-1167](forwarding.md) | P1 | S | M10 | feature | done | A forward that keeps its listener through a loss by default, with one line for each state change |
| [T-1168](forwarding.md) | P1 | M | M10 | feature | done | `podssh forward open`: ask the host which ports its processes listen on, and forward the chosen one |
| [T-1169](forwarding.md) | P1 | M | M10 | feature | done | `podssh open FILE` or `podssh open URL` and a `$BROWSER` shim: a remote link or file opens on the client, and an OAuth callback returns |
| [T-1170](multi.md) | P2 | S | M10 | feature | done | `podssh job events NAME`: JSON lines of a job's states, its child's exit and its forwards |
| [T-1171](multi.md) | P2 | S | M10 | feature | done | A notification hook when a job reports `blocked`, and OSC 7501 emitted only when asked |
| [T-1172](copy.md) | P2 | M | M10 | feature | done | An inbox for each session: a terminal or `podssh cp` puts a file on the host and gets its path |
| [T-1173](ws.md) | P2 | S | M10 | feature | done | The client's defaults for a web app's look: a browser-shaped HTTP/2 and Encrypted Client Hello where the host has a record |
| [T-1174](ws.md) | P2 | M | M10 | feature | blocked | Padding on by default: the e2e record layer uses `pod-shape` |
| [T-1175](serve.md) | P2 | S | M10 | feature | done | A neutral unit name by default, and `doctor` says what a prober sees of the relay |
| [T-1176](relay.md) | P2 | M | M10 | feature | done | Rank the relays by client, relay and target: both legs shown, and a rank kept for each target |
| [T-1177](ws.md) | P2 | S | M10 | docs | done | The Dev Tunnels road: failure lines that name the token form, and a document that says creating a tunnel needs a credential |
| [T-1178](roads.md) | P2 | S | M10 | defect | done | funnel and serve NAME's tunnel name their public URL only once the edge registered the tunnel |
| [T-1179](reverse.md) | P2 | S | M10 | defect | done | A node's registration on a host with no reverse road ends in one line, not a loop |
| [T-1180](mesh.md) | P2 | S | M10 | feature | done | A bare word that is no member of the net and no host says so when its connection fails |
| [T-1181](serve.md) | P2 | S | M10 | feature | done | `podssh up` with no NAME takes the member whose key is this host's node key |
| [T-1182](multi.md) | P2 | S | M10 | defect | done | Two starts of one mux at once on Windows: the second exits 69 where Unix gives 0 |
| [T-1183](ssh.md) | P3 | M | M10 | defect | done | The warning of a direct road after the relays can name the relay where a forwarder carried the session |
| [T-1184](forwarding.md) | P2 | M | M10 | feature | done | A kept forward tries again at once when the host's route changes, not at its next wait |
| [T-1185](forwarding.md) | P2 | S | M10 | chore | done | A session test of `podssh open`: a localhost URL through OpenSSH's sshd, `BROWSER`, and tmux's passthrough |
| [T-1186](multi.md) | P2 | S | M10 | defect | done | The hook's URL of `job events` from a file or a variable, never only in argv |
| [T-1187](repo.md) | P2 | S | M10 | chore | done | Move the pins of zig, cargo-zigbuild and cargo-deny to the versions of static-pkgs |
| [T-1188](serve.md) | P1 | S | M10 | defect | blocked | `podssh ssh NAME` finds no road to a node that `podssh up` started, until the owner adds its DERP ticket by hand |
| [T-1189](serve.md) | P2 | S | M10 | defect | done | A key added to `authorized_keys` after serve started is refused with no word of SIGHUP |
| [T-1190](multi.md) | P1 | S | M10 | defect | done | The job tests' harness ends the user's own tmux server when the suite runs inside tmux |
| [T-1191](repo.md) | P1 | M | M10 | defect | done | The whole suite on a fresh Debian 13 host, as root in a user namespace: seven targets fail |
| [T-1192](mesh.md) | P1 | S | M10 | defect | done | The upterm interop has failed in each run since it was added: upterm 0.41's session IDs and its certificate's name |
| [T-1193](reverse.md) | P1 | S | M10 | defect | done | A node in a terminal ends at the end of its 409 window, not a whole backoff after it |
| [T-1194](ssh.md) | P2 | S | M10 | defect | done | A key, certificate or signature file that is a FIFO hangs `keygen` and `agent add` with no line |
| [T-1195](pipe.md) | P2 | S | M10 | defect | done | `podssh proxy`'s last line blames TLS where the cleartext road reached the relay and the target refused |
| [T-1196](release.md) | P2 | S | M10 | defect | done | `podssh update --check` at the newest release checks no signature, and says nothing to do where the newest could not be installed |
| [T-1197](ssh.md) | P3 | S | M10 | defect | done | `podssh agent remove FILE` keeps the certificate that `ssh-add FILE` added beside the key |
| [T-1198](pipe.md) | P3 | S | M10 | defect | done | Ctrl-C and SIGTERM of `podssh proxy` and `podssh funnel`: their codes and lines, as `pipe` documents them |
| [T-1199](cli.md) | P3 | S | M10 | chore | done | The smaller lines and documents of the third outside black-box pass |
| [T-1200](ssh.md) | P3 | S | M10 | defect | done | `podssh agent add FILE` adds the key alone, not the certificate `FILE-cert.pub` beside it |
| [T-1201](relay.md) | P3 | S | M10 | chore | done | A relay failure says each host's own note once: `Failure::lines_unsaid` of podcrates v0.91.0 |
| [T-1202](relay.md) | P3 | S | M10 | feature | done | `--lease-file` and a relay session budget, the settings that pod-relay v0.91.0 offers |
| [T-1203](ws.md) | P3 | S | M10 | chore | done | podssh's copy of the node name's causes goes: pod-core's `NameError` says the same words |
| [T-1204](repo.md) | P2 | S | M10 | defect | done | `hostc interop` failed once at random: the node's tunnel was up, the client's CONNECT to its name got squid's 503 |
| [T-1205](relay.md) | P2 | S | M10 | defect | done | `relay_serve_h2::a_refused_connect_with_a_key_is_reset_and_without_one_says_its_status` fails at random |
| [T-1206](relay.md) | P3 | S | M10 | defect | done | A hostc server that the user names (`PODSSH_HOSTC=URL`) has its tunnel names worded as localhost.run's |
| [T-1207](serve.md) | P1 | S | M10 | defect | done | `podssh up --service` leaves lingering off, so the node stops at the user's last logout and does not start at boot |
| [T-1208](serve.md) | P1 | S | M10 | defect | done | `podssh ssh NAME` to a node that is offline waits on the DERP road with no limit and says nothing |
| [T-1209](ssh.md) | P1 | S | M10 | defect | done | `podssh agent lock` with an empty password says "Agent locked." and locks nothing |
| [T-1210](ssh.md) | P2 | S | M10 | defect | done | `podssh keygen -H -f FIFO` and `keygen -R HOST -f FIFO` hang |
| [T-1211](ssh.md) | P2 | S | M10 | defect | done | `podssh agent add` and `keygen -s` take a private key that others can read, with no word |
| [T-1212](ssh.md) | P3 | S | M10 | defect | done | `podssh keygen -l`, `-y` and `-e` refuse a certificate file |
| [T-1213](ssh.md) | P3 | S | M10 | chore | done | The smaller lines and documents of `agent` and `keygen` from the fifth outside pass |
| [T-1214](ssh.md) | P1 | S | M10 | defect | done | An answer through SSH_ASKPASS that is neither yes nor no asks the question of a host key for ever |
| [T-1215](relay.md) | P2 | S | M10 | defect | done | `relay rank` gives a client leg larger than the time to open, and a target leg of 0 to a far target |
| [T-1216](relay.md) | P2 | S | M10 | defect | done | The order of `relay rank` puts a host 60 ms and 25 % faster behind slower ones |
| [T-1217](relay.md) | P2 | S | M10 | defect | done | A rank in which no host opened takes the place of a good one, and `--cached` says it holds |
| [T-1218](relay.md) | P3 | S | M10 | defect | done | A relay host that lost the race to open is said to have failed, and is tried last |
| [T-1219](relay.md) | P3 | S | M10 | chore | done | The smaller lines of `relay rank`, `doctor` and ECH from the fifth outside pass |
| [T-1220](serve.md) | P2 | S | M10 | defect | done | Which key of the client a net's member is, and whether `authorized_keys` is needed beside it, differ between two runs |
| [T-1221](copy.md) | P2 | S | M10 | defect | done | `podssh mv` of one local file named twice copies it twice and removes it after the first |
| [T-1222](copy.md) | P2 | S | M10 | defect | done | An `sftp` glob `get` that meets a remote name that is not UTF-8 says the file does not exist, and stops the batch |
| [T-1223](copy.md) | P3 | M | M10 | defect | done | `sftp`'s `put` and `get` do not take a new connection when the session breaks, as `cp` does |
| [T-1224](copy.md) | P3 | S | M10 | chore | done | The smaller lines and documents of `cp`, `mv`, `scp` and `edit` from the sixth outside pass |
| [T-1225](multi.md) | P3 | S | M10 | chore | done | The lines and leftovers of `mux`, `job`, `detached` and `session` from the sixth outside pass |
| [T-1226](multi.md) | P2 | S | M10 | defect | done | Three tests of `job_far` fail on the second lead's container: the stop's `rm -rf` of the job's directory fails |
| [T-1227](serve.md) | P2 | S | M5 | feature | done | `podssh serve --privsep auto` by default, as the owner ruled |
| [T-1228](mesh.md) | P1 | M | M10 | feature | done | A member of the net logs in to a node by a rule `ssh` of the net's policy |
| [T-1229](multi.md) | P2 | S | M10 | defect | done | `podssh forward open` to a macOS (BSD) host says that no process listens, where one does |
| [T-1230](multi.md) | P2 | S | M10 | defect | done | `podssh job events` on a macOS host says a job that ended with 3 is lost |
| [T-1231](serve.md) | P1 | S | M5 | defect | done | `podssh serve --pty no` still gives a session a real pty |
| [T-1232](serve.md) | P1 | S | M5 | defect | done | `podssh serve --login-timeout` does not close a client that sent its version line and then nothing |
| [T-1233](serve.md) | P2 | S | M10 | defect | done | `serve NAME` with no pair, and `up` with no node key, say what the manual does not |
| [T-1234](serve.md) | P3 | S | M10 | chore | done | The smaller lines of the seventh outside pass |
| [T-1235](mesh.md) | P1 | S | M10 | defect | done | `net take`, `relay spec --document` and `relay serve --cert` read a file with no bound: `/dev/zero` exhausts memory, a FIFO hangs |
| [T-1236](ssh.md) | P2 | S | M10 | defect | done | `podssh ssh` passes over a `@cert-authority HOST` line on a port other than 22, which OpenSSH honours |
| [T-1237](ssh.md) | P2 | S | M10 | defect | done | `podssh ssh` after wrong passphrases and passwords says "Permission denied ()" and "no key was offered"; `NumberOfPasswordPrompts=0` still asks |
| [T-1238](ssh.md) | P3 | S | M10 | chore | done | The smaller lines of the eighth outside pass |
| [T-1239](mesh.md) | P2 | S | M10 | defect | done | The reads that have a bound but still wait on a FIFO with no writer |
| [T-1240](copy.md) | P1 | S | M10 | defect | done | An SFTP copy waited out its --timeout after its session ended, and a test interrupted a put before any record |
| [T-1241](multi.md) | P3 | S | M10 | chore | blocked | `forward open` parses `/proc/net/tcp` itself, where `pod_hostprobe::net::listen` parses it |
| [T-1242](mesh.md) | P3 | M | M10 | chore | done | `net` reads its document and checks a name with its own code, where `pod_identity::net` and `check_name` do |
| [T-1243](ws.md) | P3 | S | M10 | chore | done | `delegated.rs` keeps the wire forms of a cover's credential, which `pod_cover::wire` holds |
| [T-1244](repo.md) | P3 | S | M10 | chore | done | Two sweeps of a `Keeper`'s sessions, where `pod_session::keep::sweep` is the one task |
| [T-1245](ws.md) | P3 | S | M10 | chore | done | `PIN_HINT` and the hints of a name that did not resolve, which `pod_dns::Unresolved::hints()` gives |
| [T-1246](relay.md) | P2 | S | M10 | chore | done | `proxy`'s end after the cleartext road reads the road's note words, where `Tried` names the road |
| [T-1247](repo.md) | P3 | S | M10 | chore | done | `share`'s `plain` takes the pipe hint off `read_own`'s words, where `read_own_with(.., Hint::None)` gives none |
| [T-1248](ssh.md) | P2 | S | M10 | defect | done | The server's reason for a refused `-R` was kept for the process, not for its connection |
| [T-1249](mesh.md) | P3 | M | M10 | chore | blocked | `net` reads its document with its own code until `pod_identity::net` has the owner's side |
| [T-1250](pipe.md) | P2 | S | M10 | defect | done | `podssh proxy` exits 0 when the relay ends the session abnormally (1011) |
| [T-1251](mesh.md) | P3 | S | M10 | defect | done | A pair, a node and `serve NAME` take names that `net add` refuses, and the words of a refusal differ |
| [T-1252](repo.md) | P3 | S | M10 | chore | done | The smaller lines of the ninth outside pass |
| [T-1253](repo.md) | P3 | S | M10 | defect | done | `-v` names no road for a session in the resumable layer |
| [T-1254](pipe.md) | P2 | S | M10 | defect | blocked | `proxy` in the resumable layer exits 0 after a target's reset, until pod-session says the cause |
| [T-1255](repo.md) | P3 | S | none | chore | done | Dependabot's updates of 2026-12-10: the minor and patch group, windows-sys 0.101, alpine 3.25, the tailscale image, the actions group |
| [T-1256](repo.md) | P3 | S | M10 | defect | blocked | `-v` names HTTP/2, QUIC or HTTP/1.1's upgrade for a link of the resumable layer |
| [T-1257](relay.md) | P2 | S | M10 | defect | blocked | The iroh Worker's 500s and `mw-lax-1`'s old contract, which podcrates' conform run found |
| [T-1258](ws.md) | P2 | S | M10 | defect | done | A proxy's 403 page is said as the relay's policy, its HTML echoed |
| [T-1259](ws.md) | P1 | S | M10 | defect | done | `PODSSH_ECH=strict` lets a plain hello go on the QUIC road |
| [T-1260](ws.md) | P2 | S | M10 | defect | done | A bad `PODSSH_HTTP_ROAD` makes `podssh ssh` try roads and exit 255, where the manual says 78 |
| [T-1261](repo.md) | P3 | S | M10 | chore | done | The smaller lines of the tenth outside pass |
| [T-1262](ws.md) | P2 | S | M10 | defect | done | `PODSSH_ECH=strict` sends a plain hello on the roads of Hysteria, TUIC and the quick tunnel's QUIC |
| [T-1263](serve.md) | P2 | S | M10 | chore | done | The DERP road's first link takes pod-derp's own bound, and `-v` names each server missed |
| [T-1264](serve.md) | P3 | S | M10 | chore | done | The manual's pager leaves the missing program to pod-manual |
| [T-1265](serve.md) | P3 | M | M10 | chore | done | The cover's credential is pod-relay's `cover`, not podssh-ws's own copy |
| [T-1266](serve.md) | P3 | S | M10 | feature | done | The ECH cache is kept across runs by `pod_tls::ech::Store` |
| [T-1267](serve.md) | P3 | S | M10 | chore | done | The DNS road's zone is checked by pod-link, and a TXT answer with other records says their types |
| [T-1268](ssh.md) | P3 | S | M10 | defect | done | The file of the TLS groups is never kept: nothing calls `tls_groups::install` |
| [T-1269](repo.md) | P1 | S | M10 | defect | done | The gate's macos job ran out of its 60 minutes while its tests still moved |
| [T-1270](repo.md) | P1 | S | M10 | defect | done | The Yggdrasil feature did not build after the take of podcrates `v0.93.0` |
| [T-1271](roads.md) | P2 | S | M10 | defect | done | The TUIC interop found no server: upstream removed the pinned pre-release |
| [T-1272](ws.md) | P1 | S | M10 | defect | done | Under `PODSSH_ECH=strict`, `relay rank` and `ping` send a plain hello when a token is cached |
| [T-1273](ws.md) | P1 | S | M10 | defect | done | The ECH store of T-1266 is never used: each run reads the HTTPS record again, and the manual says it does not |
| [T-1274](ws.md) | P2 | S | M10 | defect | done | A proxy's refusal of CONNECT echoes its HTML page, and `relay rank` and `ping` blame the relay for a proxy's page |
| [T-1275](ws.md) | P2 | S | M10 | defect | done | Under strict, a failed read of the HTTPS record is said as the relay's TLS failing |
| [T-1276](reverse.md) | P2 | S | M10 | defect | done | A node on a host with no reverse road says its end twice, in other words than `relay pair`'s |
| [T-1277](mesh.md) | P2 | S | M10 | defect | done | The DNS road's zone and settings are checked by other rules in `doctor` and in the file, with codes the manual does not give |
| [T-1278](serve.md) | P2 | S | M10 | defect | done | `ConnectTimeout` does not bound the DERP road or the DNS carrier; `ssh`'s help names a `--timeout` it does not take |
| [T-1279](mesh.md) | P2 | S | M10 | defect | done | A member that a rule `ssh` refuses is told nothing, and the node logs nothing, when no key is offered |
| [T-1280](serve.md) | P2 | S | M10 | defect | done | `serve` writes the node's key under `./.podssh` of the working directory, though the cache is writable |
| [T-1281](repo.md) | P3 | S | M10 | chore | done | The smaller lines of the eleventh outside pass |
| [T-1282](ws.md) | P3 | S | M10 | defect | done | Under `PODSSH_ECH=strict`, `chat --irc`'s TLS to the IRC server and `doctor`'s cleartext line keep their old ways |
| [T-1283](relay.md) | P1 | S | M10 | defect | done | The relay role's DERP over WebSocket sent messages of up to 64 KiB, which Tailscale's client refuses above 32 KiB |
| [T-1284](ws.md) | P3 | S | M10 | defect | done | The strict lines name `PODSSH_ECH=strict` where the settings file chose strict |
| [T-1285](ws.md) | P1 | S | M10 | defect | open | Under `PODSSH_ECH=strict`, the smee.io road and `doctor`'s TLS reference and Piping Server lines send a plain hello |
| [T-1286](ws.md) | P2 | S | M10 | defect | done | A proxy's page is still echoed where the CONNECT names the target: `--direct`, the direct and forwarder fallbacks |
| [T-1287](ws.md) | P2 | S | M10 | defect | done | A failed run ends on a line that is not its failure: a public node's list, a resume that does not go on, an ECH line with no connection |
| [T-1288](ws.md) | P2 | S | M10 | defect | open | Under ECH auto, each run pays a failed sealed hello again: about 3 s for each relay host where the way ends TLS |
| [T-1289](serve.md) | P2 | S | M10 | defect | open | The DERP road waits 6 s for a stopped node, where the manual says 15 s, and no answer of "not here" comes |
| [T-1290](ws.md) | P3 | S | M10 | chore | open | The smaller lines of the twelfth outside pass on the relay's roads |
| [T-1291](repo.md) | P3 | S | M10 | chore | done | The smaller lines of the twelfth outside pass on files and sessions |
| [T-1292](ssh.md) | P2 | M | M10 | feature | done | A pinned SSH connection over a program named on the command line |
| [T-1293](multi.md) | P1 | S | M10 | defect | done | `mux exec` on Windows hangs when a command reads and writes much at once |
| [T-1294](multi.md) | P1 | S | M10 | defect | done | `mux exec` takes two round trips for each command: session channels are not opened ahead |
| [T-1295](multi.md) | P2 | M | M10 | feature | done | `mux exec` refuses the eleventh command at once: more commands than `MaxSessions` are not served |
| [T-1296](multi.md) | P1 | L | M10 | feature | done | The mux ends with its connection: it does not connect again by itself |
| [T-1297](multi.md) | P1 | L | M10 | feature | done | On Windows only `mux exec` can use a mux: a local SSH endpoint gives it to stock `ssh`, `scp`, `sftp` and `git` |
| [T-1298](multi.md) | P1 | M | M10 | feature | done | `mux forward` has no `-R`: no standing reverse tunnels on the one connection |
| [T-1299](terminal.md) | P2 | M | M10 | feature | open | `--predict` does nothing against a stock sshd, and without `-v` says nothing |
| [T-1300](ssh.md) | P1 | M | M10 | feature | partial | Merge the `exec:` proxy road, and let an ssh_config file use it after consent |
| [T-1301](multi.md) | P1 | L | M10 | feature | done | The mux does not live as long as the user is signed in: no start at sign-in, no hand-over to a new version |
| [T-1302](multi.md) | P2 | M | M10 | feature | done | The state of the mux is not readable by a program: no `--json` for status and tunnels |
| [T-1303](multi.md) | P2 | M | M10 | feature | done | The mux has no second way to a machine when the first one fails |
| [T-1304](multi.md) | P2 | S | M10 | feature | done | A new machine under an old name keeps the old connection and pin of the mux |
| [T-1305](multi.md) | P1 | L | M10 | feature | partial | A command does not survive a broken connection: no id, no attach, no result later |
| [T-1306](multi.md) | P2 | M | M10 | feature | partial | Long jobs cannot all be started, listed, read and stopped in a form a program reads |
| [T-1307](ssh.md) | P2 | M | M10 | feature | partial | A script or input does not reach the machine unchanged from each shell, with limits and one JSON result |
| [T-1308](multi.md) | P2 | S | M10 | feature | partial | `each` has no time limit for a host or for the whole run, and no input |
| [T-1309](copy.md) | P2 | M | M10 | measurement | partial | Copies use one stream unless `--parallel` is given, and no measurement compares them |
| [T-1310](multi.md) | P2 | M | M10 | feature | partial | No events for a program: a lost or restarted machine and its tunnels are said nowhere |
| [T-1311](multi.md) | P2 | L | M10 | feature | partial | Only `mux` uses the warm connection: `job`, `each`, `run`, `cp`, `sftp` and MCP log in each time |
| [T-1312](ssh.md) | P2 | M | M10 | defect | done | A reader that stops on one channel stalls the whole connection (russh client) |
| [T-1313](serve.md) | P1 | L | M10 | feature | open | `podssh console`: a browser terminal over the tailnet, behind `tailscale serve` |
| [T-1314](serve.md) | P1 | L | M10 | feature | open | `podssh console /rdp`: browser RDP through RDCleanPath to the machine's own RDP server |
| [T-1315](relay.md) | P2 | M | M10 | defect | open | The relay role's DERP road drops packets (`queue_full`) and a reader waits behind its writer |
| [T-1316](repo.md) | P2 | S | M10 | chore | open | Native development setup does not say which profile it made, nor fail when `--dev-tools` cannot install |
| [T-1317](relay.md) | P1 | S | M10 | defect | open | The public middleware runs a commit that is in no branch: the Split-HTTP road cannot be built again |
| [T-1318](ssh.md) | P1 | M | M10 | defect | done | russh 0.65.4 is behind eleven advisories: move to 0.67.1 with ssh-key 0.7.1 |
| [T-1319](mesh.md) | P1 | M | M10 | defect | done | A member that the owner removed keeps its open sessions, and resumes them |
| [T-1320](mesh.md) | P1 | L | M10 | feature | open | Stock `ssh`, `scp`, `rsync` and `git` reach no member by its name without a stored pair |
| [T-1321](mesh.md) | P2 | M | M10 | feature | open | A pair ends after 72 h, and the default relay renews none |
| [T-1322](mesh.md) | P2 | L | M10 | feature | blocked | A new list does not reach an idle member while the owner's host is off |
| [T-1323](mesh.md) | P2 | L | M10 | feature | open | The net prepares nothing for SSH: no host key, no ssh_config and no authorized_keys |
| [T-1324](mesh.md) | P2 | L | M10 | defect | open | The net's list is not a crate of podcrates, and `net add` drops a member's unknown field |
| [T-1325](mesh.md) | P2 | M | M10 | defect | partial | A rule that lets only SSH in does not limit the ports that the SSH login reaches |
| [T-1326](mesh.md) | P2 | S | M10 | defect | open | `--install` on a host with no service manager: the trial saw exit 0 where the code says 69 |
| [T-1327](mesh.md) | P2 | S | M10 | defect | open | After `net join`, `podssh ssh` to a member uses `client.key`, not the member's key |
| [T-1328](mesh.md) | P2 | S | M10 | defect | open | A member added by the fingerprint that `net ls` shows cannot be reached |
| [T-1329](mesh.md) | P2 | S | M10 | defect | open | A name that the net does not hold goes to the public relay and to DNS |
| [T-1330](mesh.md) | P2 | S | M10 | measurement | open | Size and memory of the binary for about 30 guests, full and slim |
| [T-1331](repo.md) | P2 | S | M10 | defect | done | The plant `--plant-moved-line` fails when the relay adds a line |
| [T-1332](ssh.md) | P2 | S | M10 | defect | open | A client that asks a warm mux for a forward gives up, and the request goes on at the server |
| [T-1333](ssh.md) | P2 | S | M10 | defect | open | The gateway's grace after the end of a client does not start while its backlog is full |
| [T-1334](ssh.md) | P3 | M | M10 | defect | open | With many copies at once, the least window of each is more than the path should hold |
| [T-1335](ssh.md) | P2 | M | M10 | defect | open | The outside review of the russh patches: what is left |
| [T-1336](ssh.md) | P3 | M | M10 | defect | open | The smaller lines of the outside pass on v1.1.0-beta.4 |
| [T-1337](ssh.md) | P2 | M | M10 | defect | open | A tunnel of a mux came back late in one run, and its question to the server can stay unanswered |
| [T-1338](ssh.md) | P3 | S | M10 | defect | open | Three tests with a limit of time fail on a busy host, and two test files of Windows run only where they were built |
| [T-1339](ssh.md) | P2 | M | M10 | measurement | open | The full binary for Linux x86_64 grew from 21 to 47 MB |
| [T-1340](ssh.md) | P2 | S | M10 | measurement | done | How often a command beside a download is slow on Windows is not known |
| [T-1341](ssh.md) | P1 | S | M10 | defect | done | A slow reader of a fast server held three windows of memory |
| [T-1342](ssh.md) | P3 | M | M10 | defect | open | The window grows to 16 MiB also where the reader is the slow part |
| [T-1343](multi.md) | P1 | S | M10 | defect | done | A command that comes some seconds after a silent break is lost |
| [T-1344](multi.md) | P2 | S | M10 | defect | done | A command that waits gives 255 `internal` when somebody stops the mux |
| [T-1345](multi.md) | P1 | S | M10 | defect | done | A detached start whose first word nobody reads never ends |
| [T-1346](multi.md) | P3 | M | M10 | defect | open | A stock Windows `sshd` stands still when a command's input ends while its output still comes |
| [T-1347](ssh.md) | P3 | S | M10 | defect | done | Five interop checks of `ssh -G` fail against OpenSSH 10.6, which prints `tcpkeepalive true` |
| [T-1348](multi.md) | P2 | S | M10 | defect | done | A mux whose home was deleted runs on, logged in, and `mux stop` does not reach it |
| [T-1349](multi.md) | P1 | M | M10 | feature | done | A program cannot lock a mux: a machine whose time is over still takes commands |
| [T-1350](multi.md) | P1 | M | M10 | feature | done | `mux connect` does not start the mux, so stock `ssh` ends with 255 until somebody does |
| [T-1351](ssh.md) | P2 | M | M10 | feature | done | `KnownHostsCommand` is refused, so podssh cannot read a file that pins its host keys that way |
| [T-1352](multi.md) | P1 | L | M10 | feature | partial | `mux exec -t` is refused in a home |
| [T-1353](multi.md) | P1 | M | M10 | feature | open | A machine with several ways tries the next one only after three failures |
| [T-1354](multi.md) | P2 | M | M10 | defect | open | The first burst of commands and the first login of a mux are slower than they need to be |
| [T-1355](multi.md) | P2 | S | M10 | defect | done | A mux and its dial program keep each variable of the program that started them |
| [T-1356](multi.md) | P3 | S | M10 | feature | open | A mux is not found in the list of processes by the name podssh |
| [T-1357](multi.md) | P2 | M | M10 | measurement | open | Three loads that ended another program's sessions are not in podssh's tests |
| [T-1358](roads.md) | P2 | L | M10 | feature | blocked | The client of podportal is not in podssh |
| [T-1359](multi.md) | P1 | L | M10 | chore | open | podssh as the normal way in of dot-bridge: the tracker of its sixteen points |
| [T-1360](multi.md) | P1 | S | M10 | measurement | open | No test restarts a machine with the same host key and with another one |
| [T-1361](multi.md) | P2 | S | M10 | measurement | open | Two versions of podssh and several profiles on one PC are not tested side by side |
| [T-1362](multi.md) | P2 | M | M10 | defect | open | An update cannot replace the files that a dial program of a running mux holds |
| [T-1363](multi.md) | P1 | M | M10 | feature | done | A mux does not end by itself after its last user is gone |
| [T-1364](multi.md) | P1 | M | M10 | feature | done | Most failures of the mux give no word, code and `sent` in one line that a program reads |
| [T-1365](multi.md) | P2 | S | M10 | feature | open | Two dial programs with one credential can run at once |
| [T-1366](multi.md) | P2 | M | M10 | measurement | open | `rsync`, VS Code Remote and JetBrains through the `Host` block are not tested |
| [T-1367](multi.md) | P2 | S | M10 | measurement | open | A proxy with a password and a company's certificate are not tested through a mux |
| [T-1368](multi.md) | P2 | S | M10 | measurement | open | The memory of a home with 60 machines on a small PC is not measured |
| [T-1369](repo.md) | P2 | S | M10 | chore | open | The weekly check of the upstreams is red: cloudflared 2026.12.2 and tailscale-rs 0.8.1 |
| [T-1370](multi.md) | P2 | S | M10 | defect | open | What the review of the held commands (T-1343) left |
| [T-1371](ws.md) | P2 | S | M10 | defect | partial | A session through a relay can stand still when both ends send at full speed and read slowly |
| [T-1372](mesh.md) | P1 | M | M10 | defect | done | A removed member comes in with a grant that somebody else gave it |
| [T-1373](copy.md) | P0 | S | M10 | defect | done | A recursive copy changes the mode of a directory that was there, and from Windows it locks it |
| [T-1374](multi.md) | P2 | S | M10 | defect | open | A machine of a home does not find a login key that was given by a relative path, and does not say so |
| [T-1375](ssh.md) | P0 | S | M10 | defect | done | A line that ends during the login is told as a refused key |
| [T-1376](mesh.md) | P1 | M | M10 | defect | partial | A node that loses its way out can move to another DERP server, and a client over DERP alone no longer finds it |
| [T-1377](mesh.md) | P1 | S | M10 | defect | done | `podssh node --iroh` ends with 69 where the iroh road does not answer, also when other roads stand |
| [T-1378](mesh.md) | P1 | S | M10 | defect | done | A resume races no last fallback that did not carry the session, so the transit relay does not take over |
| [T-1379](mesh.md) | P1 | M | M10 | feature | open | A node does not start three roads by default, and nothing says that fewer than three stand |
| [T-1380](mesh.md) | P1 | M | M10 | measurement | open | No last resort is proven alone, and ZeroTier's road of a node ends and starts again every few seconds |
| [T-1381](mesh.md) | P1 | M | M10 | measurement | open | No test takes the roads away one after another under running work |
| [T-1382](multi.md) | P1 | M | M10 | defect | open | A mux over `node://` waits for the relay where `podssh ssh` changes roads |
| [T-1383](multi.md) | P1 | M | M10 | feature | done | `mux remove` cannot drain: nothing waits for what was sent, and nothing names what is under way |
| [T-1384](multi.md) | P1 | S | M10 | docs | done | The manual does not promise that no waiting command is sent after `mux remove` returned |
| [T-1385](multi.md) | P1 | S | M10 | feature | done | A session that a mux opened ahead can take a command while the line is silent |
| [T-1386](multi.md) | P1 | S | M10 | feature | done | `mux exec` starts the mux of a home that somebody ended on purpose |
| [T-1387](copy.md) | P2 | S | M10 | defect | partial | A new file that `cp` or `scp` writes from Windows gets 0644, against a stricter umask of the server |
| [T-1388](copy.md) | P2 | S | M10 | defect | open | `cp` and `scp` end with 69 when their first login is dropped, and do not dial again |
| [T-1389](copy.md) | P3 | S | M10 | defect | open | `cp` with no terminal asks for `--timeout`, where `scp` does not |
| [T-1390](ssh.md) | P3 | S | M10 | defect | open | A kept password that the server refuses only by a disconnect stays kept |
| [T-1391](multi.md) | P2 | S | M10 | defect | open | A server that closes without a word is dialed 21 times in five minutes |
| [T-1392](repo.md) | P1 | S | M10 | defect | done | The eleven `link::ssh` tests skip with no word in each Linux gate |
| [T-1393](release.md) | P1 | S | none | defect | done | The `image` job of `release.yml` fails on its check of the pushed image, so the image has no attestation |
| [T-1394](release.md) | P2 | S | none | chore | open | The release files are built with two versions of Rust |
| [T-1395](multi.md) | P3 | S | M10 | feature | open | `mux status` does not name the commit of the running mux |
| [T-1396](mesh.md) | P3 | S | M10 | feature | open | `ping node://` takes no `--pair-file` |
| [T-1397](mesh.md) | P3 | S | M10 | feature | open | `node --env-file` cannot be given with `--install` |
| [T-1398](mesh.md) | P2 | S | M10 | defect | open | `node://NAME --derp-ticket` with no pair file fails where `PODSSH_RELAY` is set |
| [T-1399](multi.md) | P3 | S | M10 | defect | open | On Windows an `exec:` proxy program in a path with spaces needs quotes inside the words |
| [T-1400](multi.md) | P3 | S | M10 | defect | open | The line "the connection was lost:" can end with no reason |
| [T-1401](multi.md) | P2 | S | M10 | defect | open | On Windows a machine name that the home does not have gives 69, not 78 |
| [T-1402](multi.md) | P2 | S | M10 | defect | open | On Windows `mux add` refuses a host key or login key file that another account may write, as in `Downloads` |
| [T-1403](multi.md) | P2 | S | M10 | defect | open | A command sent into a silent line is told as lost only after 36 to 40 s |
| [T-1404](ssh.md) | P3 | S | M10 | defect | open | A cut login is sometimes told as "public key authentication failed", which sounds like a refusal |
| [T-1405](copy.md) | P2 | M | M10 | measurement | open | podssh's own downloads begin slowly, and a small `scp` can take 15 s |
| [T-1406](mesh.md) | P2 | M | M10 | feature | open | Nothing proves that a road of a node lets somebody in |
| [T-1407](mesh.md) | P2 | S | M10 | docs | open | The manual and comments of the code still say that the default relay renews no pair |
| [T-1408](multi.md) | P3 | S | M10 | feature | open | `mux status` has no `--quiet`, and `mux ssh-config` writes no way back with `--fallback` |
| [T-1409](multi.md) | P3 | M | M10 | defect | open | A way that is only full looks silent after 2 s, and the mux logs in a second time |
| [T-1410](cli.md) | P2 | M | M10 | feature | done | podssh started under the names `ssh`, `scp` and `sftp` does not act as those programs |
| [T-1411](repo.md) | P3 | S | none | chore | open | `scripts/pod-lab-serve-lane.sh` logs in as root and fails on a host whose root is locked |
| [T-1412](mesh.md) | P0 | M | M10 | defect | done | The service of a node names each flag and each file of the node that it was installed for |
| [T-1413](multi.md) | P1 | M | M10 | defect | done | The mux ends a session that would come back, because a new connection answers over another road |
| [T-1414](multi.md) | P2 | S | M10 | defect | partial | A login in the first seconds after a road came back fails at once, where a wait of seconds would do |
| [T-1415](roads.md) | P3 | M | M10 | defect | open | hostc's protocol 7: the hosted server refuses version 6, so podssh's hostc road fails |
| [T-1416](resume.md) | P1 | S | M10 | defect | done | A layered operator waits for a spare after its session ended |
| [T-1417](multi.md) | P0 | S | M10 | defect | done | A control master can report a command as unsent after losing its answer |
| [T-1418](cli.md) | P2 | M | M10 | feature | open | podssh does not act as `ssh`, `scp` or `sftp` when it is started under that name |
| [T-1419](roads.md) | P2 | S | M10 | defect | done | The node of a DNS road can end with 69 after a session that was whole |
| [T-1420](multi.md) | P1 | S | M10 | defect | done | `mux exec` can say `no_answer` and `sent` false in the moment in which the command goes out |
| [T-1421](multi.md) | P2 | M | M10 | defect | done | A road that a mux gave up goes on dialing until its session ends |
| [T-1422](resume.md) | P2 | S | M10 | defect | done | A resume with podcrates `v0.100.0` cuts each round of tries after 24 s |
| [T-1423](resume.md) | P2 | S | M10 | defect | done | A session that was lost ends with 0 where both `--no-resume` and `--no-e2e` are given |
| [T-1424](release.md) | P2 | S | M10 | chore | done | Two files of a release are not in `SHA256SUMS` |
| [T-1425](copy.md) | P1 | L | M10 | feature | partial | A copy between two far hosts goes through a local temporary file, and takes no folder |
| [T-1426](multi.md) | P2 | S | M10 | feature | done | A program reads the internal files of a home to learn which processes and which settings run |
| [T-1427](cli.md) | P1 | M | M10 | feature | done | No one document gives the capabilities, the JSON versions and the exit codes of this podssh |
| [T-1428](multi.md) | P2 | M | M10 | feature | done | A mux has no end of its right: after a lease ended it still takes commands |
| [T-1429](multi.md) | P2 | M | M10 | feature | open | An exec road cannot say which way it took, at which phase it failed, and whether to try again |
| [T-1430](multi.md) | P2 | S | M10 | feature | open | A mux has no -W, so a jump through a warm machine needs a second login |
| [T-1431](serve.md) | P2 | S | M10 | feature | open | serve cannot take away a key without a signal, or from a command of the operator |
| [T-1432](serve.md) | P2 | L | M10 | feature | open | No one command makes a restricted server from a list of members, with a folder for the receiver |
| [T-1433](repo.md) | P2 | M | M10 | feature | open | No command checks a release with the drills that a user of podssh runs |
| [T-1434](multi.md) | P1 | M | M10 | defect | done | A mux on Windows does not notice a changed network or a wake from sleep |
| [T-1435](multi.md) | P2 | S | M10 | defect | open | A mux on macOS does not notice a changed default route |
| [T-1436](multi.md) | P2 | S | M10 | feature | done | A home dials four machines at once, and this number is fixed |
| [T-1437](multi.md) | P2 | M | M10 | feature | done | mux add takes one machine for each call, and nothing applies a list |
| [T-1438](multi.md) | P2 | M | M10 | feature | done | mux exec takes one machine, so a command for many starts one process for each |
| [T-1439](ssh.md) | P3 | S | M10 | defect | open | A key file that is a pipe is refused when its writer has not opened it yet |
| [T-1440](multi.md) | P3 | S | M10 | measurement | open | Each dial program of a mux on Windows has its own console host |
| [T-1441](serve.md) | P3 | M | M10 | feature | open | serve records no session, so what was typed at a server is lost |
| [T-1442](ssh.md) | P2 | S | M10 | feature | open | An exec road refuses ProxyCommand lines that work in OpenSSH |
| [T-1443](release.md) | P2 | M | M10 | feature | open | update swaps the binary with no check of the installed services |
| [T-1444](ssh.md) | P2 | M | M10 | feature | done | A dial program to the first jump |
| [T-1445](ssh.md) | P2 | S | M10 | feature | done | Ask for only the none login |
| [T-1446](ssh.md) | P2 | S | M10 | feature | done | Set the dial environment |
| [T-1447](ssh.md) | P2 | S | M10 | feature | done | Run a Windows jump without a console |
| [T-1448](ssh.md) | P2 | M | M10 | feature | done | Share a matching outer login in one mux process |
| [T-1449](ssh.md) | P2 | S | M10 | measurement | done | Compare a warm command and thirty starts |
| [T-1450](multi.md) | P2 | S | M10 | defect | done | At a restart on a busy host each waiting command reads the registry for itself |
| [T-1451](ssh.md) | P2 | S | M10 | defect | done | How long a reply may take is the longest key exchange of the process |
| [T-1452](ssh.md) | P2 | S | M10 | defect | done | The mux opens no further connection to a Windows server with its usual shell |
| [T-1453](ssh.md) | P1 | S | M10 | defect | done | GitHub's gate passes some 80 programs of the relay's tests without running them |
| [T-1454](ssh.md) | P3 | S | M10 | defect | open | On Windows a relay that is down for a moment loses the resumable layer for a day |
| [T-1455](ssh.md) | P2 | S | M10 | defect | done | On Windows each mux has one pipe instance that waits, so a burst of commands waits in turns |
| [T-1456](multi.md) | P2 | M | M10 | defect | open | A `mux exec` whose command was sent waits for ever where the mux itself stands still |
| [T-1457](multi.md) | P3 | S | M10 | defect | open | `podssh operator --ca-file` with a file that is not there gives 69 |
| [T-1458](relay.md) | P2 | S | M10 | defect | done | The relay role ends each session at 64 MiB, where the default relay has no such cap |
